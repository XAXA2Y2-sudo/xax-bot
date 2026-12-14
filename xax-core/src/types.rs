//! Core type definitions for X2Y2 trading system

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use solana_sdk::pubkey::Pubkey;
use std::collections::HashMap;
use uuid::Uuid;

/// Unique identifier for trades
pub type TradeId = Uuid;
/// Unique identifier for agents
pub type AgentId = Uuid;
/// Unique identifier for sessions
pub type SessionId = Uuid;

/// Wallet configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletConfig {
    pub keypair_path: Option<String>,
    pub private_key_base64: Option<String>,
    pub rpc_url: String,
    pub ws_url: Option<String>,
}

/// Trading pair / token info
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct TokenId {
    pub mint: Pubkey,
    pub symbol: String,
    pub name: String,
}

impl TokenId {
    pub fn new(mint: Pubkey, symbol: String, name: String) -> Self {
        Self { mint, symbol, name }
    }

    pub fn short(&self) -> String {
        format!("{}...{}", &self.symbol.chars().take(4).collect::<String>(),
                &self.mint.to_string().chars().rev().take(4).collect::<String>())
    }
}

/// Bonding curve state for pump.fun tokens
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BondingCurveState {
    pub token_mint: Pubkey,
    pub virtual_sol_reserves: u64,
    pub virtual_token_reserves: u64,
    pub real_sol_reserves: u64,
    pub real_token_reserves: u64,
    pub total_supply: u64,
    pub complete: bool,
    pub creator: Pubkey,
    pub created_at: DateTime<Utc>,
}

impl BondingCurveState {
    /// Calculate price in SOL per token
    pub fn price_sol_per_token(&self) -> f64 {
        if self.virtual_token_reserves == 0 {
            return 0.0;
        }
        (self.virtual_sol_reserves as f64 / 1e9) / (self.virtual_token_reserves as f64)
    }

    /// Calculate tokens received for SOL amount
    pub fn tokens_for_sol(&self, sol_amount: f64) -> u64 {
        let sol_lamports = (sol_amount * 1e9) as u128;
        let sol_reserves = self.virtual_sol_reserves as u128;
        let token_reserves = self.virtual_token_reserves as u128;

        // x * y = k formula
        // (sol_reserves + sol_lamports) * (token_reserves - tokens_out) = sol_reserves * token_reserves
        // tokens_out = token_reserves - (sol_reserves * token_reserves) / (sol_reserves + sol_lamports)
        if sol_reserves + sol_lamports == 0 {
            return 0;
        }

        let tokens_out = token_reserves.saturating_sub(
            (sol_reserves * token_reserves) / (sol_reserves + sol_lamports)
        );

        tokens_out as u64
    }

    /// Calculate SOL received for token amount
    pub fn sol_for_tokens(&self, token_amount: u64) -> u64 {
        let token_amount = token_amount as u128;
        let sol_reserves = self.virtual_sol_reserves as u128;
        let token_reserves = self.virtual_token_reserves as u128;

        if token_reserves <= token_amount {
            return self.virtual_sol_reserves;
        }

        let sol_out = sol_reserves - (sol_reserves * token_reserves) / (token_reserves + token_amount);
        sol_out as u64
    }
}

/// Trade direction
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum TradeDirection {
    Buy,
    Sell,
}

impl TradeDirection {
    pub fn opposite(&self) -> Self {
        match self {
            TradeDirection::Buy => TradeDirection::Sell,
            TradeDirection::Sell => TradeDirection::Buy,
        }
    }
}

/// Trade status
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum TradeStatus {
    Pending,
    Submitted,
    Confirmed,
    Failed,
    Cancelled,
}

/// Trade execution result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeResult {
    pub trade_id: TradeId,
    pub token_id: TokenId,
    pub direction: TradeDirection,
    pub amount_sol: f64,
    pub amount_tokens: u64,
    pub price_sol_per_token: f64,
    pub signature: String,
    pub status: TradeStatus,
    pub timestamp: DateTime<Utc>,
    pub bundle_id: Option<String>,
    pub error: Option<String>,
    pub fees_paid: u64,
    pub slippage_bps: u16,
}

/// Position tracking
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    pub position_id: Uuid,
    pub token_id: TokenId,
    pub entry_price: f64,
    pub quantity: u64,
    pub entry_time: DateTime<Utc>,
    pub entry_trade_id: TradeId,
    pub current_price: f64,
    pub unrealized_pnl: f64,
    pub realized_pnl: f64,
    pub stop_loss: Option<f64>,
    pub take_profit_levels: Vec<f64>,
    pub take_profit_executed: Vec<bool>,
    pub trailing_stop: Option<f64>,
    pub highest_price: f64,
}

/// Agent decision
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentDecision {
    pub agent_id: AgentId,
    pub decision_type: DecisionType,
    pub token_id: Option<TokenId>,
    pub confidence: f64,
    pub reasoning: String,
    pub parameters: HashMap<String, serde_json::Value>,
    pub timestamp: DateTime<Utc>,
}

