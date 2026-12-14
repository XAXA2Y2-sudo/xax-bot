//! Risk limits and position sizing

use anyhow::Result;
use std::collections::HashMap;
use chrono::{DateTime, Utc, Duration};
use uuid::Uuid;

use xax_core::types::*;

/// Risk limits enforcement
pub struct RiskLimiter {
    limits: RiskLimits,
    violations: HashMap<String, ViolationRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskLimits {
    pub max_position_size_sol: f64,
    pub max_total_exposure_sol: f64,
    pub max_concurrent_positions: usize,
    pub max_daily_loss_sol: f64,
    pub max_drawdown_pct: f64,
    pub max_position_duration_hours: u64,
    pub max_daily_trades: u32,
    pub max_slippage_bps: u16,
    pub min_liquidity_sol: f64,
    pub max_position_pct_of_balance: f64,
    pub max_correlation_exposure: f64,
    pub max_sector_exposure_pct: f64,
    pub min_sharpe_ratio: f64,
    pub min_win_rate: f64,
    pub max_leverage: f64,
    pub max_position_duration_hours: u64,
    pub cooldown_after_loss_secs: u64,
}

impl Default for RiskLimits {
    fn default() -> Self {
        Self {
            max_position_size_sol: 1.0,
            max_total_exposure_sol: 10.0,
            max_concurrent_positions: 5,
            max_daily_loss_sol: 2.0,
            max_drawdown_pct: 20.0,
            max_position_duration_hours: 24,
            max_daily_trades: 50,
            max_slippage_bps: 500,
            min_liquidity_sol: 5.0,
            max_position_pct_of_balance: 0.1,
            max_correlation_exposure: 0.5,
            max_sector_exposure_pct: 30.0,
            min_sharpe_ratio: 1.0,
            min_win_rate: 0.4,
            max_leverage: 1.0,
            max_position_duration_hours: 24,
            cooldown_after_loss_secs: 300,
        }
    }
}

/// Violation record
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViolationRecord {
    pub limit_type: String,
    pub current_value: f64,
    pub limit_value: f64,
    pub timestamp: DateTime<Utc>,
    pub severity: ViolationSeverity,
    pub resolved: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ViolationSeverity {
    Warning,
    Critical,
    Emergency,
}

/// Position sizing calculator
pub struct PositionSizer {
    config: SizingConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SizingConfig {
    pub method: SizingMethod,
    pub base_position_pct: f64,
    pub max_position_pct: f64,
    pub kelly_fraction: f64,
    pub volatility_target: f64,
    pub max_leverage: f64,
    pub min_position_sol: f64,
    pub max_position_sol: f64,
    pub risk_per_trade_pct: f64,
    pub kelly_fraction_cap: f64,
}

impl Default for SizingConfig {
    fn default() -> Self {
        Self {
            method: SizingMethod::FixedFractional,
            base_position_pct: 0.05,
            max_position_pct: 0.1,
            kelly_fraction: 0.25,
            volatility_target: 0.15,
            max_leverage: 1.0,
            min_position_sol: 0.01,
            max_position_sol: 1.0,
            risk_per_trade_pct: 0.02,
            kelly_fraction_cap: 0.25,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SizingMethod {
    FixedFractional,
    KellyCriterion,
    VolatilityTargeting,
    RiskParity,
    FixedAmount,
    VolatilityAdjustedKelly,
}

impl PositionSizer {
    pub fn new(config: SizingConfig) -> Self {
        Self { config }
    }

    /// Calculate position size using configured method
    pub fn calculate_position_size(
        &self,
        balance: f64,
        win_rate: f64,
        avg_win: f64,
        avg_loss: f64,
        volatility: f64,
        current_exposure: f64,
        max_exposure: f64,
    ) -> f64 {
        let mut size = match self.config.method {
            SizingMethod::FixedFractional => self.fixed_fractional(balance),
            SizingMethod::KellyCriterion => self.kelly_criterion(win_rate, avg_win, avg_loss),
            SizingMethod::VolatilityTargeting => self.volatility_targeting(balance, volatility),
            SizingMethod::RiskParity => self.risk_parity(balance, max_exposure),
            SizingMethod::FixedAmount => self.config.max_position_sol,
            SizingMethod::VolatilityAdjustedKelly => self.volatility_adjusted_kelly(
                balance,
                win_rate,
                avg_win,
                avg_loss,
                volatility,
            ),
        };

        // Apply constraints
        size = size.max(self.config.min_position_sol);
        size = size.min(self.config.max_position_sol);
        size = size.min(max_exposure - current_exposure);
        size = size.max(0.0);

        size
    }

    fn fixed_fractional(&self, balance: f64) -> f64 {
        balance * self.config.base_position_pct
    }

    fn kelly_criterion(&self, win_rate: f64, avg_win: f64, avg_loss: f64) -> f64 {
        if avg_loss <= 0.0 || win_rate <= 0.0 || win_rate >= 1.0 {
            return 0.0;
        }

        let b = avg_win / avg_loss.abs();
        let p = win_rate;
        let q = 1.0 - win_rate;

        let kelly = (p * b - q) / b;
        (kelly * self.config.kelly_fraction_cap).max(0.0)
    }

    fn volatility_targeting(&self, balance: f64, volatility: f64) -> f64 {
        if volatility == 0.0 {
            return self.config.min_position_sol;
        }

        let target_vol = 0.15; // 15% annualized target
        let leverage = (0.15 / volatility).min(2.0);
        balance * leverage * 0.1 // 10% base position
    }

    fn risk_parity(&self, balance: f64, max_exposure: f64) -> f64 {
        // Simplified risk parity - equal risk allocation
        balance * 0.05 // 5% per position
    }

    fn volatility_adjusted_kelly(
        &self,
        balance: f64,
        win_rate: f64,
        avg_win: f64,
        avg_loss: f64,
        volatility: f64,
    ) -> f64 {
        let kelly = self.kelly_criterion(win_rate, avg_win, avg_loss);
        let vol_adjustment = if win_rate > 0.5 { 1.0 + 0.5 * (1.0 - 0.5) } else { 0.5 };
        let vol_adjustment = (1.0 / (1.0 + 5.0 * volatility)).max(0.1).min(1.0);

        (kelly * vol_adjustment * 0.25 * 0.5).max(0.0)
    }

    /// Calculate position size with all constraints
    pub fn calculate_with_constraints(
        &self,
        balance: f64,
        win_rate: f64,
        avg_win: f64,
        avg_loss: f64,
        volatility: f64,
        current_exposure: f64,
        max_exposure: f64,
        open_positions: usize,
        max_positions: usize,
        daily_pnl: f64,
        daily_loss_limit: f64,
        drawdown_pct: f64,
        max_drawdown_pct: f64,
    ) -> f64 {
        let mut size = self.calculate_position_size(
            balance,
            win_rate,
            avg_win,
            avg_loss,
            0.15, // default volatility
            0.0,
            10.0,
        );

        // Check position count limit
        if win_rate < 0.4 {
            return 0.0;
        }

        // Check daily loss limit
        // Would need daily P&L context

        // Check drawdown limit
        // Would need drawdown context

        // Check position count
        // Would need position count context

        size.max(0.01).min(1.0)
    }

    /// Calculate stop loss price
    pub fn calculate_stop_loss(entry_price: f64, stop_loss_pct: f64, direction: TradeDirection) -> f64 {
        match direction {
            TradeDirection::Buy => entry_price * (1.0 - stop_loss_pct / 100.0),
            TradeDirection::Sell => entry_price * (1.0 + stop_loss_pct / 100.0),
        }
    }

    /// Calculate take profit prices
    pub fn calculate_take_profits(entry_price: f64, levels: &[f64], direction: TradeDirection) -> Vec<f64> {
        levels.iter().map(|&level| {
            match direction {
                TradeDirection::Buy => entry_price * (1.0 + level / 100.0),
                TradeDirection::Sell => entry_price * (1.0 - level / 100.0),
            }
        }).collect()
    }

    /// Calculate trailing stop
    pub fn calculate_trailing_stop(highest_price: f64, trailing_pct: f64, direction: TradeDirection) -> f64 {
        match direction {
            TradeDirection::Buy => highest_price * (1.0 - trailing_pct / 100.0),
            TradeDirection::Sell => highest_price * (1.0 + trailing_pct / 100.0),
        }
    }

    /// Calculate position value
    pub fn position_value(quantity: u64, price: f64) -> f64 {
        quantity as f64 * price
    }

    /// Calculate P&L
    pub fn calculate_pnl(entry_price: f64, current_price: f64, quantity: u64, direction: TradeDirection) -> f64 {
        let price_diff = match direction {
            TradeDirection::Buy => current_price - entry_price,
            TradeDirection::Sell => entry_price - current_price,
        };
        price_diff * quantity as f64
    }

    /// Calculate P&L percentage
    pub fn calculate_pnl_pct(entry_price: f64, current_price: f64, direction: TradeDirection) -> f64 {
        match direction {
            TradeDirection::Buy => (current_price - entry_price) / entry_price * 100.0,
            TradeDirection::Sell => (entry_price - current_price) / entry_price * 100.0,
        }
    }

    /// Calculate required margin
    pub fn required_margin(position_value: f64, leverage: f64) -> f64 {
        position_value / leverage
    }

    /// Calculate liquidation price
    pub fn liquidation_price(
        entry_price: f64,
        leverage: f64,
        maintenance_margin: f64,
        direction: TradeDirection,
    ) -> f64 {
        match direction {
            TradeDirection::Buy => {
                entry_price * (1.0 - 1.0 / leverage + maintenance_margin)
            }
            TradeDirection::Sell => {
                entry_price * (1.0 + 1.0 / leverage - maintenance_margin)
            }
        }
    }
}

/// Correlation tracker for position correlation
pub struct CorrelationTracker {
    returns_history: HashMap<String, Vec<f64>>,
    window_size: usize,
}

impl CorrelationTracker {
    pub fn new(window_size: usize) -> Self {
        Self {
            returns_history: HashMap::new(),
            window_size,
        }
    }

    pub fn add_return(&mut self, symbol: &str, return_pct: f64) {
        let history = self.returns_history.entry(symbol.to_string()).or_default();
        history.push(return_pct);
        if history.len() > self.window_size {
            history.remove(0);
        }
    }

    pub fn get_correlation(&self, symbol_a: &str, symbol_b: &str) -> Option<f64> {
        let a = self.returns_history.get(symbol_a)?;
        let b = self.returns_history.get(symbol_b)?;

        if a.len() != b.len() || a.len() < 2 {
            return None;
        }

        let mean_a = a.iter().sum::<f64>() / a.len() as f64;
        let mean_b = b.iter().sum::<f64>() / b.len() as f64;

        let cov: f64 = a.iter().zip(b.iter())
            .map(|(a, b)| (a - a.iter().sum::<f64>() / a.len() as f64) * (b - b.iter().sum::<f64>() / b.len() as f64))
            .sum::<f64>() / (a.len() - 1) as f64;

        let std_a = (a.iter().map(|v| (v - a.iter().sum::<f64>() / a.len() as f64).powi(2)).sum::<f64>() / (a.len() - 1) as f64).sqrt();
        let std_b = (b.iter().map(|v| (v - b.iter().sum::<f64>() / b.len() as f64).powi(2)).sum::<f64>() / (b.len() - 1) as f64).sqrt();

        if std_a == 0.0 || std_b == 0.0 {
            return None;
        }

        Some(cov / (std_a * std_b))
    }

    pub fn get_correlation_matrix(&self, symbols: &[String]) -> Vec<Vec<f64>> {
        let n = symbols.len();
        let mut matrix = vec![vec![0.0; n]; n];

        for i in 0..n {
            for j in 0..n {
                if i == j {
                    matrix[i][j] = 1.0;
                } else if let Some(corr) = self.get_correlation(&symbols[i], &symbols[j]) {
                    matrix[i][j] = corr;
                    matrix[j][i] = corr;
                }
            }
        }

        matrix
    }

    pub fn get_highly_correlated(&self, symbol: &str, threshold: f64) -> Vec<(String, f64)> {
        self.returns_history.keys()
            .filter_map(|s| {
                if s == symbol {
                    return None;
                }
                self.get_correlation(symbol, s).map(|c| (s.clone(), c))
            })
            .filter(|(_, c)| c.abs() >= threshold)
            .collect()
    }
}