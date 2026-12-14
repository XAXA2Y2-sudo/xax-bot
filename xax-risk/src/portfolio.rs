//! Portfolio management and optimization

use anyhow::Result;
use ndarray::{Array1, Array2};
use std::collections::HashMap;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use xax_core::types::*;

/// Portfolio manager for position tracking and optimization
pub struct PortfolioManager {
    positions: HashMap<TokenId, Position>,
    balance: f64,
    initial_balance: f64,
    equity_curve: Vec<f64>,
    trades: Vec<TradeRecord>,
    config: PortfolioConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioConfig {
    pub initial_balance: f64,
    pub target_volatility: f64,
    pub max_leverage: f64,
    pub rebalance_threshold: f64,
    pub min_position_size: f64,
    pub max_positions: usize,
    pub risk_free_rate: f64,
}

impl Default for PortfolioConfig {
    fn default() -> Self {
        Self {
            initial_balance: 10.0,
            target_volatility: 0.15,
            max_leverage: 1.0,
            rebalance_threshold: 0.05,
            min_position_size: 0.01,
            max_positions: 10,
            risk_free_rate: 0.02,
        }
    }
}

/// Trade record for portfolio tracking
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeRecord {
    pub trade_id: Uuid,
    pub token_id: TokenId,
    pub direction: TradeDirection,
    pub entry_price: f64,
    pub exit_price: Option<f64>,
    pub quantity: u64,
    pub entry_time: DateTime<Utc>,
    pub exit_time: Option<DateTime<Utc>>,
    pub pnl: f64,
    pub fees: f64,
    pub status: TradeStatus,
}

/// Portfolio metrics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioMetrics {
    pub total_value: f64,
    pub cash: f64,
    pub invested: f64,
    pub unrealized_pnl: f64,
    pub realized_pnl: f64,
    pub total_pnl: f64,
    pub total_return_pct: f64,
    pub max_drawdown: f64,
    pub max_drawdown_pct: f64,
    pub sharpe_ratio: f64,
    pub sortino_ratio: f64,
    pub win_rate: f64,
    pub profit_factor: f64,
    pub avg_win: f64,
    pub avg_loss: f64,
    pub total_trades: u64,
    pub winning_trades: u64,
    pub losing_trades: u64,
    pub avg_hold_time_secs: u64,
    pub sharpe_ratio_annualized: f64,
    pub max_consecutive_wins: u32,
    pub max_consecutive_losses: u32,
}

impl PortfolioManager {
    pub fn new(config: PortfolioConfig) -> Self {
        Self {
            positions: HashMap::new(),
            balance: config.initial_balance,
            initial_balance: config.initial_balance,
            equity_curve: vec![config.initial_balance],
            trades: Vec::new(),
            config,
        }
    }

    /// Add a position
    pub fn add_position(&mut self, position: Position) -> Result<()> {
        if self.positions.len() >= self.config.max_positions {
            return Err(anyhow::anyhow!("Max positions reached"));
        }

        let value = position.quantity as f64 * position.current_price;
        if value > self.balance {
            return Err(anyhow::anyhow!("Insufficient balance"));
        }

        self.balance -= value;
        self.positions.insert(position.token_id.clone(), position);
        Ok(())
    }

    /// Remove a position
    pub fn remove_position(&mut self, token: &TokenId) -> Option<Position> {
        let position = self.positions.remove(token)?;
        let value = position.quantity as f64 * position.current_price;
        self.balance += value;
        Some(position)
    }

    /// Update position price
    pub fn update_price(&mut self, token: &TokenId, price: f64) {
        if let Some(pos) = self.positions.get_mut(token) {
            pos.current_price = price;
        }
    }

    /// Record a trade
    pub fn record_trade(&mut self, trade: TradeRecord) {
        if trade.status == TradeStatus::Confirmed {
            if trade.direction == TradeDirection::Buy {
                let value = trade.quantity as f64 * trade.entry_price;
                self.balance -= value;
            } else {
                let value = trade.quantity as f64 * trade.exit_price.unwrap_or(0.0);
                self.balance += value;
            }
        }

        self.trades.push(trade);
        self.update_equity_curve();
    }

    /// Update equity curve
    fn update_equity_curve(&mut self) {
        let total_value = self.total_value();
        self.equity_curve.push(total_value);
    }

    /// Get total portfolio value
    pub fn total_value(&self) -> f64 {
        let positions_value: f64 = self.positions.values()
            .map(|p| p.quantity as f64 * p.current_price)
            .sum();
        self.balance + positions_value
    }

    /// Get unrealized P&L
    pub fn unrealized_pnl(&self) -> f64 {
        self.positions.values()
            .map(|p| (p.current_price - p.entry_price) * p.quantity as f64)
            .sum()
    }

    /// Get realized P&L
    pub fn realized_pnl(&self) -> f64 {
        self.trades.iter()
            .filter(|t| t.status == TradeStatus::Confirmed)
            .map(|t| t.pnl)
            .sum()
    }

