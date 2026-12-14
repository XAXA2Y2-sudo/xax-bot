//! Trading strategy engine for memecoin on pump.fun
//!
//! Contains multiple trading strategies:
//! - Auto Launch: Buy on token launch discovery
//! - Cluster Detection: Find tokens based on narrative
//! - Take Profit: Different exit strategies
//! - Risk Management: Position sizing, stop-loss, etc.

use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use xax_bot_core::{Trade, TradeType, TradeStatus, BotConfig};

/// Strategy type enumeration
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrategyType {
    /// Automatic on launch
    AutoLaunch,
    /// Manual trading
    Manual,
    /// Copy trading
    CopyTrading,
    /// Arbitrage
    Arbitrage,
}

impl Default for StrategyType {
    fn default() -> Self {
        Self::AutoLaunch
    }
}

/// Trading strategy configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategyConfig {
    /// Strategy type to use
    #[serde(default)]
    pub strategy_type: StrategyType,

    /// Buy threshold (10^d format)
    #[serde(default = "default_buy_threshold")]
    pub buy_threshold: u64,

    /// Sell threshold (10^d format)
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

    /// Enable scan
    #[serde(default)]
    pub scan_enabled: bool,
}

impl Default for StrategyConfig {
    fn default() -> Self {
        Self {
            strategy_type: StrategyType::default(),
            buy_threshold: default_buy_threshold(),
            sell_threshold: default_sell_threshold(),
            position_size_percent: default_position_size(),
            max_concurrent: default_max_concurrent(),
            enable_stop_loss: true,
            stop_loss_percent: default_stop_loss(),
            scan_enabled: true,
        }
    }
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

impl StrategyConfig {
    /// Create a new strategy configuration
    pub fn new(
        strategy_type: StrategyType,
        buy_threshold: u64,
        sell_threshold: u64,
        position_size_percent: f64,
        max_concurrent: usize,
    ) -> Self {
        Self {
            strategy_type,
            buy_threshold,
            sell_threshold,
            position_size_percent,
            max_concurrent,
            ..Default::default()
        }
    }
}

/// Fee calculator for pump.fun trading
#[derive(Debug, Clone)]
pub struct FeeCalculator {
    token_fee: f64,
    bonding_curve_fee: f64,
}

impl Default for FeeCalculator {
    fn default() -> Self {
        Self::new()
    }
}

impl FeeCalculator {
    pub fn new() -> Self {
        Self {
            token_fee: 0.03,
            bonding_curve_fee: 0.005,
        }
    }

    pub fn total_fee(&self) -> f64 {
        self.token_fee + self.bonding_curve_fee
    }

    pub fn calculate_received(&self, amount_sol: f64, price: f64) -> u64 {
        let effective_price = price * (1.0 + self.total_fee());
        if effective_price > 0.0 {
            (amount_sol / effective_price) as u64
        } else {
            0
        }
    }

    pub fn calculate_received_sol(&self, amount_tokens: u64, price: f64) -> u64 {
        (amount_tokens as f64 * price * (1.0 - self.bonding_curve_fee)) as u64
    }
}

/// Exit strategy types
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExitStrategy {
    TakeProfit,
    StopLoss,
    TimeLimit,
    Manual,
}

/// Position tracking
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    pub trade_id: String,
    pub token_address: String,
    pub entry_price: u64,
    pub entry_timestamp: DateTime<Utc>,
    pub current_price: u64,
    pub tokens: u64,
    pub pnl: f64,
    pub status: PositionStatus,
    pub exit_strategy: Option<ExitStrategy>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PositionStatus {
    Open,
    PendingExit,
    Closed,
}

impl Position {
    pub fn calculate_pnl(&self, price: u64) -> f64 {
        if self.tokens == 0 {
            return 0.0;
        }
        let price_diff = price as i64 - self.entry_price as i64;
        (price_diff as f64 * self.tokens as f64) / 1_000_000_000.0
    }
}

/// Token cluster detection
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenCluster {
    pub addresses: Vec<String>,
    pub description: String,
    pub keywords: Vec<String>,
    pub formed_time: DateTime<Utc>,
    pub confidence: f64,
}

impl TokenCluster {
    pub fn new(description: String, keywords: Vec<String>) -> Self {
        Self {
            addresses: Vec::new(),
            description,
            keywords,
            formed_time: Utc::now(),
            confidence: 0.0,
        }
    }

    pub fn add_token(&mut self, address: String) {
        if !self.addresses.contains(&address) {
            self.addresses.push(address);
            self.confidence = (self.addresses.len() as f64 * 0.1).min(1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strategy_config_defaults() {
        let config = StrategyConfig::default();
        assert_eq!(config.buy_threshold, 10);
        assert_eq!(config.sell_threshold, 1000);
        assert!((config.position_size_percent - 10.0).abs() < 0.01);
    }

    #[test]
    fn test_fee_calculator() {
        let calc = FeeCalculator::new();
        let received = calc.calculate_received(10.0, 1_000_000.0);
        assert!(received > 0);
    }

    #[test]
    fn test_position_pnl() {
        let mut position = Position {
            trade_id: "test".to_string(),
            token_address: "token123".to_string(),
            entry_price: 1_000_000,
            entry_timestamp: Utc::now(),
            current_price: 1_050_000,
            tokens: 1000,
            pnl: 0.0,
            status: PositionStatus::Open,
            exit_strategy: None,
            note: None,
        };

        position.pnl = position.calculate_pnl(1_050_000);
        assert!(position.pnl > 0.0);
    }
}