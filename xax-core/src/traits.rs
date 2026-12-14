//! Core traits for the X2Y2 trading system

use async_trait::async_trait;
use crate::types::*;
use crate::error::XaxError;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Trait for market data providers
#[async_trait]
pub trait MarketDataProvider: Send + Sync {
    /// Get current market snapshot for a token
    async fn get_snapshot(&self, token: &TokenId) -> Result<MarketSnapshot, XaxError>;

    /// Get multiple snapshots
    async fn get_snapshots(&self, tokens: &[TokenId]) -> Result<Vec<MarketSnapshot>, XaxError>;

    /// Subscribe to real-time updates
    async fn subscribe(&self, tokens: &[TokenId]) -> Result<(), XaxError>;

    /// Unsubscribe from updates
    async fn unsubscribe(&self, tokens: &[TokenId]) -> Result<(), XaxError>;

    /// Get provider name
    fn name(&self) -> &str;

    /// Check if provider is healthy
    async fn health_check(&self) -> bool;
}

/// Trait for trade execution
#[async_trait]
pub trait ExecutionEngine: Send + Sync {
    /// Execute a buy order
    async fn execute_buy(&self, token: &TokenId, amount_sol: f64, slippage_bps: u16) -> Result<TradeResult, XaxError>;

    /// Execute a sell order
    async fn execute_sell(&self, token: &TokenId, amount_tokens: u64, slippage_bps: u16) -> Result<TradeResult, XaxError>;

    /// Execute a bundle of transactions
    async fn execute_bundle(&self, transactions: Vec<Transaction>) -> Result<BundleResult, XaxError>;

    /// Get transaction status
    async fn get_status(&self, signature: &str) -> Result<TradeStatus, XaxError>;

    /// Cancel pending transaction
    async fn cancel(&self, signature: &str) -> Result<bool, XaxError>;

    /// Estimate fees for a transaction
    async fn estimate_fees(&self, token: &TokenId, amount_sol: f64) -> Result<u64, XaxError>;
}

/// Trait for bundle submission (Jito, BloXroute)
#[async_trait]
pub trait BundleSubmitter: Send + Sync {
    /// Submit a bundle
    async fn submit_bundle(&self, transactions: Vec<Transaction>, tip_lamports: u64) -> Result<BundleResult, XaxError>;

    /// Get bundle status
    async fn get_bundle_status(&self, bundle_id: &str) -> Result<BundleStatus, XaxError>;

    /// Cancel bundle
    async fn cancel_bundle(&self, bundle_id: &str) -> Result<bool, XaxError>;

    /// Get submitter name
    fn name(&self) -> &str;
}

/// Trait for Pump.fun bonding curve interaction
#[async_trait]
pub trait PumpFunClient: Send + Sync {
    /// Get bonding curve state
    async fn get_bonding_curve(&self, token: &TokenId) -> Result<BondingCurveState, XaxError>;

    /// Get token metadata
    async fn get_token_metadata(&self, token: &TokenId) -> Result<TokenMetadata, XaxError>;

    /// Buy tokens on bonding curve
    async fn buy(&self, token: &TokenId, sol_amount: f64, slippage_bps: u16) -> Result<TradeResult, XaxError>;

    /// Sell tokens on bonding curve
    async fn sell(&self, token: &TokenId, token_amount: u64, slippage_bps: u16) -> Result<TradeResult, XaxError>;

    /// Get new token listings
    async fn get_new_listings(&self, limit: usize) -> Result<Vec<TokenId>, XaxError>;

    /// Get token price
    async fn get_price(&self, token: &TokenId) -> Result<f64, XaxError>;

    /// Check if token is graduated
    async fn is_graduated(&self, token: &TokenId) -> Result<bool, XaxError>;
}

/// Trait for cluster/narrative detection
#[async_trait]
pub trait ClusterDetector: Send + Sync {
    /// Detect clusters from recent tokens
    async fn detect_clusters(&self, tokens: &[TokenId]) -> Result<Vec<Cluster>, XaxError>;

    /// Get cluster by ID
    async fn get_cluster(&self, cluster_id: &Uuid) -> Result<Option<Cluster>, XaxError>;

    /// Get clusters for a token
    async fn get_clusters_for_token(&self, token: &TokenId) -> Result<Vec<Cluster>, XaxError>;

    /// Update cluster strength
    async fn update_cluster_strength(&self, cluster_id: &Uuid, strength: f64) -> Result<(), XaxError>;

    /// Get active clusters
    async fn get_active_clusters(&self, min_strength: f64) -> Result<Vec<Cluster>, XaxError>;
}

/// Trait for risk management
#[async_trait]
pub trait RiskManager: Send + Sync {
    /// Check if a trade is allowed
    async fn check_trade(&self, trade: &TradeRequest) -> Result<RiskCheckResult, XaxError>;

    /// Check position limits
    async fn check_position_limits(&self, position: &Position) -> Result<bool, XaxError>;

    /// Calculate position size
    async fn calculate_position_size(&self, token: &TokenId, balance: f64) -> Result<f64, XaxError>;

    /// Update risk metrics
    async fn update_metrics(&self, trade: &TradeResult) -> Result<(), XaxError>;

    /// Get current risk metrics
    async fn get_metrics(&self) -> RiskMetrics;

    /// Emergency exit check
    async fn should_emergency_exit(&self) -> bool;
}