/// Decision types
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum DecisionType {
    Buy,
    Sell,
    Hold,
    AdjustStopLoss,
    AdjustTakeProfit,
    Rebalance,
    EmergencyExit,
    Skip,
}

/// Market data snapshot
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketSnapshot {
    pub token_id: TokenId,
    pub price_sol: f64,
    pub price_usd: Option<f64>,
    pub volume_24h: f64,
    pub volume_1h: f64,
    pub price_change_1h: f64,
    pub price_change_24h: f64,
    pub liquidity_sol: f64,
    pub holders: u32,
    pub transactions_1h: u32,
    pub timestamp: DateTime<Utc>,
}

/// Cluster/Narrative detection result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cluster {
    pub cluster_id: Uuid,
    pub name: String,
    pub description: String,
    pub tokens: Vec<TokenId>,
    pub strength: f64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub metadata: HashMap<String, serde_json::Value>,
}

/// Bundle configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleConfig {
    pub use_jito: bool,
    pub use_bloxroute: bool,
    pub jito_tip_lamports: u64,
    pub bloxroute_auth_header: Option<String>,
    pub max_bundle_size: usize,
    pub tip_lamports: u64,
}

/// Risk parameters
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskParameters {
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
}

/// Learning configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LearningConfig {
    pub enabled: bool,
    pub model_path: String,
    pub update_interval_hours: u64,
    pub min_trades_for_update: usize,
    pub learning_rate: f64,
    pub batch_size: usize,
    pub exploration_rate: f64,
    pub exploration_decay: f64,
    pub min_exploration_rate: f64,
}

/// Session state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub session_id: SessionId,
    pub start_time: DateTime<Utc>,
    pub end_time: Option<DateTime<Utc>>,
    pub initial_balance: f64,
    pub current_balance: f64,
    pub total_pnl: f64,
    pub total_trades: u64,
    pub winning_trades: u64,
    pub losing_trades: u64,
    pub max_drawdown: f64,
    pub max_drawdown_pct: f64,
    pub total_volume: f64,
    pub total_fees: u64,
    pub best_trade: Option<TradeResult>,
    pub worst_trade: Option<TradeResult>,
    pub status: SessionStatus,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Running,
    Paused,
    Stopped,
    EmergencyStopped,
    Completed,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            session_id: Uuid::new_v4(),
            start_time: Utc::now(),
            end_time: None,
            initial_balance: 0.0,
            current_balance: 0.0,
            total_pnl: 0.0,
            total_trades: 0,
            winning_trades: 0,
            losing_trades: 0,
            max_drawdown: 0.0,
            max_drawdown_pct: 0.0,
            total_volume: 0.0,
            total_fees: 0,
            best_trade: None,
            worst_trade: None,
            status: SessionStatus::Running,
        }
    }
}

/// System metrics
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SystemMetrics {
    pub cpu_usage: f64,
    pub memory_usage_mb: f64,
    pub network_latency_ms: f64,
    pub rpc_latency_ms: f64,
    pub ws_latency_ms: f64,
    pub trades_per_minute: f64,
    pub success_rate: f64,
    pub avg_execution_time_ms: f64,
    pub queue_depth: usize,
    pub memory_usage_bytes: u64,
    pub cpu_cores: usize,
}

/// WebSocket message types
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WsMessage {
    Subscribe { channels: Vec<String> },
    Unsubscribe { channels: Vec<String> },
    TradeUpdate { trade: TradeResult },
    PositionUpdate { position: Position },
    MarketUpdate { snapshot: MarketSnapshot },
    ClusterUpdate { cluster: Cluster },
    MetricsUpdate { metrics: SystemMetrics },
    SessionUpdate { session: Session },
    ConfigUpdate { config: serde_json::Value },
    Error { message: String },
    Pong,
}

impl MarketSnapshot {
    pub fn price_momentum(&self) -> f64 {
        self.price_change_1h + self.price_change_24h * 0.1
    }

    pub fn is_hot(&self) -> bool {
        self.price_change_1h > 0.5 && self.volume_1h > 10.0
    }
}

impl Position {
    pub fn pnl_pct(&self) -> f64 {
        if self.entry_price == 0.0 {
            return 0.0;
        }
        (self.current_price - self.entry_price) / self.entry_price * 100.0
    }

    pub fn should_stop_loss(&self, stop_loss_pct: f64) -> bool {
        if let Some(sl) = self.stop_loss {
            return self.current_price <= sl;
        }
        self.pnl_pct() <= -stop_loss_pct
    }

    pub fn should_take_profit(&self) -> Option<usize> {
        for (i, (tp, executed)) in self.take_profit_levels.iter()
            .zip(self.take_profit_executed.iter()).enumerate() {
            if !executed && self.current_price >= *tp {
                return Some(i);
            }
        }
        None
    }

    pub fn update_trailing_stop(&mut self, trailing_pct: f64) {
        if self.current_price > self.highest_price {
            self.highest_price = self.current_price;
            self.trailing_stop = Some(self.highest_price * (1.0 - trailing_pct / 100.0));
        }
    }
}