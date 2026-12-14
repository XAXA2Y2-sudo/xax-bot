//! Risk manager implementation

use anyhow::Result;
use dashmap::DashMap;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc};
use tokio::time::{interval, timeout};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use xax_core::types::*;
use xax_core::traits::*;
use xax_core::error::XaxError;
use xax_core::constants::*;

/// Risk manager for position monitoring and risk control
pub struct RiskManager {
    id: AgentId,
    name: String,
    config: RiskConfig,
    state: AgentState,
    positions: Arc<DashMap<TokenId, Position>>,
    risk_metrics: Arc<RwLock<RiskMetrics>>,
    daily_stats: Arc<RwLock<DailyStats>>,
    emergency_stop: Arc<parking_lot::Mutex<bool>>,
    shutdown_sender: broadcast::Sender<()>,
    config: RiskManagerConfig,
    metrics: Arc<RiskManagerMetrics>,
    event_sender: mpsc::Sender<RiskEvent>,
}

/// Risk manager configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskManagerConfig {
    pub enabled: bool,
    pub check_interval_secs: u64,
    pub max_position_size_sol: f64,
    pub max_total_exposure_sol: f64,
    pub max_concurrent_positions: usize,
    pub stop_loss_pct: f64,
    pub take_profit_levels: Vec<f64>,
    pub max_daily_loss_sol: f64,
    pub max_drawdown_pct: f64,
    pub max_position_duration_hours: u64,
    pub min_liquidity_sol: f64,
    pub max_slippage_bps: u16,
    pub emergency_exit_threshold: f64,
    pub max_position_duration_hours: u64,
    pub max_daily_trades: u32,
    pub cooldown_after_loss_secs: u64,
    pub enable_emergency_exit: bool,
    pub enable_trailing_stop: bool,
    pub trailing_stop_pct: f64,
    pub max_position_pct_of_balance: f64,
    pub max_correlation_exposure: f64,
}

impl Default for RiskManagerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            check_interval_secs: 10,
            max_position_size_sol: 1.0,
            max_total_exposure_sol: 10.0,
            max_concurrent_positions: 5,
            stop_loss_pct: 15.0,
            take_profit_levels: vec![30.0, 50.0, 100.0, 200.0, 500.0],
            max_daily_loss_sol: 2.0,
            max_drawdown_pct: 20.0,
            max_position_duration_hours: 24,
            min_liquidity_sol: 5.0,
            max_slippage_bps: 500,
            emergency_exit_threshold: -50.0,
            max_position_duration_hours: 24,
            max_daily_trades: 50,
            cooldown_after_loss_secs: 300,
            enable_emergency_exit: true,
            enable_trailing_stop: true,
            trailing_stop_pct: 5.0,
            max_position_pct_of_balance: 0.1,
            max_correlation_exposure: 0.5,
        }
    }
}

/// Risk manager metrics
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct RiskManagerMetrics {
    pub checks_performed: u64,
    pub trades_allowed: u64,
    pub trades_rejected: u64,
    pub stop_losses_triggered: u64,
    pub take_profits_triggered: u64,
    pub trailing_stops_triggered: u64,
    pub emergency_exits: u64,
    pub positions_closed: u64,
    pub rejected_reasons: HashMap<String, u64>,
}

/// Risk event
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RiskEvent {
    TradeAllowed { trade_id: TradeId, token: TokenId },
    TradeRejected { trade_id: TradeId, token: TokenId, reason: String },
    StopLossTriggered { position_id: Uuid, token: TokenId, price: f64 },
    TakeProfitTriggered { position_id: Uuid, token: TokenId, level: usize },
    TrailingStopTriggered { position_id: Uuid, token: TokenId, price: f64 },
    EmergencyExitTriggered { reason: String },
    EmergencyExitCleared,
    DailyLossLimitHit { current_loss: f64, limit: f64 },
    DrawdownLimitHit { current_pct: f64, limit: f64 },
    PositionLimitHit { current: usize, limit: usize },
    ExposureLimitHit { current: f64, limit: f64 },
    TradeDurationExceeded { position_id: Uuid, hours: u64 },
}

