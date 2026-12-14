//! Strategy optimizer for continuous optimization

use anyhow::Result;
use ndarray::{Array1, Array2};
use rand::Rng;
use rand_distr::{Distribution, Normal};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use uuid::Uuid;

use xax_core::types::*;
use xax_learning::model::*;

/// Strategy optimizer for continuous optimization
pub struct StrategyOptimizer {
    config: OptimizerConfig,
    current_params: Arc<RwLock<StrategyParams>>,
    best_params: Arc<RwLock<Option<StrategyParams>>>,
    param_history: Arc<RwLock<Vec<ParamSnapshot>>>,
    optimization_history: Arc<RwLock<Vec<OptimizationStep>>>,
    current_score: Arc<RwLock<f64>>,
    best_score: Arc<RwLock<f64>>,
    evaluator: Arc<dyn StrategyEvaluator + Send + Sync>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizerConfig {
    pub method: OptimizationMethod,
    pub population_size: usize,
    pub mutation_rate: f64,
    pub mutation_strength: f64,
    pub crossover_rate: f64,
    pub elite_size: usize,
    pub max_generations: usize,
    pub convergence_threshold: f64,
    pub parallel_evaluations: usize,
    pub enable_cmaes: bool,
    pub cmaes_sigma: f64,
    pub cmaes_population_size: usize,
}

impl Default for OptimizerConfig {
    fn default() -> Self {
        Self {
            method: OptimizationMethod::EvolutionaryStrategy,
            population_size: 20,
            mutation_rate: 0.1,
            mutation_strength: 0.1,
            crossover_rate: 0.7,
            elite_size: 2,
            max_generations: 100,
            convergence_threshold: 1e-4,
            parallel_evaluations: 4,
            enable_cmaes: true,
            cmaes_sigma: 0.3,
            cmaes_population_size: 16,
        }
    }
}

/// Strategy evaluator trait
#[async_trait::async_trait]
pub trait StrategyEvaluator: Send + Sync {
    async fn evaluate(&self, params: &StrategyParams) -> Result<f64, anyhow::Error>;
    async fn evaluate_batch(&self, params_list: &[StrategyParams]) -> Result<Vec<f64>, anyhow::Error>;
}

/// Default strategy evaluator using backtesting
pub struct BacktestEvaluator {
    config: BacktestConfig,
    data_provider: Arc<dyn MarketDataProvider + Send + Sync>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacktestConfig {
    pub start_date: chrono::DateTime<chrono::Utc>,
    pub end_date: chrono::DateTime<chrono::Utc>,
    pub initial_balance: f64,
    pub commission_bps: u16,
    pub slippage_bps: u16,
    pub max_positions: usize,
    pub min_trades: usize,
}

impl Default for BacktestConfig {
    fn default() -> Self {
        Self {
            start_date: chrono::Utc::now() - chrono::Duration::days(30),
            end_date: chrono::Utc::now(),
            initial_balance: 10.0,
            commission_bps: 10,
            slippage_bps: 50,
            max_positions: 5,
            min_trades: 10,
        }
    }
}

#[async_trait::async_trait]
impl StrategyEvaluator for BacktestEvaluator {
    async fn evaluate(&self, params: &StrategyParams) -> Result<f64, anyhow::Error> {
        let results = self.evaluate_batch(std::slice::from_ref(params)).await?;
        Ok(results[0])
    }

    async fn evaluate_batch(&self, params_list: &[StrategyParams]) -> Result<Vec<f64>, anyhow::Error> {
        let mut scores = Vec::with_capacity(params_list.len());

        for params in params_list {
            let score = self.run_backtest(params).await?;
            scores.push(score);
        }

        Ok(scores)
    }

