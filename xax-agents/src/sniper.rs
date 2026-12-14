//! Sniper Agent - Autonomous pump.fun token sniper with memory and learning

use async_trait::async_trait;
use dashmap::DashMap;
use parking_lot::RwLock;
use rand::Rng;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc, Semaphore};
use tokio::time::{interval, timeout};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use xax_core::{
    types::*,
    traits::*,
    error::XaxError,
    constants::*,
    constants::trading::*,
    constants::discriminators::*,
    constants::pump_fun::*,
    constants::jito::*,
};

/// Sniper agent for autonomous pump.fun token sniping
pub struct SniperAgent {
    id: AgentId,
    name: String,
    config: SniperConfig,
    state: AgentState,
    memory: Arc<AgentMemory>,
    market_data: Arc<RwLock<HashMap<TokenId, MarketSnapshot>>>,
    positions: Arc<DashMap<TokenId, Position>>,
    trade_sender: mpsc::Sender<TradeRequest>,
    shutdown_sender: broadcast::Sender<()>,
    semaphore: Arc<Semaphore>,
    metrics: Arc<SniperMetrics>,
    last_scan: Instant,
    scan_count: u64,
    rng: rand::rngs::SmallRng,
}

/// Sniper agent configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SniperConfig {
    pub enabled: bool,
    pub scan_interval_ms: u64,
    pub min_buy_threshold_p10d: u64,
    pub max_buy_threshold_p10d: u64,
    pub sell_threshold_p10d: u64,
    pub position_size_sol: f64,
    pub max_concurrent_positions: usize,
    pub min_liquidity_sol: f64,
    pub min_holder_count: u32,
    pub max_holder_count: u32,
    pub stop_loss_pct: f64,
    pub take_profit_levels: Vec<f64>,
    pub max_position_duration_hours: u64,
    pub priority_fee_lamports: u64,
    pub slippage_bps: u16,
    pub use_jito_bundles: bool,
    pub jito_tip_lamports: u64,
    pub max_concurrent_scans: usize,
    pub min_cluster_strength: f64,
    pub require_cluster: bool,
    pub max_position_duration_hours: u64,
    pub cooldown_after_loss_secs: u64,
    pub max_daily_loss_sol: f64,
}

impl Default for SniperConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            scan_interval_ms: 5000,
            min_buy_threshold_p10d: 10,
            max_buy_threshold_p10d: 100,
            sell_threshold_p10d: 1000,
            position_size_sol: 0.5,
            max_concurrent_positions: 5,
            min_liquidity_sol: 5.0,
            min_holder_count: 50,
            max_holder_count: 5000,
            stop_loss_pct: 15.0,
            take_profit_levels: vec![30.0, 50.0, 100.0, 200.0, 500.0],
            max_position_duration_hours: 24,
            priority_fee_lamports: 15000,
            slippage_bps: 500,
            use_jito_bundles: true,
            jito_tip_lamports: 15000,
            max_concurrent_scans: 10,
            min_cluster_strength: 0.6,
            require_cluster: false,
            max_position_duration_hours: 24,
            cooldown_after_loss_secs: 300,
            max_daily_loss_sol: 2.0,
        }
    }
}

/// Sniper agent metrics
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct SniperMetrics {
    pub scans_completed: u64,
    pub tokens_found: u64,
    pub trades_attempted: u64,
    pub trades_executed: u64,
    pub trades_failed: u64,
    pub buys_executed: u64,
    pub sells_executed: u64,
    pub total_pnl_sol: f64,
    pub total_volume_sol: f64,
    pub total_fees_paid: u64,
    pub avg_execution_time_ms: f64,
    pub last_trade_time: Option<DateTime<Utc>>,
    pub daily_pnl: f64,
    pub daily_trades: u32,
    pub win_rate: f64,
    pub best_trade: Option<f64>,
    pub worst_trade: Option<f64>,
    pub current_drawdown_pct: f64,
    pub max_drawdown_pct: f64,
}

/// Agent memory for learning and context
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentMemory {
    pub agent_id: AgentId,
    pub trade_history: Vec<TradeMemory>,
    pub market_patterns: HashMap<String, MarketPattern>,
    pub token_performance: HashMap<TokenId, TokenPerformance>,
    pub cluster_memory: HashMap<Uuid, ClusterMemory>,
    pub strategy_params: StrategyParams,
    pub last_updated: DateTime<Utc>,
    pub total_experience: u64,
}