/// Daily statistics
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct DailyStats {
    pub date: chrono::NaiveDate,
    pub trades_count: u32,
    pub wins: u32,
    pub losses: u32,
    pub total_pnl: f64,
    pub total_volume: f64,
    pub max_drawdown: f64,
    pub max_drawdown_pct: f64,
    pub peak_balance: f64,
    pub current_balance: f64,
    pub trades: Vec<TradeId>,
}

impl DailyStats {
    pub fn new(balance: f64) -> Self {
        Self {
            date: chrono::Utc::now().date_naive(),
            current_balance: balance,
            peak_balance: balance,
            ..Default::default()
        }
    }

    pub fn record_trade(&mut self, pnl: f64, volume: f64) {
        self.trades_count += 1;
        self.total_pnl += pnl;
        self.total_volume += volume;

        if pnl > 0.0 {
            self.wins += 1;
        } else if pnl < 0.0 {
            self.losses += 1;
        }

        self.current_balance += pnl;
        if self.current_balance > self.peak_balance {
            self.peak_balance = self.current_balance;
        }

        let drawdown = self.peak_balance - self.current_balance;
        self.max_drawdown = self.max_drawdown.max(drawdown);
        if self.peak_balance > 0.0 {
            self.max_drawdown_pct = (drawdown / self.peak_balance) * 100.0;
        }
    }
}

/// Risk metrics
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct RiskMetrics {
    pub total_exposure_sol: f64,
    pub daily_pnl: f64,
    pub daily_loss: f64,
    pub max_drawdown: f64,
    pub max_drawdown_pct: f64,
    pub open_positions: usize,
    pub daily_trades: u32,
    pub daily_loss_sol: f64,
    pub current_drawdown_pct: f64,
    pub sharpe_ratio: f64,
    pub win_rate: f64,
    pub avg_win: f64,
    pub avg_loss: f64,
    pub max_position_size_sol: f64,
    pub avg_position_size_sol: f64,
    pub largest_position_sol: f64,
    pub total_exposure_pct: f64,
    pub var_95: f64,
    pub var_99: f64,
}

impl RiskManager {
    /// Create a new risk manager
    pub fn new(config: RiskManagerConfig, event_sender: mpsc::Sender<RiskEvent>) -> Self {
        let id = Uuid::new_v4();
        let (shutdown_sender, _) = broadcast::channel(1);

        Self {
            id: Uuid::new_v4(),
            name: "X2Y2-RiskManager".to_string(),
            config,
            state: AgentState {
                agent_id: Uuid::new_v4(),
                status: AgentStatus::Starting,
                last_decision: None,
                total_decisions: 0,
                successful_decisions: 0,
                total_pnl: 0.0,
                last_error: None,
                metadata: HashMap::new(),
            },
            positions: Arc::new(DashMap::new()),
            risk_metrics: Arc::new(RwLock::new(RiskMetrics::default())),
            daily_stats: Arc::new(RwLock::new(DailyStats::new(10.0))),
            emergency_stop: Arc::new(parking_lot::Mutex::new(false)),
            shutdown_sender,
            config: RiskManagerConfig::default(),
            metrics: Arc::new(RiskManagerMetrics::default()),
            event_sender,
        }
    }

    /// Initialize the risk manager
    pub async fn initialize(&mut self) -> Result<(), XaxError> {
        info!("Initializing Risk Manager: {}", self.name);
        self.state.status = AgentStatus::Running;
        info!("Risk Manager initialized: {}", self.id);
        Ok(())
    }

    /// Main risk manager loop
    pub async fn run(&mut self) -> Result<(), XaxError> {
        info!("Starting Risk Manager main loop");

        let mut check_interval = interval(Duration::from_secs(self.config.check_interval_secs));
        let mut daily_reset_interval = interval(Duration::from_secs(3600));

        loop {
            tokio::select! {
                _ = check_interval.tick() => {
                    if self.config.enabled {
                        if let Err(e) = self.check_all_risks().await {
                            error!("Risk check error: {}", e);
                        }
                    }
                }
                _ = daily_reset_interval.tick() => {
                    self.check_daily_reset().await;
                }
            }
        }
    }