    async fn run_backtest(&self, params: &StrategyParams) -> Result<f64, anyhow::Error> {
        // Simplified backtest - in production would use actual historical data
        let mut balance = self.config.initial_balance;
        let mut trades = Vec::new();
        let mut peak_balance = self.config.initial_balance;
        let mut max_drawdown = 0.0;

        // Simulate trading with these parameters
        // This is a placeholder - real implementation would use historical data
        for _ in 0..100 {
            let trade_return = rand::random::<f64>() * 0.2 - 0.1; // -10% to +10%
            let position_size = params.position_size_sol.min(self.config.initial_balance * 0.1);
            let pnl = position_size * trade_return * (1.0 - self.config.commission_bps as f64 / 10000.0);

            balance += pnl;
            trades.push(pnl);

            if balance > peak_balance {
                peak_balance = balance;
            }

            let drawdown = peak_balance - balance;
            if drawdown > max_drawdown {
                max_drawdown = drawdown;
            }

            // Apply stop loss
            if balance < self.config.initial_balance * (1.0 - 0.2) {
                break;
            }
        }

        let total_return = (balance - self.config.initial_balance) / self.config.initial_balance;
        let win_rate = trades.iter().filter(|&t| t > 0.0).count() as f64 / trades.len() as f64;
        let avg_win = trades.iter().filter(|&t| t > 0.0).sum::<f64>() / trades.iter().filter(|&t| t > 0.0).count().max(1) as f64;
        let avg_loss = trades.iter().filter(|&t| t < 0.0).sum::<f64>() / trades.iter().filter(|&t| t < 0.0).count().max(1) as f64;
        let profit_factor = if trades.iter().any(|&t| t < 0.0) {
            trades.iter().filter(|&t| t > 0.0).sum::<f64>() / trades.iter().filter(|&t| t < 0.0).sum::<f64>().abs()
        } else {
            10.0
        };

        let sharpe = if trades.len() > 1 {
            let returns: Vec<f64> = trades.iter().map(|t| t / 10.0).collect(); // Normalize by position size
            let mean = returns.iter().sum::<f64>() / returns.len() as f64;
            let std = (returns.iter().map(|r| (r - returns.iter().sum::<f64>() / returns.len() as f64).powi(2)).sum::<f64>() / returns.len() as f64).sqrt();
            if std > 0.0 { mean / std * (252.0_f64).sqrt() } else { 0.0 }
        } else {
            0.0
        };

        let max_drawdown = 0.0; // Placeholder

        // Composite score
        let score = (trades.iter().sum::<f64>() / 100.0 * 0.3)  // Return
            + (trades.iter().filter(|t| t > 0.0).count() as f64 / 100.0 * 0.2)  // Win rate
            + (profit_factor.min(10.0) / 10.0 * 0.2)  // Profit factor
            + (sharpe.min(5.0) / 5.0 * 0.2)  // Sharpe
            - (max_drawdown * 0.1);  // Drawdown penalty

        Ok(score.max(0.0).min(1.0))
    }
}

/// CMA-ES optimizer for continuous optimization
pub struct CMAESOptimizer {
    config: CMAESConfig,
    mean: Vec<f64>,
    sigma: f64,
    pc: Vec<f64>,
    ps: Vec<f64>,
    C: Vec<Vec<f64>>, // Covariance matrix
    weights: Vec<f64>,
    mueff: f64,
    generation: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CMAESConfig {
    pub sigma: f64,
    pub population_size: usize,
    pub max_iterations: usize,
    pub tol_fun: f64,
    tol_x: f64,
}

impl Default for CMAESConfig {
    fn default() -> Self {
        Self {
            sigma: 0.3,
            population_size: 16,
            max_iterations: 100,
            tol_fun: 1e-12,
            tol_x: 1e-12,
        }
    }
}

/// Differential Evolution optimizer
pub struct DifferentialEvolutionOptimizer {
    config: DEConfig,
    population: Vec<StrategyParams>,
    fitness: Vec<f64>,
    best_idx: usize,
    generation: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DEConfig {
    pub population_size: usize,
    pub max_generations: usize,
    pub crossover_rate: f64,
    pub mutation_factor: f64,
    pub bounds: Vec<(f64, f64)>,
}

impl Default for DEConfig {
    fn default() -> Self {
        Self {
            population_size: 20,
            crossover_rate: 0.7,
            mutation_factor: 0.8,
            bounds: vec![
                (1.0, 100.0),      // buy_threshold
                (100.0, 10000.0),  // sell_threshold
                (0.01, 10.0),      // position_size
                (1.0, 50.0),       // stop_loss_pct
                (1000, 100000),    // priority_fee
                (10, 5000),        // slippage_bps
                (0.1, 20.0),       // min_liquidity
                (10, 10000),       // min_holders
                (100, 50000),      // max_holders
                (1, 168),          // max_duration_hours
            ],
        }
    }
}

/// Bayesian optimization for strategy parameters
pub struct BayesianOptimizer {
    config: BOConfig,
    gp: GaussianProcess,
    acquisition: AcquisitionFunction,
    observations: Vec<(StrategyParams, f64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BOConfig {
    pub n_initial: usize,
    pub n_iterations: usize,
    pub acquisition: AcquisitionType,
    pub kernel: KernelType,
    pub noise: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AcquisitionType {
    ExpectedImprovement,
    UpperConfidenceBound,
    ProbabilityOfImprovement,
    ThompsonSampling,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KernelType {
    RBF,
    Matern32,
    Matern52,
    Linear,
}

/// Gaussian Process for Bayesian Optimization
pub struct GaussianProcess {
    kernel: KernelType,
    noise: f64,
    X: Vec<Vec<f64>>,
    y: Vec<f64>,
    K_inv: Option<ndarray::Array2<f64>>,
    length_scales: Vec<f64>,
    signal_variance: f64,
}

impl GaussianProcess {
    pub fn new(kernel: KernelType, noise: f64, n_dims: usize) -> Self {
        Self {
            kernel: kernel,
            noise,
            X: Vec::new(),
            y: Vec::new(),
            K_inv: None,
            length_scales: vec![1.0; n_dims],
            signal_variance: 1.0,
        }
    }

    pub fn add_observation(&mut self, x: Vec<f64>, y: f64) {
        self.X.push(x);
        self.y.push(y);
    }

    pub fn predict(&self, x: &[f64]) -> (f64, f64) {
        // Simplified GP prediction
        if self.X.is_empty() {
            return (0.0, 1.0);
        }

        // Compute kernel vector
        let mut k = Vec::new();
        for xi in &self.X {
            k.push(self.kernel_fn(x, xi));
        }

        // Simple prediction (mean)
        let mean = self.y.iter().sum::<f64>() / self.y.len() as f64;
        let var = 1.0;

        (mean, var)
    }

    fn kernel_fn(&self, x1: &[f64], x2: &[f64]) -> f64 {
        match self.kernel {
            KernelType::RBF => {
                let dist2: f64 = x1.iter().zip(x2.iter())
                    .map(|(a, b)| (a - b).powi(2))
                    .sum();
                (-0.5 * dist2).exp()
            }
            KernelType::Matern32 => {
                let dist: f64 = x1.iter().zip(x2.iter())
                    .map(|(a, b)| (a - b).powi(2))
                    .sum()
                    .sqrt();
                (1.0 + 3.0_f64.sqrt() * dist) * (-3.0_f64.sqrt() * dist).exp()
            }
            KernelType::Matern52 => {
                let dist: f64 = x1.iter().zip(x2.iter())
                    .map(|(a, b)| (a - b).powi(2))
                    .sum()
                    .sqrt();
                let sqrt5d = 5.0_f64.sqrt() * dist;
                (1.0 + sqrt5d + 5.0 / 3.0 * dist * dist) * (-sqrt5d).exp()
            }
            KernelType::Linear => {
                x1.iter().zip(x2.iter()).map(|(a, b)| a * b).sum()
            }
        }
    }
}

/// Acquisition functions
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AcquisitionType {
    ExpectedImprovement,
    UpperConfidenceBound,
    ProbabilityOfImprovement,
    ThompsonSampling,
}

/// Acquisition function
pub struct AcquisitionFunction {
    func_type: AcquisitionType,
    kappa: f64, // for UCB
}

impl AcquisitionFunction {
    pub fn new(func_type: AcquisitionType) -> Self {
        Self {
            func_type,
            kappa: 2.0,
        }
    }

    pub fn evaluate(&self, mean: f64, std: f64, best_y: f64) -> f64 {
        match self.func_type {
            AcquisitionType::ExpectedImprovement => {
                let z = (mean - best_y) / std.max(1e-9);
                let cdf = 0.5 * (1.0 + (z / std::f64::consts::SQRT_2).erf());
                let pdf = (-0.5 * z * z).exp() / (2.0 * std::f64::consts::PI).sqrt();
                (mean - best_y) * cdf + std * pdf
            }
            AcquisitionType::UpperConfidenceBound => {
                mean + self.kappa * std
            }
            AcquisitionType::ProbabilityOfImprovement => {
                let z = (mean - best_y) / std.max(1e-9);
                0.5 * (1.0 + (z / std::f64::consts::SQRT_2).erf())
            }
            AcquisitionType::ThompsonSampling => {
                use rand_distr::{Distribution, Normal};
                let normal = Normal::new(0.0, 1.0).unwrap();
                mean + std * normal.sample(&mut rand::rng())
            }
        }
    }
}