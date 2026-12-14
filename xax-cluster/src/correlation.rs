//! Correlation analysis for tokens and clusters

use anyhow::Result;
use ndarray::{Array1, Array2, Axis};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use xax_core::types::*;
use xax_core::constants::*;
use xax_cluster::detector::*;

/// Correlation analyzer for token price movements
pub struct CorrelationAnalyzer {
    id: AgentId,
    name: String,
    config: CorrelationConfig,
    state: AgentState,
    price_history: Arc<RwLock<HashMap<TokenId, PriceHistory>>>,
    correlation_matrix: Arc<RwLock<CorrelationMatrix>>,
    cluster_correlations: Arc<RwLock<HashMap<Uuid, ClusterCorrelation>>>,
    shutdown_sender: tokio::sync::broadcast::Sender<()>,
    config: CorrelationConfig,
    metrics: Arc<CorrelationMetrics>,
    rng: rand::rngs::SmallRng,
}

/// Correlation configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorrelationConfig {
    pub enabled: bool,
    pub update_interval_secs: u64,
    pub history_window_hours: u64,
    pub min_data_points: usize,
    pub min_correlation_threshold: f64,
    pub max_correlation_age_hours: u64,
    pub price_update_interval_secs: u64,
    pub min_data_points_for_correlation: usize,
    pub correlation_method: CorrelationMethod,
    pub enable_cross_cluster_correlation: bool,
    pub correlation_decay_factor: f64,
}

impl Default for CorrelationConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            update_interval_secs: 60,
            history_window_hours: 24,
            min_data_points: 30,
            min_correlation_threshold: 0.5,
            max_correlation_age_hours: 48,
            price_update_interval_secs: 10,
            min_data_points_for_correlation: 30,
            correlation_method: CorrelationMethod::Pearson,
            enable_cross_cluster_correlation: true,
            correlation_decay_factor: 0.95,
        }
    }
}

/// Correlation method
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CorrelationMethod {
    Pearson,
    Spearman,
    Kendall,
    Rolling,
}

/// Correlation metrics
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct CorrelationMetrics {
    pub pairs_analyzed: u64,
    pub strong_correlations: u64,
    pub negative_correlations: u64,
    pub cluster_correlations: u64,
    pub avg_correlation: f64,
    pub max_correlation: f64,
    pub computation_time_ms: u64,
}

/// Price history for a token
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceHistory {
    pub token_id: TokenId,
    pub prices: Vec<PricePoint>,
    pub max_points: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PricePoint {
    pub timestamp: DateTime<Utc>,
    pub price_sol: f64,
    pub volume: f64,
}

impl PriceHistory {
    pub fn new(token_id: TokenId, max_points: usize) -> Self {
        Self {
            token_id,
            prices: Vec::with_capacity(max_points),
            max_points,
        }
    }

    pub fn add_price(&mut self, price: f64, volume: f64) {
        let point = PricePoint {
            timestamp: Utc::now(),
            price_sol: price,
            volume,
        };

        self.prices.push(point);
        if self.prices.len() > self.max_points {
            self.prices.remove(0);
        }
    }

    pub fn get_prices(&self) -> Vec<f64> {
        self.prices.iter().map(|p| p.price_sol).collect()
    }

    pub fn get_returns(&self) -> Vec<f64> {
        let prices = self.get_prices();
        if prices.len() < 2 {
            return Vec::new();
        }
        prices.windows(2)
            .map(|w| (w[1] - w[0]) / w[0])
            .collect()
    }

    pub fn get_volume_weighted_price(&self, window: usize) -> f64 {
        let len = self.prices.len();
        if len == 0 {
            return 0.0;
        }

        let window = window.min(len);
        let recent = &self.prices[len - window..];

        let mut weighted_sum = 0.0;
        let mut volume_sum = 0.0;

        for point in recent {
            weighted_sum += point.price_sol * point.volume;
            volume_sum += point.volume;
        }

        if volume_sum == 0.0 {
            return self.prices.last().map(|p| p.price_sol).unwrap_or(0.0);
        }

        weighted_sum / volume_sum
    }
}

/// Correlation matrix
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CorrelationMatrix {
    pub tokens: Vec<TokenId>,
    pub matrix: Vec<Vec<f64>>,
    pub last_updated: DateTime<Utc>,
    pub method: CorrelationMethod,
}

impl CorrelationMatrix {
    pub fn new(tokens: Vec<TokenId>) -> Self {
        let n = tokens.len();
        Self {
            tokens,
            matrix: vec![vec![0.0; n]; n],
            last_updated: Utc::now(),
            method: CorrelationMethod::Pearson,
        }
    }

    pub fn get_correlation(&self, i: usize, j: usize) -> Option<f64> {
        self.matrix.get(i).and_then(|row| row.get(j)).copied()
    }

    pub fn set_correlation(&mut self, i: usize, j: usize, value: f64) {
        if i < self.matrix.len() && j < self.matrix[0].len() {
            self.matrix[i][j] = value;
            self.matrix[j][i] = value;
        }
    }

    pub fn get_token_index(&self, token: &TokenId) -> Option<usize> {
        self.tokens.iter().position(|t| t == token)
    }
}

/// Cluster correlation
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ClusterCorrelation {
    pub cluster_id: Uuid,
    pub internal_correlation: f64,
    pub external_correlations: HashMap<Uuid, f64>,
    pub avg_internal_correlation: f64,
    pub max_correlation: f64,
    pub min_correlation: f64,
    pub last_updated: DateTime<Utc>,
}

/// Correlation result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorrelationResult {
    pub token_a: TokenId,
    pub token_b: TokenId,
    pub correlation: f64,
    pub p_value: Option<f64>,
    pub sample_size: usize,
    pub method: CorrelationMethod,
    pub timestamp: DateTime<Utc>,
}