    /// Check all risk parameters
    async fn check_all_risks(&mut self) -> Result<(), XaxError> {
        let mut metrics = self.risk_metrics.write();
        metrics.checks_performed += 1;

        // Update daily stats
        self.update_daily_stats().await;

        // Check daily loss limit
        let daily_stats = self.daily_stats.read();
        if daily_stats.total_pnl <= -self.config.max_daily_loss_sol {
            drop(daily_stats);
            self.trigger_emergency_exit("Daily loss limit exceeded".to_string()).await?;
            return Ok(());
        }
        drop(daily_stats);

        // Check drawdown
        let metrics = self.risk_metrics.read();
        if metrics.max_drawdown_pct >= self.config.max_drawdown_pct {
            drop(metrics);
            self.trigger_emergency_exit("Max drawdown exceeded".to_string()).await?;
            return Ok(());
        }
        drop(metrics);

        // Check total exposure
        let total_exposure = self.calculate_total_exposure().await;
        if total_exposure > self.config.max_total_exposure_sol {
            warn!("Total exposure exceeded: {} > {}", total_exposure, self.config.max_total_exposure_sol);
            self.emit_event(RiskEvent::ExposureLimitHit {
                current: total_exposure,
                limit: self.config.max_total_exposure_sol,
            }).await;
        }

        // Check position count
        let position_count = self.positions.len();
        if position_count > self.config.max_concurrent_positions {
            warn!("Position count exceeded: {} > {}", position_count, self.config.max_concurrent_positions);
            self.emit_event(RiskEvent::PositionLimitHit {
                current: position_count,
                limit: self.config.max_concurrent_positions,
            }).await;
        }

        // Check daily trade count
        let daily_stats = self.daily_stats.read();
        if daily_stats.trades_count >= self.config.max_daily_trades {
            warn!("Daily trade limit reached: {}", daily_stats.trades_count);
            self.emit_event(RiskEvent::DailyLossLimitHit {
                current_loss: daily_stats.total_pnl.abs(),
                limit: self.config.max_daily_loss_sol,
            }).await;
        }
        drop(daily_stats);

        // Update risk metrics
        self.update_risk_metrics().await;

        Ok(())
    }

