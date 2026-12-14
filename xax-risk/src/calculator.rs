//! Risk calculation utilities

use anyhow::Result;
use ndarray::{Array1, Array2};
use statrs::statistics::{Statistics, Mean, Variance};
use chrono::{DateTime, Utc, Duration};
use uuid::Uuid;

use xax_core::types::*;

/// Risk calculator for portfolio and position risk analysis
pub struct RiskCalculator {
    confidence_levels: Vec<f64>,
}

impl RiskCalculator {
    pub fn new() -> Self {
        Self {
            confidence_levels: vec![0.95, 0.99],
        }
    }

    /// Calculate Value at Risk (VaR) using historical simulation
    pub fn calculate_var_historical(
        &self,
        returns: &[f64],
        confidence: f64,
    ) -> f64 {
        if returns.is_empty() {
            return 0.0;
        }

        let mut sorted = returns.to_vec();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());

        let index = ((1.0 - confidence) * sorted.len() as f64).floor() as usize;
        sorted[index.min(sorted.len() - 1)].abs()
    }

    /// Calculate parametric VaR
    pub fn calculate_var_parametric(
        &self,
        returns: &[f64],
        confidence: f64,
    ) -> f64 {
        if returns.len() < 2 {
            return 0.0;
        }

        let mean = returns.iter().sum::<f64>() / returns.len() as f64;
        let variance = returns.iter()
            .map(|r| (r - mean).powi(2))
            .sum::<f64>() / (returns.len() - 1) as f64;
        let std_dev = variance.sqrt();

        let z_score = self.z_score(confidence);
        mean - z_score * std_dev
    }

    /// Calculate Conditional Value at Risk (CVaR/Expected Shortfall)
    pub fn calculate_cvar(&self, returns: &[f64], confidence: f64) -> f64 {
        let var = self.calculate_var_historical(returns, confidence);
        let tail_losses: Vec<f64> = returns.iter()
            .filter(|&&r| r <= -var)
            .copied()
            .collect();

        if tail_losses.is_empty() {
            return var;
        }

        tail_losses.iter().sum::<f64>() / tail_losses.len() as f64
    }

    /// Calculate Sharpe ratio
    pub fn sharpe_ratio(&self, returns: &[f64], risk_free_rate: f64) -> f64 {
        if returns.len() < 2 {
            return 0.0;
        }

        let mean = returns.iter().sum::<f64>() / returns.len() as f64;
        let variance = returns.iter()
            .map(|r| (r - mean).powi(2))
            .sum::<f64>() / (returns.len() - 1) as f64;
        let std_dev = variance.sqrt();

        if std_dev == 0.0 {
            return 0.0;
        }

        (mean - risk_free_rate / 252.0) / std_dev * (252.0_f64).sqrt()
    }

    /// Calculate Sortino ratio
    pub fn sortino_ratio(&self, returns: &[f64], risk_free_rate: f64) -> f64 {
        if returns.len() < 2 {
            return 0.0;
        }

        let mean = returns.iter().sum::<f64>() / returns.len() as f64;
        let downside_returns: Vec<f64> = returns.iter()
            .filter(|&&r| r < risk_free_rate / 252.0)
            .copied()
            .collect();

        if downside_returns.is_empty() {
            return f64::INFINITY;
        }

        let downside_mean = downside_returns.iter().sum::<f64>() / downside_returns.len() as f64;
        let downside_variance = downside_returns.iter()
            .map(|r| (r - downside_mean).powi(2))
            .sum::<f64>() / downside_returns.len() as f64;
        let downside_std = downside_variance.sqrt();

        if downside_std == 0.0 {
            return f64::INFINITY;
        }

        (mean - risk_free_rate / 252.0) / downside_std * (252.0_f64).sqrt()
    }

    /// Calculate maximum drawdown
    pub fn max_drawdown(&self, equity_curve: &[f64]) -> f64 {
        let mut peak = equity_curve[0];
        let mut max_dd = 0.0;

        for &value in equity_curve {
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

    /// Calculate maximum drawdown percentage
    pub fn max_drawdown_pct(&self, equity_curve: &[f64]) -> f64 {
        let mut peak = equity_curve[0];
        let mut max_dd_pct = 0.0;

        for &value in equity_curve {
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

    /// Calculate Calmar ratio
    pub fn calmar_ratio(&self, returns: &[f64], equity_curve: &[f64]) -> f64 {
        let max_dd = self.max_drawdown(equity_curve);
        if max_dd == 0.0 {
            return f64::INFINITY;
        }

        let annual_return = returns.iter().sum::<f64>() / returns.len() as f64 * 252.0;
        annual_return / (max_drawdown / equity_curve[0])
    }

    /// Calculate omega ratio
    pub fn omega_ratio(&self, returns: &[f64], threshold: f64) -> f64 {
        let gains: f64 = returns.iter()
            .filter(|&&r| r > threshold)
            .map(|r| r - threshold)
            .sum();

        let losses: f64 = returns.iter()
            .filter(|&&r| r <= threshold)
            .map(|r| threshold - r)
            .sum();

        if losses == 0.0 {
            return f64::INFINITY;
        }

        gains / losses
    }

    /// Calculate Kelly criterion
    pub fn kelly_criterion(&self, win_rate: f64, avg_win: f64, avg_loss: f64) -> f64 {
        if avg_loss == 0.0 {
            return 0.0;
        }

        let b = avg_win / avg_loss.abs();
        let p = win_rate;
        let q = 1.0 - p;

        (p * b - q) / b
    }

    /// Calculate position size using Kelly criterion
    pub fn kelly_position_size(
        &self,
        balance: f64,
        win_rate: f64,
        avg_win: f64,
        avg_loss: f64,
        max_fraction: f64,
    ) -> f64 {
        let kelly = self.kelly_criterion(win_rate, avg_win, avg_loss);
        (kelly * balance).min(max_fraction * balance).max(0.0)
    }

    /// Calculate position size using volatility targeting
    pub fn volatility_target_position(
        &self,
        balance: f64,
        target_volatility: f64,
        current_volatility: f64,
        max_leverage: f64,
    ) -> f64 {
        if current_volatility == 0.0 {
            return 0.0;
        }

        let leverage = (target_volatility / current_volatility).min(max_leverage);
        balance * leverage
    }

    /// Calculate correlation matrix
    pub fn correlation_matrix(&self, returns_matrix: &[Vec<f64>]) -> Vec<Vec<f64>> {
        let n = returns_matrix.len();
        let mut corr = vec![vec![0.0; n]; n];

        for i in 0..n {
            for j in 0..n {
                corr[i][j] = self.correlation(&returns_matrix[i], &returns_matrix[j]);
            }
        }

        corr
    }

    /// Calculate correlation between two series
    fn correlation(&self, x: &[f64], y: &[f64]) -> f64 {
        if x.len() != y.len() || x.len() < 2 {
            return 0.0;
        }

        let mean_x = x.iter().sum::<f64>() / x.len() as f64;
        let mean_y = y.iter().sum::<f64>() / y.len() as f64;

        let cov: f64 = x.iter().zip(y.iter())
            .map(|(x, y)| (x - x.iter().sum::<f64>() / x.len() as f64) * (y - y.iter().sum::<f64>() / y.len() as f64))
            .sum() / (x.len() - 1) as f64;

        let std_x = (x.iter().map(|v| (v - x.iter().sum::<f64>() / x.len() as f64).powi(2)).sum::<f64>() / (x.len() - 1) as f64).sqrt();
        let std_y = (y.iter().map(|v| (v - y.iter().sum::<f64>() / y.len() as f64).powi(2)).sum::<f64>() / (y.len() - 1) as f64).sqrt();

        if std_x == 0.0 || std_y == 0.0 {
            return 0.0;
        }

        cov / (std_x * std_y)
    }

    /// Calculate portfolio variance
    pub fn portfolio_variance(&self, weights: &[f64], cov_matrix: &[Vec<f64>]) -> f64 {
        let mut variance = 0.0;

        for i in 0..weights.len() {
            for j in 0..weights.len() {
                variance += weights[i] * weights[j] * cov_matrix[i][j];
            }
        }

        variance
    }

    /// Calculate portfolio volatility
    pub fn portfolio_volatility(&self, weights: &[f64], cov_matrix: &[Vec<f64>]) -> f64 {
        self.portfolio_variance(weights, cov_matrix).sqrt()
    }

    /// Calculate marginal contribution to risk
    pub fn marginal_risk(&self, weights: &[f64], cov_matrix: &[Vec<f64>]) -> Vec<f64> {
        let n = weights.len();
        let mut mcr = vec![0.0; n];
        let port_var = self.portfolio_variance(weights, cov_matrix);

        for i in 0..n {
            let mut marginal = 0.0;
            for j in 0..n {
                marginal += weights[j] * cov_matrix[i][j];
            }
            mcr[i] = marginal / port_var.sqrt();
        }

        mcr
    }

    /// Calculate risk contribution
    pub fn risk_contribution(&self, weights: &[f64], cov_matrix: &[Vec<f64>]) -> Vec<f64> {
        let port_vol = self.portfolio_volatility(weights, cov_matrix);
        let mcr = self.marginal_risk(weights, cov_matrix);

        weights.iter().zip(mcr.iter())
            .map(|(w, mcr)| w * mcr * port_vol)
            .collect()
    }

    /// Get z-score for confidence level
    fn z_score(&self, confidence: f64) -> f64 {
        match confidence {
            c if (c - 0.90).abs() < 0.001 => 1.645,
            c if (c - 0.95).abs() < 0.001 => 1.960,
            c if (c - 0.99).abs() < 0.001 => 2.576,
            c if (c - 0.999).abs() < 0.001 => 3.291,
            _ => {
                // Approximate using inverse normal CDF
                let p = (1.0 + confidence) / 2.0;
                self.inverse_normal_cdf(p)
            }
        }
    }

    /// Approximate inverse normal CDF
    fn inverse_normal_cdf(&self, p: f64) -> f64 {
        // Abramowitz and Stegun approximation
        let a1 = -39.6968302866538;
        let a2 = 220.946098424521;
        let a3 = -275.928510446969;
        let a4 = 138.357751867269;
        let a5 = -30.6647980661472;
        let a6 = 2.50662827745924;

        let b1 = -54.4760987982241;
        let b2 = 161.585836858041;
        let b3 = -155.698979859887;
        let b4 = 66.8013118877197;
        let b5 = -13.2806815528857;

        let c1 = -0.00778489400243029;
        let c2 = -0.322396458041136;
        let c3 = -2.40075827716184;
        let c4 = -2.54973253934373;
        let c5 = 4.37466414146497;
        let c6 = 2.93816398269878;

        let d1 = 0.778469570904146;
        let d2 = 0.322467129070039;
        let d2_sq = 0.00245587089628752;
        let d3 = 0.00107265525042044;
        let d4 = 0.000000000000000;

        let q = p - 0.5;

        if q.abs() < 0.42 {
            let r = q * q;
            let num = (((((a6 * r + a5) * r + a4) * r + a3) * r + a2) * r + a1) * q;
            let den = (((((b5 * r + b4) * r + b3) * r + b2) * r + b1) * r + 1.0);
            q * num / den
        } else {
            let r = if q > 0.0 { 1.0 - p } else { p };
            let r = (-r.ln()).sqrt();
            let num = (((((c6 * r + c5) * r + c4) * r + c3) * r + c2) * r + c1);
            let den = (((((d2 * r + d1) * r + 1.0) * r) * r) + 1.0);
            if q < 0.0 { -num / den } else { num / den }
        }
    }
}

/// Portfolio risk metrics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioRiskMetrics {
    pub var_95: f64,
    pub var_99: f64,
    pub cvar_95: f64,
    pub cvar_99: f64,
    pub sharpe_ratio: f64,
    pub sortino_ratio: f64,
    pub calmar_ratio: f64,
    pub max_drawdown: f64,
    pub max_drawdown_pct: f64,
    pub omega_ratio: f64,
    pub portfolio_volatility: f64,
    pub sharpe_ratio_annualized: f64,
    pub skewness: f64,
    pub kurtosis: f64,
    pub var_95_1d: f64,
    pub var_95_10d: f64,
}

impl RiskCalculator {
    /// Calculate comprehensive portfolio risk metrics
    pub fn calculate_portfolio_metrics(
        &self,
        returns: &[f64],
        equity_curve: &[f64],
    ) -> PortfolioRiskMetrics {
        let var_95 = self.calculate_var_historical(returns, 0.95);
        let var_99 = self.calculate_var_historical(returns, 0.99);
        let cvar_95 = self.calculate_cvar(returns, 0.95);
        let cvar_99 = self.calculate_cvar(returns, 0.99);
        let sharpe = self.sharpe_ratio(returns, 0.02);
        let sortino = self.sortino_ratio(returns, 0.02);
        let calmar = self.calmar_ratio(returns, equity_curve);
        let max_dd = self.max_drawdown(equity_curve);
        let max_dd_pct = self.max_drawdown_pct(equity_curve);
        let omega = self.omega_ratio(returns, 0.0);
        let portfolio_vol = self.portfolio_volatility(&[1.0], &vec![vec![self.variance(returns)]]);
        let sharpe_annual = self.sharpe_ratio(returns, 0.02) * (252.0_f64).sqrt();
        let skew = self.skewness(returns);
        let kurt = self.kurtosis(returns);

        // 1-day and 10-day VaR
        let var_95_1d = self.calculate_var_historical(returns, 0.95);
        let var_95_10d = var_95_1d * (10.0_f64).sqrt();

        PortfolioRiskMetrics {
            var_95,
            var_99,
            cvar_95,
            cvar_99,
            sharpe_ratio: sharpe,
            sortino_ratio: sortino,
            calmar_ratio: calmar,
            max_drawdown: self.max_drawdown(equity_curve),
            max_drawdown_pct: self.max_drawdown_pct(equity_curve),
            omega_ratio: omega,
            portfolio_volatility: portfolio_vol,
            sharpe_ratio_annualized: sharpe_annual,
            skewness: skew,
            kurtosis: kurt,
            var_95_1d,
            var_95_10d,
        }
    }

    /// Calculate variance
    fn variance(&self, returns: &[f64]) -> f64 {
        if returns.len() < 2 {
            return 0.0;
        }
        let mean = returns.iter().sum::<f64>() / returns.len() as f64;
        returns.iter()
            .map(|r| (r - mean).powi(2))
            .sum::<f64>() / (returns.len() - 1) as f64
    }

    /// Calculate skewness
    fn skewness(&self, returns: &[f64]) -> f64 {
        if returns.len() < 3 {
            return 0.0;
        }
        let mean = returns.iter().sum::<f64>() / returns.len() as f64;
        let std = self.variance(returns).sqrt();
        if std == 0.0 {
            return 0.0;
        }
        returns.iter()
            .map(|r| ((r - mean) / std).powi(3))
            .sum::<f64>() / returns.len() as f64
    }

    /// Calculate kurtosis
    fn kurtosis(&self, returns: &[f64]) -> f64 {
        if returns.len() < 4 {
            return 0.0;
        }
        let mean = returns.iter().sum::<f64>() / returns.len() as f64;
        let std = self.variance(returns).sqrt();
        if std == 0.0 {
            return 0.0;
        }
        returns.iter()
            .map(|r| ((r - mean) / std).powi(4))
            .sum::<f64>() / returns.len() as f64 - 3.0
    }
}