impl Default for AgentMemory {
    fn default() -> Self {
        Self {
            agent_id: Uuid::new_v4(),
            trade_history: Vec::new(),
            market_patterns: HashMap::new(),
            token_performance: HashMap::new(),
            cluster_memory: HashMap::new(),
            strategy_params: StrategyParams::default(),
            last_updated: Utc::now(),
            total_experience: 0,
        }
    }
}

/// Trade memory for learning
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeMemory {
    pub trade_id: TradeId,
    pub token_id: TokenId,
    pub direction: TradeDirection,
    pub entry_price: f64,
    pub exit_price: Option<f64>,
    pub quantity: u64,
    pub pnl: f64,
    pub pnl_pct: f64,
    pub duration_secs: u64,
    pub entry_time: DateTime<Utc>,
    pub exit_time: Option<DateTime<Utc>>,
    pub market_conditions: MarketSnapshot,
    pub cluster_id: Option<Uuid>,
    pub decision_reasoning: String,
    pub confidence: f64,
    pub outcome: TradeOutcome,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TradeOutcome {
    Win,
    Loss,
    Breakeven,
    Pending,
}

/// Market pattern for learning
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketPattern {
    pub pattern_id: Uuid,
    pub name: String,
    pub description: String,
    pub conditions: HashMap<String, f64>,
    pub success_rate: f64,
    pub avg_return: f64,
    pub occurrences: u64,
    pub last_seen: DateTime<Utc>,
    pub confidence: f64,
}

/// Token performance tracking
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TokenPerformance {
    pub token_id: TokenId,
    pub total_trades: u64,
    pub winning_trades: u64,
    pub losing_trades: u64,
    pub total_pnl: f64,
    pub avg_return: f64,
    pub best_return: f64,
    pub worst_return: f64,
    pub avg_hold_time_secs: u64,
    pub last_traded: Option<DateTime<Utc>>,
    pub win_rate: f64,
    pub sharpe_ratio: f64,
    pub max_drawdown_pct: f64,
}

/// Cluster memory
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ClusterMemory {
    pub cluster_id: Uuid,
    pub name: String,
    pub total_trades: u64,
    pub winning_trades: u64,
    pub total_pnl: f64,
    pub avg_return: f64,
    pub best_token: Option<TokenId>,
    pub worst_token: Option<TokenId>,
    pub avg_hold_time: u64,
    pub strength_trend: Vec<f64>,
}

/// Strategy parameters that evolve
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StrategyParams {
    pub buy_threshold_p10d: u64,
    pub sell_threshold_p10d: u64,
    pub position_size_sol: f64,
    pub stop_loss_pct: f64,
    pub take_profit_levels: Vec<f64>,
    pub priority_fee_lamports: u64,
    pub slippage_bps: u16,
    pub min_liquidity_sol: f64,
    pub min_holder_count: u32,
    pub max_holder_count: u32,
    pub max_position_duration_hours: u64,
    pub stop_loss_pct: f64,
    pub take_profit_levels: Vec<f64>,
    pub min_cluster_strength: f64,
    pub require_cluster: bool,
    pub last_updated: DateTime<Utc>,
    pub version: u32,
}

impl StrategyParams {
    pub fn from_config(config: &SniperConfig) -> Self {
        Self {
            buy_threshold_p10d: config.min_buy_threshold_p10d,
            sell_threshold_p10d: config.sell_threshold_p10d,
            position_size_sol: config.position_size_sol,
            stop_loss_pct: config.stop_loss_pct,
            take_profit_levels: config.take_profit_levels.clone(),
            priority_fee_lamports: config.priority_fee_lamports,
            slippage_bps: config.slippage_bps,
            min_liquidity_sol: config.min_liquidity_sol,
            min_holder_count: config.min_holder_count,
            max_holder_count: config.max_holder_count,
            max_position_duration_hours: config.max_position_duration_hours,
            min_cluster_strength: config.min_cluster_strength,
            require_cluster: config.require_cluster,
            last_updated: Utc::now(),
            version: 1,
        }
    }
}

/// Agent memory implementation
impl AgentMemory {
    pub fn new(agent_id: AgentId) -> Self {
        let mut memory = Self::default();
        memory.agent_id = agent_id;
        memory
    }

    /// Record a trade in memory
    pub fn record_trade(&mut self, trade: TradeMemory) {
        self.trade_history.push(trade.clone());
        self.total_experience += 1;
        self.last_updated = Utc::now();

        // Update token performance
        let perf = self.token_performance.entry(trade.token_id.clone()).or_default();
        perf.total_trades += 1;
        if trade.pnl > 0.0 {
            perf.winning_trades += 1;
        } else if trade.pnl < 0.0 {
            perf.losing_trades += 1;
        }
        perf.total_pnl += trade.pnl;
        if trade.pnl > perf.best_return {
            perf.best_return = trade.pnl;
        }
        if trade.pnl < perf.worst_return {
            perf.worst_return = trade.pnl;
        }
        perf.avg_return = perf.total_pnl / perf.total_trades as f64;
        perf.win_rate = perf.winning_trades as f64 / perf.total_trades as f64;
        perf.last_traded = Some(trade.entry_time);
    }

    /// Update token performance from completed trade
    pub fn update_token_performance(&mut self, trade: &TradeMemory) {
        if let Some(exit_price) = trade.exit_price {
            let perf = self.token_performance.entry(trade.token_id.clone()).or_default();
            perf.total_trades += 1;
            if trade.pnl > 0.0 {
                perf.winning_trades += 1;
            } else {
                perf.losing_trades += 1;
            }
            perf.total_pnl += trade.pnl;
            if trade.pnl > perf.best_return {
                perf.best_return = trade.pnl;
            }
            if trade.pnl < perf.worst_return {
                perf.worst_return = trade.pnl;
            }
            perf.avg_return = perf.total_pnl / perf.total_trades as f64;
            perf.win_rate = perf.winning_trades as f64 / perf.total_trades as f64;
            perf.avg_hold_time_secs = (perf.avg_hold_time_secs * (perf.total_trades - 1) as u64 + trade.duration_secs) / perf.total_trades;
            perf.last_traded = Some(trade.exit_time.unwrap_or(Utc::now()));

            // Calculate Sharpe
            if perf.total_trades > 10 {
                let returns: Vec<f64> = self.trade_history.iter()
                    .filter(|t| t.token_id == trade.token_id && t.outcome != TradeOutcome::Pending)
                    .map(|t| t.pnl_pct)
                    .collect();
                if returns.len() > 1 {
                    let mean = returns.iter().sum::<f64>() / returns.len() as f64;
                    let std = (returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / returns.len() as f64).sqrt();
                    if std > 0.0 {
                        perf.sharpe_ratio = mean / std * (252.0 * 24.0 * 60.0 / perf.avg_hold_time_secs as f64).sqrt();
                    }
                }
            }
        }
    }

    /// Get similar trades for pattern matching
    pub fn get_similar_trades(&self, conditions: &HashMap<String, f64>, threshold: f64) -> Vec<&TradeMemory> {
        self.trade_history.iter()
            .filter(|t| {
                let mut matches = 0;
                let mut total = 0;
                for (k, v) in conditions {
                    if let Some(tv) = t.market_conditions.metadata.get(k) {
                        total += 1;
                        if (tv - v).abs() / v.max(0.001) < threshold {
                            matches += 1;
                        }
                    }
                }
                total > 0 && (matches as f64 / total as f64) > 0.7
            })
            .collect()
    }

    /// Update strategy parameters based on learning
    pub fn update_strategy(&mut self, new_params: StrategyParams) {
        self.strategy_params = new_params;
        self.strategy_params.version += 1;
        self.strategy_params.last_updated = Utc::now();
    }

    /// Get recent trades for analysis
    pub fn get_recent_trades(&self, limit: usize) -> Vec<&TradeMemory> {
        self.trade_history.iter().rev().take(limit).collect()
    }

    /// Get trades for a specific token
    pub fn get_token_trades(&self, token: &TokenId) -> Vec<&TradeMemory> {
        self.trade_history.iter().filter(|t| t.token_id == *token).collect()
    }

    /// Get winning patterns
    pub fn get_winning_patterns(&self, min_occurrences: u64) -> Vec<MarketPattern> {
        self.market_patterns.values()
            .filter(|p| p.occurrences >= min_occurrences && p.success_rate > 0.55)
            .cloned()
            .collect()
    }
}

impl SniperAgent {
    /// Create a new sniper agent
    pub fn new(
        config: SniperConfig,
        trade_sender: mpsc::Sender<TradeRequest>,
        memory: Arc<AgentMemory>,
    ) -> Self {
        let id = Uuid::new_v4();
        let (shutdown_sender, _) = broadcast::channel(1);

        Self {
            id: Uuid::new_v4(),
            name: "X2Y2-Sniper".to_string(),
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
            memory,
            market_data: Arc::new(RwLock::new(HashMap::new())),
            positions: Arc::new(DashMap::new()),
            trade_sender,
            shutdown_sender,
            semaphore: Arc::new(Semaphore::new(10)),
            metrics: Arc::new(SniperMetrics::default()),
            last_scan: Instant::now(),
            scan_count: 0,
            rng: rand::rngs::SmallRng::from_entropy(),
        }
    }

    /// Initialize the agent
    pub async fn initialize(&mut self) -> Result<(), XaxError> {
        info!("Initializing Sniper Agent: {}", self.name);
        self.state.status = AgentStatus::Running;
        info!("Sniper Agent initialized: {}", self.id);
        Ok(())
    }

    /// Main agent loop
    pub async fn run(&mut self) -> Result<(), XaxError> {
        info!("Starting Sniper Agent main loop");

        let mut scan_interval = interval(Duration::from_millis(self.config.scan_interval_ms));
        let mut position_check_interval = interval(Duration::from_secs(10));
        let mut metrics_interval = interval(Duration::from_secs(60));
        let mut learning_interval = interval(Duration::from_secs(300));

        loop {
            tokio::select! {
                _ = scan_interval.tick() => {
                    if self.config.enabled {
                        if let Err(e) = self.scan_and_execute().await {
                            error!("Scan error: {}", e);
                            self.metrics.trades_failed += 1;
                        }
                    }
                }
                _ = position_check_interval.tick() => {
                    if let Err(e) = self.check_positions().await {
                        error!("Position check error: {}", e);
                    }
                }
                _ = metrics_interval.tick() => {
                    self.update_metrics().await;
                }
                _ = learning_interval.tick() => {
                    if let Err(e) = self.run_learning_cycle().await {
                        error!("Learning cycle error: {}", e);
                    }
                }
            }
        }
    }

    /// Scan for new tokens and execute trades
    async fn scan_and_execute(&mut self) -> Result<(), XaxError> {
        let start = Instant::now();
        self.scan_count += 1;
        self.metrics.scans_completed += 1;
        self.last_scan = Instant::now();

        // Get new token listings from pump.fun
        let new_tokens = self.get_new_tokens().await?;

        for token in new_tokens {
            if !self.config.enabled {
                break;
            }

            // Check if we already have a position
            if self.positions.contains_key(&token) {
                continue;
            }

            // Check position limits
            if self.positions.len() >= self.config.max_concurrent_positions {
                break;
            }

            // Check daily loss limit
            if self.metrics.daily_loss >= self.config.max_daily_loss_sol {
                warn!("Daily loss limit reached, stopping scans");
                break;
            }

            // Analyze token
            if let Ok(should_buy) = self.analyze_token(&token).await {
                if should_buy {
                    self.execute_buy(&token).await?;
                }
            }

            self.metrics.tokens_found += 1;
        }

        self.metrics.avg_execution_time_ms = start.elapsed().as_millis() as f64;
        Ok(())
    }

    /// Analyze a token for trading opportunity
    async fn analyze_token(&self, token: &TokenId) -> Result<bool, XaxError> {
        // Get market snapshot
        let snapshot = self.get_market_snapshot(token).await?;

        // Check basic filters
        if snapshot.liquidity_sol < self.config.min_liquidity_sol {
            return Ok(false);
        }

        if snapshot.holders < self.config.min_holder_count
            || snapshot.holders > self.config.max_holder_count {
            return Ok(false);
        }

        // Check p10d thresholds
        if snapshot.price_sol > 0.0 {
            let p10d = self.calculate_p10d(snapshot.price_sol);
            if p10d < self.config.min_buy_threshold_p10d
                || p10d > self.config.max_buy_threshold_p10d {
                return Ok(false);
            }
        }

        // Check cluster if required
        if self.config.require_cluster {
            let clusters = self.get_clusters_for_token(token).await?;
            let has_strong_cluster = clusters.iter().any(|c| c.strength >= self.config.min_cluster_strength);
            if !has_strong_cluster {
                return Ok(false);
            }
        }

        // Check memory for similar patterns
        if let Some(pattern) = self.check_memory_patterns(&token).await? {
            if pattern.success_rate < 0.4 {
                return Ok(false);
            }
        }

        // Check token performance history
        if let Some(perf) = self.memory.token_performance.get(token) {
            if perf.win_rate < 0.3 && perf.total_trades > 10 {
                return Ok(false);
            }
        }

        Ok(true)
    }

    /// Execute a buy order
    async fn execute_buy(&self, token: &TokenId) -> Result<(), XaxError> {
        let _permit = self.semaphore.acquire().await?;
        let start = Instant::now();

        let request = TradeRequest {
            token: token.clone(),
            direction: TradeDirection::Buy,
            amount_sol: self.config.position_size_sol,
            slippage_bps: self.config.slippage_bps,
            priority_fee: self.config.priority_fee_lamports,
        };

        self.metrics.trades_attempted += 1;

        match self.trade_sender.send(request).await {
            Ok(_) => {
                self.metrics.trades_executed += 1;
                self.metrics.buys_executed += 1;
                self.metrics.total_volume_sol += self.config.position_size_sol;
                self.metrics.last_trade_time = Some(Utc::now());
                self.metrics.avg_execution_time_ms = start.elapsed().as_millis() as f64;
                info!("Buy executed for {}: {:.4} SOL", token.symbol, self.config.position_size_sol);
                Ok(())
            }
            Err(e) => {
                self.metrics.trades_failed += 1;
                error!("Buy failed for {}: {}", token.symbol, e);
                Err(XaxError::TradeExecution(e.to_string()))
            }
        }
    }

    /// Check and manage open positions
    async fn check_positions(&mut self) -> Result<(), XaxError> {
        let mut to_remove = Vec::new();

        for entry in self.positions.iter() {
            let position = entry.value();
            let token = entry.key();

            // Update current price
            if let Ok(snapshot) = self.get_market_snapshot(token).await {
                let current_price = snapshot.price_sol;

                // Check stop loss
                if position.should_stop_loss(self.config.stop_loss_pct) {
                    info!("Stop loss triggered for {}", token.symbol);
                    self.execute_sell(token, position.quantity, CloseReason::StopLoss).await?;
                    to_remove.push(token.clone());
                    continue;
                }

                // Check take profit
                if let Some(tp_index) = position.should_take_profit() {
                    info!("Take profit {} triggered for {}", tp_index, token.symbol);
                    self.execute_sell(token, position.quantity, CloseReason::TakeProfit).await?;
                    to_remove.push(token.clone());
                    continue;
                }

                // Check trailing stop
                if let Some(trailing) = position.trailing_stop {
                    if snapshot.price_sol <= trailing {
                        info!("Trailing stop triggered for {}", token.symbol);
                        self.execute_sell(token, position.quantity, CloseReason::TrailingStop).await?;
                        to_remove.push(token.clone());
                        continue;
                    }
                }

                // Check duration
                let duration_hours = (Utc::now() - position.entry_time).num_hours() as u64;
                if duration_hours >= self.config.max_position_duration_hours {
                    info!("Duration limit reached for {}", token.symbol);
                    self.execute_sell(token, position.quantity, CloseReason::TimeLimit).await?;
                    to_remove.push(token.clone());
                    continue;
                }

                // Update trailing stop
                position.update_trailing_stop(5.0);
            }
        }

        for token in to_remove {
            self.positions.remove(&token);
        }

        Ok(())
    }

    /// Execute a sell order
    async fn execute_sell(&self, token: &TokenId, amount: u64, reason: CloseReason) -> Result<(), XaxError> {
        let request = TradeRequest {
            token: token.clone(),
            direction: TradeDirection::Sell,
            amount_sol: 0.0,
            slippage_bps: self.config.slippage_bps,
            priority_fee: self.config.priority_fee_lamports,
        };

        self.trade_sender.send(request).await?;
        self.metrics.sells_executed += 1;
        self.metrics.trades_executed += 1;

        info!("Sell executed for {}: {} tokens ({:?})", token.symbol, amount, reason);
        Ok(())
    }

    /// Get market snapshot for a token
    async fn get_market_snapshot(&self, token: &TokenId) -> Result<MarketSnapshot, XaxError> {
        // Check cache first
        if let Some(snapshot) = self.market_data.read().get(token) {
            if snapshot.timestamp > Utc::now() - chrono::Duration::seconds(30) {
                return Ok(snapshot.clone());
            }
        }

        // Fetch fresh data (placeholder - would call pump.fun client)
        let snapshot = MarketSnapshot {
            token_id: token.clone(),
            price_sol: 0.000001,
            price_usd: None,
            volume_24h: 100.0,
            volume_1h: 10.0,
            price_change_1h: 0.0,
            price_change_24h: 0.0,
            liquidity_sol: 50.0,
            holders: 100,
            transactions_1h: 50,
            timestamp: Utc::now(),
        };

        self.market_data.write().insert(token.clone(), snapshot.clone());
        Ok(snapshot)
    }

    /// Get new token listings
    async fn get_new_tokens(&self) -> Result<Vec<TokenId>, XaxError> {
        // Placeholder - would call pump.fun API
        Ok(vec![])
    }

    /// Get market snapshot for token
    async fn get_market_snapshot(&self, token: &TokenId) -> Result<MarketSnapshot, XaxError> {
        self.get_market_snapshot(token).await
    }

    /// Get clusters for token
    async fn get_clusters_for_token(&self, token: &TokenId) -> Result<Vec<Cluster>, XaxError> {
        Ok(vec![])
    }

    /// Check memory patterns for token
    async fn check_memory_patterns(&self, token: &TokenId) -> Result<Option<MarketPattern>, XaxError> {
        let conditions = HashMap::new();
        let similar = self.memory.get_similar_trades(&conditions, 0.1);
        if similar.is_empty() {
            return Ok(None);
        }

        let win_rate = similar.iter().filter(|t| t.outcome == TradeOutcome::Win).count() as f64 / similar.len() as f64;
        if win_rate > 0.5 {
            Ok(Some(MarketPattern {
                pattern_id: Uuid::new_v4(),
                name: "Similar historical pattern".to_string(),
                description: "Similar market conditions found".to_string(),
                conditions: HashMap::new(),
                success_rate: win_rate,
                avg_return: similar.iter().map(|t| t.pnl_pct).sum::<f64>() / similar.len() as f64,
                occurrences: similar.len() as u64,
                last_seen: Utc::now(),
                confidence: win_rate,
            }))
        } else {
            Ok(None)
        }
    }

    /// Update metrics
    async fn update_metrics(&self) {
        // Update daily P&L, win rate, etc.
        let total = self.metrics.trades_executed as f64;
        if total > 0.0 {
            self.metrics.win_rate = self.metrics.trades_executed as f64 / total;
        }
    }

    /// Run learning cycle
    async fn run_learning_cycle(&mut self) -> Result<(), XaxError> {
        // Update token performance from completed trades
        // Update strategy parameters based on performance
        // Update market patterns

        // Update strategy params based on recent performance
        let recent_trades = self.memory.get_recent_trades(50);
        if recent_trades.len() > 20 {
            let win_rate = recent_trades.iter()
                .filter(|t| t.outcome == TradeOutcome::Win)
                .count() as f64 / recent_trades.len() as f64;

            let avg_return = recent_trades.iter()
                .map(|t| t.pnl_pct)
                .sum::<f64>() / recent_trades.len() as f64;

            // Adjust parameters based on performance
            let mut new_params = self.memory.strategy_params.clone();

            if win_rate < 0.4 {
                // Too many losses - tighten criteria
                new_params.buy_threshold_p10d = (new_params.buy_threshold_p10d as f64 * 1.1) as u64;
                new_params.stop_loss_pct = (new_params.stop_loss_pct * 0.95).max(5.0);
            } else if win_rate > 0.6 && avg_return > 0.0 {
                // Good performance - can be slightly more aggressive
                new_params.buy_threshold_p10d = (new_params.buy_threshold_p10d as f64 * 0.95).max(5) as u64;
            }

            new_params.last_updated = Utc::now();
            self.memory.update_strategy(new_params);
        }

        // Update market patterns
        self.update_market_patterns().await?;

        Ok(())
    }

    /// Update market patterns from trade history
    async fn update_market_patterns(&mut self) -> Result<(), XaxError> {
        // Analyze recent trades for patterns
        let recent = self.memory.get_recent_trades(100);

        // Group by market conditions
        let mut patterns: HashMap<String, Vec<&TradeMemory>> = HashMap::new();

        for trade in recent {
            let key = format!(
                "cluster_{}_holders_{}_liq_{}",
                trade.cluster_id.map(|c| c.to_string()).unwrap_or("none".to_string()),
                (trade.market_conditions.holders / 100) * 100,
                (trade.market_conditions.liquidity_sol / 10.0) as u64 * 10
            );
            patterns.entry(key).or_default().push(trade);
        }

        // Create patterns from groups
        for (key, trades) in patterns {
            if trades.len() >= 5 {
                let win_rate = trades.iter().filter(|t| t.outcome == TradeOutcome::Win).count() as f64 / trades.len() as f64;
                let avg_return = trades.iter().map(|t| t.pnl_pct).sum::<f64>() / trades.len() as f64;

                let pattern = MarketPattern {
                    pattern_id: Uuid::new_v4(),
                    name: key,
                    description: format!("Pattern with {:.1}% win rate", win_rate * 100.0),
                    conditions: HashMap::new(),
                    success_rate: win_rate,
                    avg_return,
                    occurrences: trades.len() as u64,
                    last_seen: Utc::now(),
                    confidence: win_rate,
                };

                self.memory.market_patterns.insert(pattern.pattern_id, pattern);
            }
        }

        Ok(())
    }

    /// Shutdown the agent
    pub async fn shutdown(&mut self) -> Result<(), XaxError> {
        info!("Shutting down Sniper Agent");
        self.state.status = AgentStatus::Stopping;
        let _ = self.shutdown_sender.send(());
        self.state.status = AgentStatus::Stopped;
        Ok(())
    }
}

#[async_trait]
impl Agent for SniperAgent {
    fn id(&self) -> AgentId {
        self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn agent_type(&self) -> AgentType {
        AgentType::SniperAuto
    }

    async fn initialize(&mut self, context: &AgentContext) -> Result<(), XaxError> {
        self.initialize().await
    }

    async fn run(&mut self) -> Result<(), XaxError> {
        self.run().await
    }

    async fn decide(&self, context: &DecisionContext) -> Result<AgentDecision, XaxError> {
        // Make trading decision based on context
        Ok(AgentDecision {
            agent_id: self.id,
            decision_type: DecisionType::Hold,
            token_id: None,
            confidence: 0.5,
            reasoning: "Hold - monitoring".to_string(),
            parameters: HashMap::new(),
            timestamp: Utc::now(),
        })
    }

    async fn learn(&mut self, outcome: &LearningOutcome) -> Result<(), XaxError> {
        // Learn from outcome
        let trade_memory = TradeMemory {
            trade_id: outcome.trade_id,
            token_id: outcome.market_conditions.token_id.clone(),
            direction: outcome.decision.decision_type.into(),
            entry_price: 0.0,
            exit_price: None,
            quantity: 0,
            pnl: outcome.pnl,
            pnl_pct: 0.0,
            duration_secs: outcome.duration_secs,
            entry_time: Utc::now(),
            exit_time: None,
            market_conditions: outcome.market_conditions.clone(),
            cluster_id: None,
            decision_reasoning: outcome.decision.reasoning.clone(),
            confidence: outcome.decision.confidence,
            outcome: if outcome.pnl > 0.0 { TradeOutcome::Win } else { TradeOutcome::Loss },
        };

        self.memory.record_trade(trade_memory);
        Ok(())
    }

    fn state(&self) -> AgentState {
        self.state.clone()
    }

    async fn shutdown(&mut self) -> Result<(), XaxError> {
        self.shutdown().await
    }
}

impl From<DecisionType> for TradeDirection {
    fn from(dt: DecisionType) -> Self {
        match dt {
            DecisionType::Buy => TradeDirection::Buy,
            DecisionType::Sell => TradeDirection::Sell,
            _ => TradeDirection::Buy,
        }
    }
}