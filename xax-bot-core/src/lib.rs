//! Core shared types and utilities for x2y2 bot
//!
//! This crate contains shared types, configuration, and utilities
//! used across all components of the trading bot.

use std::collections::HashMap;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Bot configuration
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BotConfig {
    /// RPC endpoint(s)
    #[serde(default)]
    pub rpc_endpoints: Vec<String>,

    /// Optional default endpoint name
    #[serde(default)]
    pub default_endpoint: String,

    /// Solana wallet private key (in base64 encoded seed)
    pub private_key: Option<String>,

    /// Bundle settings
    #[serde(default)]
    pub bundle: BundleConfig,

    /// Pump.fun settings
    #[serde(default)]
    pub pumpfun: PumpFunConfig,

    /// Strategy settings
    #[serde(default)]
    pub strategy: StrategyConfig,

    /// Risk limits
    #[serde(default)]
    pub risk: RiskManagerConfig,

    /// Logging settings
    #[serde(default)]
    pub logging: LoggingConfig,
}

/// Bundle (Jito/BloXroute) configuration
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BundleConfig {
    /// Enable Jito bundles
    #[serde(default)]
    pub enable_jito: bool,

    /// Jito relay endpoint
    pub jito_relay: Option<String>,

    /// Enable BloXroute bundles
    #[serde(default)]
    pub enable_bloxroute: bool,

    /// BloXroute endpoint
    pub bloxroute_endpoint: Option<String>,
}

/// Pump.fun specific settings
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PumpFunConfig {
    /// Pump.fun program id
    #[serde(default = "default_pumpfun_program")]
    pub program_id: String,

    /// Bonding curve minimum win time (seconds)
    #[serde(default)]
    pub min_win_time: u64,

    /// Max trade size SOL per transaction
    #[serde(default = "default_max_solo_fee")]
    pub max_trade_size: u64,
}

fn default_pumpfun_program() -> String {
    "pump2dSPEXZEp7bsb5Jr1yNqSp1Ma245kFZVPEbcczk".to_string()
}

fn default_max_solo_fee() -> u64 {
    5
}

/// Trading strategy configuration
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StrategyConfig {
    /// Strategy type to use
    #[serde(default)]
    pub strategy_type: StrategyType,

    /// Buy threshold (10^d) for launch detection
    #[serde(default = "default_buy_threshold")]
    pub buy_threshold: u64,

    /// Sell threshold (10^d)
    #[serde(default = "default_sell_threshold")]
    pub sell_threshold: u64,

    /// Position size (in % of wallet SOL)
    #[serde(default = "default_position_size")]
    pub position_size_percent: f64,

    /// Maximum concurrent positions
    #[serde(default = "default_max_concurrent")]
    pub max_concurrent: usize,

    /// Enable stop-loss
    #[serde(default)]
    pub enable_stop_loss: bool,

    /// Stop-loss percentage
    #[serde(default = "default_stop_loss")]
    pub stop_loss_percent: f64,

    /// Enable scanning
    #[serde(default)]
    pub scan_enabled: bool,
}

fn default_buy_threshold() -> u64 {
    10
}

fn default_sell_threshold() -> u64 {
    1000
}

fn default_position_size() -> f64 {
    10.0
}

fn default_max_concurrent() -> usize {
    5
}

fn default_stop_loss() -> f64 {
    10.0
}

/// Strategy type enumeration
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StrategyType {
    /// Automatic on launch
    #[default]
    AutoLaunch,
    /// Manual trading
    Manual,
    /// Copy trading
    CopyTrading,
    /// Arbitrage
    Arbitrage,
}

/// Risk manager configuration
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RiskManagerConfig {
    /// Maximum total position value in SOL
    #[serde(default)]
    pub max_total_position: f64,

    /// Maximum per-token position
    #[serde(default)]
    pub max_per_token: f64,

    /// Daily loss limit
    #[serde(default)]
    pub daily_loss_limit: f64,

    /// Enable position size checks
    #[serde(default)]
    pub enable_checks: bool,
}

/// Logging configuration
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LoggingConfig {
    /// Log level
    #[serde(default = "default_log_level")]
    pub level: String,

    /// Log to file
    #[serde(default)]
    pub log_to_file: bool,

    /// Log file path
    #[serde(default)]
    pub log_file: Option<String>,
}

fn default_log_level() -> String {
    "info".to_string()
}

