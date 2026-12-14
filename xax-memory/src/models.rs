//! Database models for X2Y2 trading system

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use xax_core::types::*;

/// Trade model for database
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct TradeModel {
    pub trade_id: Uuid,
    pub session_id: Uuid,
    pub token_mint: String,
    pub token_symbol: String,
    pub token_name: String,
    pub direction: String,
    pub amount_sol: f64,
    pub amount_tokens: i64,
    pub price_sol_per_token: f64,
    pub signature: String,
    pub status: String,
    pub bundle_id: Option<String>,
    pub error: Option<String>,
    pub fees_paid: i64,
    pub slippage_bps: i32,
    pub pnl: f64,
    pub pnl_pct: f64,
    pub duration_secs: i64,
    pub entry_time: DateTime<Utc>,
    pub exit_time: Option<DateTime<Utc>>,
    pub cluster_id: Option<Uuid>,
    pub decision_reasoning: Option<String>,
    pub confidence: f64,
    pub outcome: Option<String>,
    pub market_conditions: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Position model for database
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct PositionModel {
    pub position_id: Uuid,
    pub session_id: Uuid,
    pub token_mint: String,
    pub token_symbol: String,
    pub token_name: String,
    pub entry_price: f64,
    pub quantity: i64,
    pub entry_time: DateTime<Utc>,
    pub entry_trade_id: Uuid,
    pub current_price: f64,
    pub unrealized_pnl: f64,
    pub realized_pnl: f64,
    pub stop_loss: Option<f64>,
    pub take_profit_levels: serde_json::Value,
    pub take_profit_executed: serde_json::Value,
    pub trailing_stop: Option<f64>,
    pub highest_price: f64,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Session model for database
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct SessionModel {
    pub session_id: Uuid,
    pub start_time: DateTime<Utc>,
    pub end_time: Option<DateTime<Utc>>,
    pub initial_balance: f64,
    pub current_balance: f64,
    pub total_pnl: f64,
    pub total_trades: i64,
    pub winning_trades: i64,
    pub losing_trades: i64,
    pub max_drawdown: f64,
    pub max_drawdown_pct: f64,
    pub total_volume: f64,
    pub total_fees: i64,
    pub best_trade_id: Option<Uuid>,
    pub worst_trade_id: Option<Uuid>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Strategy model for database
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct StrategyModel {
    pub strategy_id: Uuid,
    pub version: i32,
    pub name: String,
    pub parameters: serde_json::Value,
    pub score: f64,
    pub parent_version: Option<i32>,
    pub created_at: DateTime<Utc>,
    pub activated_at: Option<DateTime<Utc>>,
    pub deactivated_at: Option<DateTime<Utc>>,
    pub is_active: bool,
    pub metadata: serde_json::Value,
}

/// Hypothesis model for database
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct HypothesisModel {
    pub hypothesis_id: Uuid,
    pub strategy_version: i32,
    pub hypothesis_text: String,
    pub variable_changed: String,
    pub old_value: serde_json::Value,
    pub new_value: serde_json::Value,
    pub predicted_impact: f64,
    pub confidence: f64,
    pub status: String,
    pub actual_impact: Option<f64>,
    pub verified_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
}

/// Market snapshot model for database
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct MarketSnapshotModel {
    pub snapshot_id: Uuid,
    pub token_mint: String,
    pub token_symbol: String,
    pub token_name: String,
    pub price_sol: f64,
    pub price_usd: Option<f64>,
    pub volume_24h: f64,
    pub volume_1h: f64,
    pub price_change_1h: f64,
    pub price_change_24h: f64,
    pub liquidity_sol: f64,
    pub holders: i32,
    pub transactions_1h: i32,
    pub timestamp: DateTime<Utc>,
}

/// Cluster model for database
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ClusterModel {
    pub cluster_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub keywords: serde_json::Value,
    pub tokens: serde_json::Value,
    pub strength: f64,
    pub status: String,
    pub formed_at: DateTime<Utc>,
    pub last_updated: DateTime<Utc>,
    pub dissolved_at: Option<DateTime<Utc>>,
    pub metadata: serde_json::Value,
}

/// Agent state model for database
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct AgentStateModel {
    pub agent_id: Uuid,
    pub name: String,
    pub agent_type: String,
    pub status: String,
    pub last_decision: Option<DateTime<Utc>>,
    pub total_decisions: i64,
    pub successful_decisions: i64,
    pub total_pnl: f64,
    pub last_error: Option<String>,
    pub metadata: serde_json::Value,
    pub updated_at: DateTime<Utc>,
}

/// System metrics model for database
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct SystemMetricsModel {
    pub metrics_id: Uuid,
    pub timestamp: DateTime<Utc>,
    pub cpu_usage: f64,
    pub memory_usage_mb: f64,
    pub network_latency_ms: f64,
    pub rpc_latency_ms: f64,
    pub ws_latency_ms: f64,
    pub trades_per_minute: f64,
    pub success_rate: f64,
    pub avg_execution_time_ms: f64,
    pub queue_depth: i32,
    pub memory_usage_bytes: i64,
    pub cpu_cores: i32,
}

/// Agent decision model for database
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct AgentDecisionModel {
    pub decision_id: Uuid,
    pub agent_id: Uuid,
    pub decision_type: String,
    pub token_mint: Option<String>,
    pub confidence: f64,
    pub reasoning: String,
    pub parameters: serde_json::Value,
    pub timestamp: DateTime<Utc>,
    pub outcome: Option<String>,
}

/// Learning outcome model for database
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct LearningOutcomeModel {
    pub outcome_id: Uuid,
    pub trade_id: Uuid,
    pub agent_id: Uuid,
    pub decision_type: String,
    pub token_mint: String,
    pub pnl: f64,
    pub duration_secs: i64,
    pub market_conditions: serde_json::Value,
    pub reward: f64,
    pub state_features: serde_json::Value,
    pub action_taken: String,
    pub created_at: DateTime<Utc>,
}

/// System event model for database
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct SystemEventModel {
    pub event_id: Uuid,
    pub event_type: String,
    pub component: String,
    pub message: String,
    pub severity: String,
    pub data: serde_json::Value,
    pub timestamp: DateTime<Utc>,
    pub resolved: bool,
}

/// Configuration model for database
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ConfigModel {
    pub config_key: String,
    pub config_value: serde_json::Value,
    pub description: Option<String>,
    pub is_secret: bool,
    pub updated_at: DateTime<Utc>,
    pub updated_by: Option<String>,
}

/// Convert from domain types to database models
impl From<TradeResult> for TradeModel {
    fn from(trade: TradeResult) -> Self {
        Self {
            trade_id: trade.trade_id,
            session_id: Uuid::new_v4(), // Would be set from context
            token_mint: trade.token_address.to_string(),
            token_symbol: trade.token_address.chars().take(4).collect(),
            token_name: trade.token_address.clone(),
            direction: format!("{:?}", trade.trade_type).to_lowercase(),
            amount_sol: trade.amount_sol,
            amount_tokens: trade.amount as i64,
            price_sol_per_token: trade.amount_sol / trade.amount as f64,
            signature: trade.signature,
            status: format!("{:?}", trade.status).to_lowercase(),
            bundle_id: trade.bundle_id,
            error: trade.error,
            fees_paid: trade.fees_paid as i64,
            slippage_bps: 0, // Would be set from request
            pnl: trade.pnl,
            pnl_pct: 0.0,
            duration_secs: 0,
            entry_time: trade.timestamp,
            exit_time: None,
            cluster_id: None,
            decision_reasoning: None,
            confidence: 0.0,
            outcome: None,
            market_conditions: None,
            created_at: trade.timestamp,
            updated_at: trade.timestamp,
        }
    }
}

/// Convert database models to domain types
impl TryFrom<TradeModel> for TradeResult {
    type Error = anyhow::Error;

    fn try_from(model: TradeModel) -> Result<Self, Self::Error> {
        Ok(Self {
            trade_id: model.trade_id,
            token_address: model.token_mint,
            trade_type: match model.direction.as_str() {
                "buy" => TradeDirection::Buy,
                "sell" => TradeDirection::Sell,
                _ => TradeDirection::Buy,
            },
            amount: model.amount_tokens as u64,
            amount_sol: model.amount_sol,
            signature: model.signature,
            status: match model.status.as_str() {
                "pending" => TradeStatus::Pending,
                "submitted" => TradeStatus::Submitted,
                "confirmed" => TradeStatus::Confirmed,
                "failed" => TradeStatus::Failed,
                "cancelled" => TradeStatus::Cancelled,
                _ => TradeStatus::Pending,
            },
            timestamp: model.created_at,
            quantity: model.amount_tokens as u64,
            value: model.amount_sol,
            note: model.decision_reasoning,
            error: model.error,
        })
    }
}