/// Trait for position management
#[async_trait]
pub trait PositionManager: Send + Sync {
    /// Open a new position
    async fn open_position(&self, trade: &TradeResult) -> Result<Position, XaxError>;

    /// Close a position
    async fn close_position(&self, position_id: &Uuid, reason: CloseReason) -> Result<Position, XaxError>;

    /// Update position price
    async fn update_price(&self, position_id: &Uuid, price: f64) -> Result<(), XaxError>;

    /// Get position
    async fn get_position(&self, position_id: &Uuid) -> Result<Option<Position>, XaxError>;

    /// Get all open positions
    async fn get_open_positions(&self) -> Result<Vec<Position>, XaxError>;

    /// Get positions by token
    async fn get_positions_by_token(&self, token: &TokenId) -> Result<Vec<Position>, XaxError>;

    /// Check stop loss / take profit
    async fn check_exits(&self) -> Result<Vec<ExitSignal>, XaxError>;
}

/// Trait for agents
#[async_trait]
pub trait Agent: Send + Sync {
    /// Agent ID
    fn id(&self) -> AgentId;

    /// Agent name
    fn name(&self) -> &str;

    /// Agent type
    fn agent_type(&self) -> AgentType;

    /// Initialize agent
    async fn initialize(&mut self, context: &AgentContext) -> Result<(), XaxError>;

    /// Run agent loop
    async fn run(&mut self) -> Result<(), XaxError>;

    /// Make a decision
    async fn decide(&self, context: &DecisionContext) -> Result<AgentDecision, XaxError>;

    /// Learn from outcome
    async fn learn(&mut self, outcome: &LearningOutcome) -> Result<(), XaxError>;

    /// Get agent state
    fn state(&self) -> AgentState;

    /// Shutdown agent
    async fn shutdown(&mut self) -> Result<(), XaxError>;
}

/// Agent types
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum AgentType {
    Sniper,
    SniperAuto,
    ClusterTrader,
    Arbitrageur,
    MarketMaker,
    RiskManager,
    Learner,
    Supervisor,
}

/// Agent context
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentContext {
    pub config: serde_json::Value,
    pub state: serde_json::Value,
    pub market_data: HashMap<String, serde_json::Value>,
    pub positions: Vec<Position>,
    pub balance: f64,
}

/// Decision context
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionContext {
    pub market_snapshot: MarketSnapshot,
    pub current_positions: Vec<Position>,
    pub balance: f64,
    pub risk_metrics: RiskMetrics,
    pub cluster_info: Option<Cluster>,
    pub recent_trades: Vec<TradeResult>,
}

/// Learning outcome
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LearningOutcome {
    pub trade_id: TradeId,
    pub decision: AgentDecision,
    pub result: TradeResult,
    pub market_conditions: MarketSnapshot,
    pub pnl: f64,
    pub duration_secs: u64,
}

/// Agent state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentState {
    pub agent_id: AgentId,
    pub status: AgentStatus,
    pub last_decision: Option<DateTime<Utc>>,
    pub total_decisions: u64,
    pub successful_decisions: u64,
    pub total_pnl: f64,
    pub last_error: Option<String>,
    pub metadata: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    Starting,
    Running,
    Paused,
    Stopping,
    Stopped,
    Error,
}

/// Risk check result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskCheckResult {
    pub allowed: bool,
    pub reason: Option<String>,
    pub adjusted_amount: Option<f64>,
    pub warnings: Vec<String>,
}

/// Risk metrics
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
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
}

/// Risk metrics
#[derive(Debug, Clone, Serialize, Deserialize)]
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
}

/// Close reason
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CloseReason {
    TakeProfit,
    StopLoss,
    TrailingStop,
    TimeLimit,
    EmergencyExit,
    ManualClose,
    StrategyExit,
}

/// Exit signal
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExitSignal {
    pub position_id: Uuid,
    pub reason: CloseReason,
    pub current_price: f64,
    pub target_price: f64,
    pub urgency: Urgency,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Urgency {
    Low,
    Medium,
    High,
    Critical,
}

/// Bundle status
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BundleStatus {
    Pending,
    Submitted,
    Confirmed,
    Failed,
    Cancelled,
}

/// Bundle result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleResult {
    pub bundle_id: String,
    pub transaction_signatures: Vec<String>,
    pub status: BundleStatus,
    pub tip_paid: u64,
    timestamp: DateTime<Utc>,
    error: Option<String>,
}

/// Transaction
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub instructions: Vec<Instruction>,
    pub signers: Vec<Pubkey>,
    pub recent_blockhash: String,
}

/// Instruction
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Instruction {
    pub program_id: Pubkey,
    accounts: Vec<AccountMeta>,
    data: Vec<u8>,
}

/// Account meta
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountMeta {
    pub pubkey: Pubkey,
    is_signer: bool,
    is_writable: bool,
}

/// Token metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenMetadata {
    pub mint: Pubkey,
    name: String,
    symbol: String,
    uri: String,
    decimals: u8,
    supply: u64,
    creator: Pubkey,
    created_at: DateTime<Utc>,
    is_mutable: bool,
}

/// Trade request
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeRequest {
    pub token: TokenId,
    direction: TradeDirection,
    amount_sol: f64,
    slippage_bps: u16,
    priority_fee: u64,
}