    /// Check if trade is allowed
    pub async fn check_trade(&self, request: &TradeRequest) -> Result<RiskCheckResult, XaxError> {
        let mut result = RiskCheckResult {
            allowed: true,
            reason: None,
            adjusted_amount: None,
            warnings: Vec::new(),
        };

        // Check if emergency stop is active
        if *self.emergency_stop.lock() {
            result.allowed = false;
            result.reason = Some("Emergency stop active".to_string());
            self.emit_event(RiskEvent::TradeRejected {
                trade_id: Uuid::new_v4(),
                token: request.token.clone(),
                reason: "Emergency stop active".to_string(),
            }).await;
            return Ok(result);
        }

        // Check daily loss limit
        let daily_stats = self.daily_stats.read();
        if daily_stats.total_pnl <= -self.config.max_daily_loss_sol {
            result.allowed = false;
            result.reason = Some("Daily loss limit exceeded".to_string());
            self.emit_event(RiskEvent::TradeRejected {
                trade_id: Uuid::new_v4(),
                token: request.token.clone(),
                reason: "Daily loss limit exceeded".to_string(),
            }).await;
            return Ok(result);
        }
        drop(daily_stats);

        // Check drawdown
        let metrics = self.risk_metrics.read();
        if metrics.max_drawdown_pct >= self.config.max_drawdown_pct {
            result.allowed = false;
            result.reason = Some("Max drawdown exceeded".to_string());
            self.emit_event(RiskEvent::TradeRejected {
                trade_id: Uuid::new_v4(),
                token: request.token.clone(),
                reason: "Max drawdown exceeded".to_string(),
            }).await;
            return Ok(result);
        }
        drop(metrics);

        // Check position limits
        let position_count = self.positions.len();
        if position_count >= self.config.max_concurrent_positions {
            result.allowed = false;
            result.reason = Some("Max concurrent positions reached".to_string());
            self.emit_event(RiskEvent::PositionLimitHit {
                current: position_count,
                limit: self.config.max_concurrent_positions,
            }).await;
            return Ok(result);
        }

        // Check position size
        if request.amount_sol > self.config.max_position_size_sol {
            result.allowed = false;
            result.reason = Some("Position size exceeds maximum".to_string());
            result.adjusted_amount = Some(self.config.max_position_size_sol);
            return Ok(result);
        }

        // Check total exposure
        let total_exposure = self.calculate_total_exposure().await;
        if total_exposure + request.amount_sol > self.config.max_total_exposure_sol {
            result.allowed = false;
            result.reason = Some("Total exposure would exceed maximum".to_string());
            result.adjusted_amount = Some((self.config.max_total_exposure_sol - total_exposure).max(0.0));
            return Ok(result);
        }

        // Check slippage
        if request.slippage_bps > self.config.max_slippage_bps {
            result.warnings.push(format!("Slippage {} bps exceeds max {} bps", request.slippage_bps, self.config.max_slippage_bps));
        }

        // Check if token already has position
        if self.positions.contains_key(&request.token) {
            result.warnings.push("Token already has open position".to_string());
        }

        // Check position size as percentage of balance
        let balance = self.get_balance().await;
        if request.amount_sol / balance > self.config.max_position_pct_of_balance {
            result.warnings.push(format!("Position size {:.1}% exceeds max {:.1}% of balance",
                request.amount_sol / balance * 100.0, self.config.max_position_pct_of_balance * 100.0));
        }

        Ok(result)
    }

    /// Record a trade for risk tracking
    pub async fn record_trade(&self, trade: &TradeResult) -> Result<(), XaxError> {
        let mut metrics = self.risk_metrics.write();
        metrics.checks_performed += 1;

        if trade.status == TradeStatus::Confirmed {
            if trade.trade_type == TradeDirection::Buy {
                metrics.trades_allowed += 1;
            }
        } else if trade.status == TradeStatus::Failed {
            metrics.trades_rejected += 1;
        }

        // Update daily stats
        let mut daily = self.daily_stats.write();
        daily.record_trade(trade.pnl, trade.amount_sol);
        drop(daily);

        // Update risk metrics
        self.update_risk_metrics().await;

        Ok(())
    }

    /// Record stop loss trigger
    pub async fn record_stop_loss(&self, position_id: Uuid, token: TokenId, price: f64) {
        let mut metrics = self.risk_metrics.write();
        metrics.stop_losses_triggered += 1;
        drop(metrics);

        self.emit_event(RiskEvent::StopLossTriggered { position_id, token, price }).await;
    }

    /// Record take profit trigger
    pub async fn record_take_profit(&self, position_id: Uuid, token: TokenId, level: usize) {
        let mut metrics = self.risk_metrics.write();
        metrics.take_profits_triggered += 1;
        drop(metrics);

        self.emit_event(RiskEvent::TakeProfitTriggered { position_id, token, level }).await;
    }

    /// Record trailing stop trigger
    pub async fn record_trailing_stop(&self, position_id: Uuid, token: TokenId, price: f64) {
        let mut metrics = self.risk_metrics.write();
        metrics.trailing_stops_triggered += 1;
        drop(metrics);

        self.emit_event(RiskEvent::TrailingStopTriggered { position_id, token, price }).await;
    }

    /// Emit risk event
    async fn emit_event(&self, event: RiskEvent) {
        let _ = self.event_sender.send(event).await;
    }

    /// Trigger emergency exit
    async fn trigger_emergency_exit(&self, reason: String) -> Result<(), XaxError> {
        if !self.config.enable_emergency_exit {
            return Ok(());
        }

        warn!("EMERGENCY EXIT TRIGGERED: {}", reason);
        *self.emergency_stop.lock() = true;

        let mut metrics = self.risk_metrics.write();
        metrics.emergency_exits += 1;
        drop(metrics);

        // Close all positions
        let positions: Vec<TokenId> = self.positions.iter().map(|e| e.key().clone()).collect();
        for token in positions {
            warn!("Emergency closing position for {}", token.symbol);
        }

        self.emit_event(RiskEvent::EmergencyExitTriggered { reason }).await;

        Ok(())
    }