/// Token metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenMetadata {
    /// Token address
    pub address: String,
    /// Token name
    pub name: String,
    /// Token symbol
    pub symbol: String,
    /// Current price in lamports/token
    pub price: u64,
    /// 10^d format (for threshold comparisons)
    pub p10d: u64,
    /// Bonding curve params
    pub bonding_curve: BondingCurve,
    /// Creator address
    pub creator: Option<String>,
    /// Number of holders
    pub holders: u32,
    /// When the token was created
    pub created_at: DateTime<Utc>,
    /// Whether AMM is open
    pub amm_opened: bool,
    /// Non-transferable flag
    pub is_non_transferable: bool,
    /// Party AMM address
    pub party_amm_address: Option<String>,
}

/// Default for TokenMetadata
impl Default for TokenMetadata {
    fn default() -> Self {
        Self {
            address: String::new(),
            name: String::new(),
            symbol: String::new(),
            price: 0,
            p10d: 0,
            bonding_curve: BondingCurve::default(),
            creator: None,
            holders: 0,
            created_at: DateTime::default(),
            amm_opened: false,
            is_non_transferable: false,
            party_amm_address: None,
        }
    }
}

/// Bonding curve parameters
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
pub struct BondingCurve {
    pub a_tick: u128,
    pub b_tick: u128,
    pub elasticity_factor: f64,
}

/// Trade execution record
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trade {
    /// Unique identifier
    pub id: String,

    /// Token address
    pub token_address: String,

    /// Trade type
    pub trade_type: TradeType,

    /// Quantity in tokens
    pub quantity: u64,

    /// Total SOL value
    pub value: f64,

    /// Status
    pub status: TradeStatus,

    /// Timestamp
    pub timestamp: DateTime<Utc>,

    /// Notes
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,

    /// Error if any
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Trade type
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TradeType {
    Buy,
    Sell,
}

/// Trade status
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TradeStatus {
    /// Trade is being prepared
    Pending,

    /// Transaction signed but not sent
    Signed,

    /// Transaction sent and in flight
    Submitted,

    /// Transaction confirmed
    Confirmed,

    /// Trade completed with token received
    Complete,

    /// Trade failed
    Failed,
}

/// Bundle transaction entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleTransaction {
    /// Transaction instruction
    pub instructions: Vec<solana_sdk::transaction::Instruction>,

    /// Compute budget instructions
    #[serde(default)]
    pub compute_budget: Vec<solana_sdk::transaction::Instruction>,

    /// Priority fee in micro-lamports
    #[serde(default)]
    pub priority_fee: u64,

    /// Skip pre-flight checks
    #[serde(default)]
    pub skip_preflight: bool,
}

/// Bundle result from Jito/BloXroute
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleResult {
    /// Bundle id (from the bundler)
    pub bundle_id: Option<String>,

    /// Transaction signatures
    pub signatures: Vec<String>,

    /// Whether the bundle was submitted
    pub submitted: bool,

    /// Transaction url (block explorer)
    pub explorer_url: Option<String>,

    /// Error message if submission failed
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,

    /// Timestamp
    pub timestamp: DateTime<Utc>,
}

impl Trade {
    pub fn new(
        id: String,
        token_address: String,
        trade_type: TradeType,
        amount: u64,
        amount_sol: f64,
    ) -> Self {
        Self {
            id,
            token_address,
            trade_type,
            quantity: amount,
            value: amount_sol,
            status: TradeStatus::Pending,
            timestamp: Utc::now(),
            note: None,
            error: None,
        }
    }

    pub fn finalize_success(&mut self, note: Option<String>) {
        self.status = TradeStatus::Complete;
        self.note = note;
        self.error = None;
    }

    pub fn finalize_failure(&mut self, error: String) {
        self.status = TradeStatus::Failed;
        self.error = Some(error);
        self.note = None;
    }
}

impl TokenStatus {
    pub fn is_launched(&self) -> bool {
        matches!(self, TokenStatus::Launched)
    }

    pub fn is_closed(&self) -> bool {
        matches!(self, TokenStatus::Sold | TokenStatus::Stopped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let cfg = BotConfig::default();
        assert_eq!(cfg.strategy.strategy_type, StrategyType::AutoLaunch);
        assert_eq!(cfg.strategy.buy_threshold, 10);
    }

    #[test]
    fn test_trade_creation() {
        let trade = Trade::new(
            "test-id".to_string(),
            "token123".to_string(),
            TradeType::Buy,
            1_000_000,
            10.0,
        );
        assert_eq!(trade.status, TradeStatus::Pending);
    }
}