impl CorrelationAnalyzer {
    /// Create a new correlation analyzer
    pub fn new(config: CorrelationConfig) -> Self {
        let id = Uuid::new_v4();
        let (shutdown_sender, _) = tokio::sync::broadcast::channel(1);

        Self {
            id: Uuid::new_v4(),
            name: "X2Y2-Correlation".to_string(),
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
            price_history: Arc::new(RwLock::new(HashMap::new())),
            correlation_matrix: Arc::new(RwLock::new(CorrelationMatrix::default())),
            cluster_correlations: Arc::new(RwLock::new(HashMap::new())),
            shutdown_sender,
            config: CorrelationConfig::default(),
            metrics: Arc::new(CorrelationMetrics::default()),
            rng: rand::rngs::SmallRng::from_entropy(),
        }
    }

    /// Initialize the correlation analyzer
    pub async fn initialize(&mut self) -> Result<(), anyhow::Error> {
        info!("Initializing Correlation Analyzer: {}", self.name);
        self.state.status = AgentStatus::Running;
        info!("Correlation Analyzer initialized: {}", self.id);
        Ok(())
    }

    /// Main correlation analyzer loop
    pub async fn run(&mut self) -> Result<(), anyhow::Error> {
        info!("Starting Correlation Analyzer main loop");

        let mut update_interval = interval(Duration::from_secs(self.config.update_interval_secs));
        let mut price_update_interval = interval(Duration::from_secs(self.config.price_update_interval_secs));
        let mut cleanup_interval = interval(Duration::from_secs(3600)); // 1 hour

        loop {
            tokio::select! {
                _ = update_interval.tick() => {
                    if self.config.enabled {
                        if let Err(e) = self.update_correlations().await {
                            error!("Correlation update error: {}", e);
                        }
                    }
                }
                _ = price_update_interval.tick() => {
                    // Prices would be updated from market data
                }
                _ = cleanup_interval.tick() => {
                    self.cleanup_old_data().await;
                }
            }
        }
    }

    /// Update correlations
    async fn update_correlations(&mut self) -> Result<(), anyhow::Error> {
        let start = Instant::now();

        // Get all price histories
        let histories = self.price_history.read().clone();

        if histories.len() < 2 {
            return Ok(());
        }

        // Build token list
        let tokens: Vec<TokenId> = histories.keys().cloned().collect();
        let n = tokens.len();

        if n < 2 {
            return Ok(());
        }

        // Get returns for each token
        let mut returns_matrix = Vec::new();
        for token in &tokens {
            if let Some(history) = self.price_history.read().get(token) {
                let returns = history.get_returns();
                if returns.len() >= self.config.min_data_points_for_correlation {
                    returns_matrix.push(returns);
                } else {
                    return Ok(()); // Not enough data
                }
            } else {
                return Ok(()); // Missing data
            }
        }

        // Calculate correlation matrix
        let mut matrix = CorrelationMatrix::new(tokens.clone());
        matrix.method = self.config.correlation_method;

        for i in 0..returns_matrix.len() {
            for j in i..returns_matrix.len() {
                let corr = self.calculate_correlation(
                    &returns_matrix[i],
                    &returns_matrix[j],
                    self.config.correlation_method,
                );
                matrix.set_correlation(i, j, corr);
            }
        }

        // Update metrics
        let mut metrics = self.metrics.clone();
        metrics.pairs_analyzed += 1;

        let mut strong_count = 0;
        let mut negative_count = 0;
        let mut sum_corr = 0.0;
        let mut max_corr = -1.0;
        let mut count = 0;

        for i in 0..n {
            for j in i+1..n {
                let corr = matrix.get_correlation(i, j).unwrap_or(0.0);
                sum_corr += corr;
                max_corr = max_corr.max(corr);
                count += 1;

                if corr.abs() >= self.config.min_correlation_threshold {
                    strong_count += 1;
                }
                if corr < 0.0 {
                    negative_count += 1;
                }
            }
        }

        metrics.strong_correlations = strong_count;
        metrics.negative_correlations = negative_count;
        metrics.avg_correlation = if count > 0 { sum_corr / count as f64 } else { 0.0 };
        metrics.max_correlation = max_corr;
        metrics.computation_time_ms = start.elapsed().as_millis() as u64;

        // Update cluster correlations
        self.update_cluster_correlations().await?;

        // Update matrix
        *self.correlation_matrix.write() = matrix;

        Ok(())
    }