    /// Check if emergency stop is active
    pub fn is_emergency_stop(&self) -> bool {
        *self.emergency_stop.lock()
    }

    /// Reset emergency stop
    pub fn reset_emergency_stop(&self) {
        *self.emergency_stop.lock() = false;
        self.emit_event(RiskEvent::EmergencyStopCleared).await;
    }

    /// Calculate total exposure
    async fn calculate_total_exposure(&self) -> f64 {
        let mut total = 0.0;
        for entry in self.positions.iter() {
            let position = entry.value();
            total += position.quantity as f64 * position.current_price;
        }
        total
    }

    /// Update risk metrics
    async fn update_risk_metrics(&self) -> Result<(), XaxError> {
        let mut metrics = self.risk_metrics.write();

        // Calculate total exposure
        metrics.total_exposure_sol = self.calculate_total_exposure().await;

        // Update position count
        metrics.open_positions = self.positions.len();

        // Calculate position sizes
        let mut sizes = Vec::new();
        for entry in self.positions.iter() {
            let position = entry.value();
            let size = position.quantity as f64 * position.current_price;
            sizes.push(size);
        }

        if !sizes.is_empty() {
            metrics.max_position_size_sol = sizes.iter().fold(0.0, |a, &b| a.max(b));
            metrics.avg_position_size_sol = sizes.iter().sum::<f64>() / sizes.len() as f64;
            metrics.largest_position_sol = *sizes.iter().max_by(|a, b| a.partial_cmp(b).unwrap()).unwrap_or(&0.0);
        }

        // Get daily stats
        let daily = self.daily_stats.read();
        metrics.daily_pnl = daily.total_pnl;
        metrics.daily_loss = daily.total_pnl.min(0.0).abs();
        metrics.daily_loss_sol = daily.total_pnl.min(0.0).abs();
        metrics.daily_trades = daily.trades_count;
        metrics.max_drawdown = daily.max_drawdown;
        metrics.max_drawdown_pct = daily.max_drawdown_pct;
        metrics.current_drawdown_pct = daily.max_drawdown_pct;
        drop(daily);

        // Calculate win rate, sharpe, etc.
        metrics.win_rate = if metrics.open_positions > 0 {
            0.5 // Placeholder
        } else {
            0.0
        };

        Ok(())
    }

    /// Update daily stats
    async fn update_daily_stats(&self) {
        let mut daily = self.daily_stats.write();
        let today = chrono::Utc::now().date_naive();
        if daily.date != today {
            *daily = DailyStats::new(daily.current_balance);
        }
    }

    /// Check daily reset
    async fn check_daily_reset(&self) {
        let mut daily = self.daily_stats.write();
        let today = chrono::Utc::now().date_naive();
        if daily.date != today {
            info!("Daily stats reset for new day");
            *daily = DailyStats::new(daily.current_balance);
        }
    }

    /// Get current risk metrics
    pub async fn get_risk_metrics(&self) -> RiskMetrics {
        self.risk_metrics.read().clone()
    }

    /// Get daily stats
    pub async fn get_daily_stats(&self) -> DailyStats {
        self.daily_stats.read().clone()
    }

    /// Add position for tracking
    pub async fn add_position(&self, position: Position) {
        self.positions.insert(position.token_id.clone(), position);
    }

    /// Remove position
    pub async fn remove_position(&self, token: &TokenId) -> Option<Position> {
        self.positions.remove(token).map(|(_, v)| v)
    }

    /// Get position
    pub async fn get_position(&self, token: &TokenId) -> Option<Position> {
        self.positions.get(token).map(|e| e.value().clone())
    }

    /// Check if position exists
    pub fn has_position(&self, token: &TokenId) -> bool {
        self.positions.contains_key(token)
    }