    /// Get total P&L
    pub fn total_pnl(&self) -> f64 {
        self.realized_pnl() + self.unrealized_pnl()
    }

    /// Get portfolio metrics
    pub fn get_metrics(&self) -> PortfolioMetrics {
        let total_trades = self.trades.len() as u64;
        let winning_trades = self.trades.iter().filter(|t| t.pnl > 0.0).count() as u64;
        let losing_trades = self.trades.iter().filter(|t| t.pnl < 0.0).count() as u64;

        let wins: Vec<f64> = self.trades.iter().filter(|t| t.pnl > 0.0).map(|t| t.pnl).collect();
        let losses: Vec<f64> = self.trades.iter().filter(|t| t.pnl < 0.0).map(|t| t.pnl).collect();

        let avg_win = if !wins.is_empty() { wins.iter().sum::<f64>() / wins.len() as f64 } else { 0.0 };
        let avg_loss = if !losses.is_empty() { losses.iter().sum::<f64>() / losses.len() as f64 } else { 0.0 };
        let profit_factor = if !losses.is_empty() { wins.iter().sum::<f64>() / losses.iter().sum::<f64>().abs() } else { f64::INFINITY };

        let returns: Vec<f64> = self.equity_curve.windows(2)
            .map(|w| (w[1] - w[0]) / w[0])
            .collect();

        let sharpe = if returns.len() > 1 {
            let mean = returns.iter().sum::<f64>() / returns.len() as f64;
            let std = (returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (returns.len() - 1) as f64).sqrt();
            if std > 0.0 { mean / std * (252.0_f64).sqrt() } else { 0.0 }
        } else { 0.0 };

        let max_dd = self.max_drawdown();
        let max_dd_pct = self.max_drawdown_pct();

        PortfolioMetrics {
            total_value: self.total_value(),
            cash: self.balance,
            invested: self.total_value() - self.balance,
            unrealized_pnl: self.unrealized_pnl(),
            realized_pnl: self.realized_pnl(),
            total_pnl: self.total_pnl(),
            total_return_pct: (self.total_value() - self.initial_balance) / self.initial_balance * 100.0,
            max_drawdown: self.max_drawdown(),
            max_drawdown_pct: self.max_drawdown_pct(),
            sharpe_ratio: self.sharpe_ratio(),
            sortino_ratio: self.sortino_ratio(),
            win_rate: if total_trades > 0 { winning_trades as f64 / total_trades as f64 } else { 0.0 },
            profit_factor,
            avg_win,
            avg_loss,
            total_trades: self.trades.len() as u64,
            winning_trades: winning_trades as u64,
            losing_trades: losing_trades as u64,
            avg_hold_time_secs: 0, // Would calculate from trades
            sharpe_ratio_annualized: 0.0,
            max_consecutive_wins: 0,
            max_consecutive_losses: 0,
        }
    }

    fn max_drawdown(&self) -> f64 {
        let mut peak = self.equity_curve[0];
        let mut max_dd = 0.0;

        for &value in &self.equity_curve {
            if value > peak {
                peak = value;
            }
            let drawdown = peak - value;
            if drawdown > max_dd {
                max_dd = drawdown;
            }
        }
        max_dd
    }

    fn max_drawdown_pct(&self) -> f64 {
        let mut peak = self.equity_curve[0];
        let mut max_dd_pct = 0.0;

        for &value in &self.equity_curve {
            if value > peak {
                peak = value;
            }
            let drawdown_pct = (peak - value) / peak * 100.0;
            if drawdown_pct > max_dd_pct {
                max_dd_pct = drawdown_pct;
            }
        }
        max_dd_pct
    }

    fn sharpe_ratio(&self) -> f64 {
        let returns: Vec<f64> = self.equity_curve.windows(2)
            .map(|w| (w[1] - w[0]) / w[0])
            .collect();

        if returns.len() < 2 {
            return 0.0;
        }

        let mean = returns.iter().sum::<f64>() / returns.len() as f64;
        let variance = returns.iter()
            .map(|r| (r - returns.iter().sum::<f64>() / returns.len() as f64).powi(2))
            .sum::<f64>() / (returns.len() - 1) as f64;
        let std_dev = variance.sqrt();

        if std_dev == 0.0 {
            return 0.0;
        }

        let risk_free = 0.02 / 252.0;
        (returns.iter().sum::<f64>() / returns.len() as f64 - risk_free) / returns.iter().map(|r| (r - returns.iter().sum::<f64>() / returns.len() as f64).powi(2)).sum::<f64>().sqrt() * (252.0_f64).sqrt()
    }