    /// Calculate correlation between two return series
    fn calculate_correlation(
        &self,
        returns_a: &[f64],
        returns_b: &[f64],
        method: CorrelationMethod,
    ) -> f64 {
        if returns_a.len() != returns_b.len() || returns_a.len() < 2 {
            return 0.0;
        }

        match method {
            CorrelationMethod::Pearson => self.pearson_correlation(returns_a, returns_b),
            CorrelationMethod::Spearman => self.spearman_correlation(returns_a, returns_b),
            CorrelationMethod::Kendall => self.kendall_correlation(returns_a, returns_b),
            CorrelationMethod::Rolling => self.rolling_correlation(returns_a, returns_b),
        }
    }

    /// Pearson correlation coefficient
    fn pearson_correlation(&self, x: &[f64], y: &[f64]) -> f64 {
        if x.len() != y.len() || x.len() < 2 {
            return 0.0;
        }

        let mean_x = x.iter().sum::<f64>() / x.len() as f64;
        let mean_y = y.iter().sum::<f64>() / y.len() as f64;

        let mut numerator = 0.0;
        let mut sum_x_sq = 0.0;
        let mut sum_y_sq = 0.0;

        for (x_val, y_val) in x.iter().zip(y.iter()) {
            let dx = x_val - x.iter().sum::<f64>() / x.len() as f64;
            let dy = y_val - y.iter().sum::<f64>() / y.len() as f64;
            numerator += dx * dy;
            sum_x_sq += dx * dx;
            sum_y_sq += dy * dy;
        }

        let denominator = (sum_x_sq * sum_y_sq).sqrt();
        if denominator == 0.0 {
            return 0.0;
        }

        numerator / denominator
    }

    /// Spearman rank correlation
    fn spearman_correlation(&self, x: &[f64], y: &[f64]) -> f64 {
        if x.len() != y.len() || x.len() < 2 {
            return 0.0;
        }

        // Rank the values
        let rank_x = self.rank_values(x);
        let rank_y = self.rank_values(y);

        self.pearson_correlation(&rank_x, &rank_y)
    }

    /// Rank values for Spearman
    fn rank_values(&self, values: &[f64]) -> Vec<f64> {
        let mut indexed: Vec<(usize, f64)> = values.iter().enumerate().map(|(i, &v)| (i, v)).collect();
        indexed.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());

        let mut ranks = vec![0.0; values.len()];
        for (rank, (idx, _)) in indexed.iter().enumerate() {
            ranks[*idx] = (rank + 1) as f64;
        }