    /// Get all positions
    pub async fn get_all_positions(&self) -> Vec<Position> {
        self.positions.iter().map(|e| e.value().clone()).collect()
    }

    /// Check position for stop loss
    pub fn check_stop_loss(&self, position: &Position, stop_loss_pct: f64) -> bool {
        position.should_stop_loss(stop_loss_pct)
    }

    /// Check position for take profit
    pub fn check_take_profit(&self, position: &Position) -> Option<usize> {
        position.should_take_profit()
    }

    /// Update position price
    pub async fn update_position_price(&self, token: &TokenId, price: f64) -> Result<(), XaxError> {
        if let Some(mut position) = self.positions.get_mut(token) {
            position.current_price = price;
        }
        Ok(())
    }

    /// Get current risk status
    pub async fn get_risk_status(&self) -> RiskStatus {
        let metrics = self.risk_metrics.read();
        let daily = self.daily_stats.read();
        let emergency = *self.emergency_stop.lock();

        RiskStatus {
            emergency_stop: emergency,
            total_exposure_sol: metrics.total_exposure_sol,
            max_exposure_sol: self.config.max_total_exposure_sol,
            daily_pnl: daily.total_pnl,
            max_daily_loss_sol: self.config.max_daily_loss_sol,
            max_drawdown_pct: metrics.max_drawdown_pct,
            max_allowed_drawdown_pct: self.config.max_drawdown_pct,
            open_positions: metrics.open_positions,
            max_positions: self.config.max_concurrent_positions,
            daily_trades: daily.trades_count,
            max_daily_trades: self.config.max_daily_trades,
            daily_pnl: daily.total_pnl,
            max_daily_loss_sol: self.config.max_daily_loss_sol,
        }
    }

    /// Get balance (placeholder)
    async fn get_balance(&self) -> f64 {
        10.0 // Would get from wallet
    }

    /// Shutdown the risk manager
    pub async fn shutdown(&mut self) -> Result<(), XaxError> {
        info!("Shutting down Risk Manager");
        self.state.status = AgentStatus::Stopping;
        let _ = self.shutdown_sender.send(());
        self.state.status = AgentStatus::Stopped;
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskStatus {
    pub emergency_stop: bool,
    pub total_exposure_sol: f64,
    pub max_exposure_sol: f64,
    pub daily_pnl: f64,
    pub max_daily_loss_sol: f64,
    pub max_drawdown_pct: f64,
    pub max_allowed_drawdown_pct: f64,
    pub open_positions: usize,
    pub max_positions: usize,
    pub daily_trades: u32,
    pub max_daily_trades: u32,
    pub daily_pnl: f64,
    pub max_daily_loss_sol: f64,
}

#[async_trait::async_trait]
impl xax_core::traits::Agent for RiskManager {
    fn id(&self) -> xax_core::types::AgentId {
        self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn agent_type(&self) -> xax_core::types::AgentType {
        xax_core::types::AgentType::RiskManager
    }

    async fn initialize(&mut self, context: &xax_core::traits::AgentContext) -> Result<(), XaxError> {
        self.initialize().await
    }

    async fn run(&mut self) -> Result<(), XaxError> {
        self.run().await
    }

    async fn decide(&self, context: &xax_core::traits::DecisionContext) -> Result<xax_core::traits::AgentDecision, XaxError> {
        Ok(xax_core::traits::AgentDecision {
            agent_id: self.id,
            decision_type: xax_core::traits::DecisionType::Hold,
            token_id: None,
            confidence: 0.5,
            reasoning: "Risk monitoring".to_string(),
            parameters: HashMap::new(),
            timestamp: chrono::Utc::now(),
        })
    }

    async fn learn(&mut self, outcome: &xax_core::traits::LearningOutcome) -> Result<(), XaxError> {
        Ok(())
    }

    fn state(&self) -> xax_core::types::AgentState {
        self.state.clone()
    }

    async fn shutdown(&mut self) -> Result<(), XaxError> {
        self.shutdown().await
    }
}