    fn sortino_ratio(&self) -> f64 {
        let returns: Vec<f64> = self.equity_curve.windows(2)
            .map(|w| (w[1] - w[0]) / w[0])
            .collect();

        if returns.len() < 2 {
            return 0.0;
        }

        let mean = returns.iter().sum::<f64>() / returns.len() as f64;
        let downside: Vec<f64> = returns.iter().filter(|&&r| r < 0.0).copied().collect();

        if downside.is_empty() {
            return f64::INFINITY;
        }

        let downside_mean = downside.iter().sum::<f64>() / downside.len() as f64;
        let downside_var = downside.iter().map(|r| (r - downside.iter().sum::<f64>() / downside.len() as f64).powi(2)).sum::<f64>() / downside.len() as f64;
        let downside_std = downside_var.sqrt();

        if downside_std == 0.0 {
            return f64::INFINITY;
        }

        (mean - 0.02 / 252.0) / downside_std * (252.0_f64).sqrt()
    }
}

/// Portfolio optimizer
pub struct PortfolioOptimizer {
    config: OptimizationConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizationConfig {
    pub method: OptimizationMethod,
    pub risk_aversion: f64,
    pub max_weight: f64,
    pub min_weight: f64,
    pub target_return: Option<f64>,
    pub target_risk: Option<f64>,
    pub transaction_cost: f64,
}

impl Default for OptimizationConfig {
    fn default() -> Self {
        Self {
            method: OptimizationMethod::MeanVariance,
            risk_aversion: 1.0,
            max_weight: 0.3,
            min_weight: 0.0,
            target_return: None,
            target_risk: Some(0.15),
            transaction_cost: 0.001,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OptimizationMethod {
    MeanVariance,
    RiskParity,
    MaximumDiversification,
    MinimumVariance,
    MaximumSharpe,
    BlackLitterman,
    HierarchicalRiskParity,
}

impl PortfolioOptimizer {
    pub fn new(config: OptimizationConfig) -> Self {
        Self { config }
    }

    /// Optimize portfolio weights
    pub fn optimize(
        &self,
        expected_returns: &[f64],
        cov_matrix: &[Vec<f64>],
    ) -> Result<Vec<f64>, anyhow::Error> {
        match self.config.method {
            OptimizationMethod::MeanVariance => self.mean_variance(expected_returns, cov_matrix),
            OptimizationMethod::RiskParity => self.risk_parity(cov_matrix),
            OptimizationMethod::MinimumVariance => self.minimum_variance(cov_matrix),
            OptimizationMethod::MaximumSharpe => self.maximum_sharpe(cov_matrix),
            OptimizationMethod::RiskParity => self.risk_parity(cov_matrix),
            OptimizationMethod::MaximumDiversification => self.maximum_diversification(cov_matrix),
            OptimizationMethod::MinimumVariance => self.minimum_variance(cov_matrix),
            OptimizationMethod::BlackLitterman => self.black_litterman(cov_matrix),
            OptimizationMethod::HierarchicalRiskParity => self.hrp(cov_matrix),
        }
    }

    fn mean_variance(&self, returns: &[f64], cov: &[Vec<f64>]) -> Result<Vec<f64>, anyhow::Error> {
        // Simplified mean-variance optimization
        let n = returns.len();
        let mut weights = vec![1.0 / n as f64; n];
        Ok(weights)
    }

    fn risk_parity(&self, cov: &[Vec<f64>]) -> Result<Vec<f64>, anyhow::Error> {
        let n = cov.len();
        let mut weights = vec![1.0 / n as f64; n];

        // Iterative risk parity
        for _ in 0..100 {
            let mut risk_contrib = vec![0.0; n];
            for i in 0..n {
                let mut rc = 0.0;
                for j in 0..n {
                    rc += weights[j] * cov[i][j];
                }
                risk_contrib[i] = weights[i] * rc;
            }

            let target_rc = risk_contrib.iter().sum::<f64>() / n as f64;
            for i in 0..n {
                if risk_contrib[i] > 0.0 {
                    weights[i] *= (target_rc / risk_contrib[i]).sqrt();
                }
            }

            // Normalize
            let sum: f64 = weights.iter().sum();
            for w in &mut weights {
                *w /= sum;
            }
        }

        Ok(weights)
    }

    fn minimum_variance(&self, cov: &[Vec<f64>]) -> Result<Vec<f64>, anyhow::Error> {
        let n = cov.len();
        let mut weights = vec![1.0 / n as f64; n];
        Ok(weights)
    }

    fn maximum_sharpe(&self, returns: &[f64], cov: &[Vec<f64>]) -> Result<Vec<f64>, anyhow::Error> {
        let n = returns.len();
        let mut weights = vec![1.0 / n as f64; n];
        Ok(weights)
    }

    fn maximum_diversification(&self, cov: &[Vec<f64>]) -> Result<Vec<f64>, anyhow::Error> {
        let n = cov.len();
        let mut weights = vec![1.0 / n as f64; n];
        Ok(weights)
    }

    fn black_litterman(&self, cov: &[Vec<f64>]) -> Result<Vec<f64>, anyhow::Error> {
        let n = cov.len();
        let mut weights = vec![1.0 / n as f64; n];
        Ok(weights)
    }

    fn hrp(&self, cov: &[Vec<f64>]) -> Result<Vec<f64>, anyhow::Error> {
        let n = cov.len();
        let mut weights = vec![1.0 / n as f64; n];
        Ok(weights)
    }
}