        ranks
    }

    /// Kendall tau correlation
    fn kendall_correlation(&self, x: &[f64], y: &[f64]) -> f64 {
        if x.len() != y.len() || x.len() < 2 {
            return 0.0;
        }

        let n = x.len();
        let mut concordant = 0;
        let mut discordant = 0;

        for i in 0..n {
            for j in i+1..n {
                let dx = x[i] - x[j];
                let dy = y[i] - y[j];

                if dx * dy > 0.0 {
                    concordant += 1;
                } else if dx * dy < 0.0 {
                    discordant += 1;
                }
            }
        }

        let total_pairs = (x.len() * (x.len() - 1) / 2) as f64;
        if total_pairs == 0.0 {
            return 0.0;
        }

        (concordant - discordant) as f64 / total_pairs
    }

    /// Rolling correlation (last N points)
    fn rolling_correlation(&self, x: &[f64], y: &[f64]) -> f64 {
        let window = 30.min(x.len());
        if window < 5 {
            return self.pearson_correlation(x, y);
        }

        let x_window = &x[x.len() - window..];
        let y_window = &y[y.len() - window..];

        self.pearson_correlation(x_window, y_window)
    }

    /// Update cluster correlations
    async fn update_cluster_correlations(&self) -> Result<(), anyhow::Error> {
        // Would analyze correlations within and between clusters
        Ok(())
    }

    /// Cleanup old price data
    async fn cleanup_old_data(&self) {
        let mut histories = self.price_history.write();
        let max_age = Duration::from_secs(self.config.max_correlation_age_hours * 3600);
        let now = Utc::now();

        for (_, history) in histories.iter_mut() {
            history.prices.retain(|p| {
                now.signed_duration_since(p.timestamp).to_std().unwrap_or(Duration::MAX) < max_age
            });
        }
    }

    /// Add price point
    pub async fn add_price(&self, token: TokenId, price: f64, volume: f64) {
        let mut histories = self.price_history.write();
        let history = histories.entry(token).or_insert_with(|| {
            PriceHistory::new(token, 10000)
        });
        history.add_price(price, volume);
    }

    /// Get correlation between two tokens
    pub async fn get_correlation(&self, token_a: &TokenId, token_b: &TokenId) -> Option<f64> {
        let matrix = self.correlation_matrix.read();
        let idx_a = matrix.get_token_index(token_a)?;
        let idx_b = matrix.get_token_index(token_b)?;
        matrix.get_correlation(idx_a, idx_b)
    }

    /// Get correlation matrix
    pub async fn get_correlation_matrix(&self) -> CorrelationMatrix {
        self.correlation_matrix.read().clone()
    }

    /// Get highly correlated tokens
    pub async fn get_highly_correlated(&self, token: &TokenId, threshold: f64) -> Vec<(TokenId, f64)> {
        let matrix = self.correlation_matrix.read();
        let idx = matrix.get_token_index(token)?;

        let mut results = Vec::new();
        for (i, token_b) in matrix.tokens.iter().enumerate() {
            if i != idx {
                if let Some(corr) = matrix.get_correlation(idx, i) {
                    if corr.abs() >= 0.7 {
                        results.push((token_b.clone(), corr));
                    }
                }
            }
        }

        results.sort_by(|a, b| b.1.abs().partial_cmp(&a.1.abs()).unwrap());
        results
    }

    /// Get anti-correlated tokens
    pub async fn get_anti_correlated(&self, token: &TokenId, threshold: f64) -> Vec<(TokenId, f64)> {
        let matrix = self.correlation_matrix.read();
        let idx = matrix.get_token_index(token)?;

        let mut results = Vec::new();
        for (i, token_b) in matrix.tokens.iter().enumerate() {
            if i != idx {
                if let Some(corr) = matrix.get_correlation(idx, i) {
                    if corr <= -threshold {
                        results.push((token_b.clone(), corr));
                    }
                }
            }
        }

        results.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        results
    }

    /// Get correlation metrics
    pub async fn get_metrics(&self) -> CorrelationMetrics {
        self.metrics.clone()
    }

    /// Shutdown the analyzer
    pub async fn shutdown(&mut self) -> Result<(), anyhow::Error> {
        info!("Shutting down Correlation Analyzer");
        self.state.status = AgentStatus::Stopping;
        let _ = self.shutdown_sender.send(());
        self.state.status = AgentStatus::Stopped;
        Ok(())
    }
}

impl xax_core::traits::Agent for CorrelationAnalyzer {
    fn id(&self) -> xax_core::types::AgentId {
        self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn agent_type(&self) -> xax_core::types::AgentType {
        xax_core::types::AgentType::ClusterTrader
    }

    async fn initialize(&mut self, context: &xax_core::traits::AgentContext) -> Result<(), anyhow::Error> {
        self.initialize().await
    }

    async fn run(&mut self) -> Result<(), anyhow::Error> {
        self.run().await
    }

    async fn decide(&self, context: &xax_core::traits::DecisionContext) -> Result<xax_core::traits::AgentDecision, anyhow::Error> {
        Ok(xax_core::traits::AgentDecision {
            agent_id: self.id,
            decision_type: xax_core::traits::DecisionType::Hold,
            token_id: None,
            confidence: 0.5,
            reasoning: "Analyzing correlations".to_string(),
            parameters: HashMap::new(),
            timestamp: chrono::Utc::now(),
        })
    }

    async fn learn(&mut self, outcome: &xax_core::traits::LearningOutcome) -> Result<(), anyhow::Error> {
        Ok(())
    }

    fn state(&self) -> xax_core::types::AgentState {
        self.state.clone()
    }

    async fn shutdown(&mut self) -> Result<(), anyhow::Error> {
        self.shutdown().await
    }
}