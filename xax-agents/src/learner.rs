//! Learner Agent - Continuous learning and strategy optimization

use async_trait::async_trait;
use dashmap::DashMap;
use parking_lot::RwLock;
use ndarray::{Array1, Array2, Axis};
use rand::Rng;
use rand_distr::{Normal, Distribution};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc};
use tokio::time::{interval, timeout};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use xax_core::{
    types::*,
    traits::*,
    error::XaxError,
    constants::*,
};

/// Learner agent for continuous learning and strategy optimization
pub struct LearnerAgent {
    id: AgentId,
    name: String,
    config: LearnerConfig,
    state: AgentState,
    model: Arc<RwLock<Option<TradingModel>>>,
    experience_buffer: Arc<RwLock<ExperienceBuffer>>,
    performance_tracker: Arc<RwLock<PerformanceTracker>>,
    strategy_optimizer: Arc<RwLock<StrategyOptimizer>>,
    shutdown_sender: broadcast::Sender<()>,
    config: LearnerConfig,
    metrics: Arc<LearnerMetrics>,
    rng: rand::rngs::SmallRng,
}

/// Learner agent configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LearnerConfig {
    pub enabled: bool,
    pub update_interval_secs: u64,
    pub min_trades_for_update: usize,
    pub batch_size: usize,
    pub learning_rate: f64,
    pub exploration_rate: f64,
    pub exploration_decay: f64,
    pub min_exploration_rate: f64,
    pub model_path: String,
    pub auto_save_interval_secs: u64,
    pub min_trades_for_training: usize,
    pub validation_split: f64,
    pub early_stopping_patience: usize,
    pub max_epochs: usize,
    pub hidden_layers: Vec<usize>,
    pub dropout_rate: f64,
    pub reward_scaling: f64,
    pub gamma: f64,
    pub tau: f64,
    pub enable_online_learning: bool,
    pub enable_ensemble: bool,
    pub ensemble_size: usize,
}

impl Default for LearnerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            update_interval_secs: 300,
            min_trades_for_update: 50,
            batch_size: 32,
            learning_rate: 0.001,
            exploration_rate: 0.1,
            exploration_decay: 0.995,
            min_exploration_rate: 0.01,
            model_path: "models/xax_model.bin".to_string(),
            auto_save_interval_secs: 3600,
            min_trades_for_training: 100,
            validation_split: 0.2,
            early_stopping_patience: 10,
            max_epochs: 100,
            hidden_layers: vec![128, 64, 32],
            dropout_rate: 0.2,
            reward_scaling: 1.0,
            gamma: 0.99,
            tau: 0.005,
            enable_online_learning: true,
            enable_ensemble: true,
            ensemble_size: 5,
        }
    }
}

/// Learner metrics
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct LearnerMetrics {
    pub training_cycles: u64,
    pub total_samples: u64,
    pub model_accuracy: f64,
    pub model_loss: f64,
    pub exploration_rate: f64,
    pub model_saves: u64,
    pub model_loads: u64,
    pub predictions_made: u64,
    pub correct_predictions: u64,
    pub avg_prediction_confidence: f64,
    pub model_version: u32,
    pub last_training_time: Option<DateTime<Utc>>,
    pub training_duration_ms: u64,
    pub best_accuracy: f64,
    pub ensemble_agreement: f64,
}

/// Experience buffer for replay
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ExperienceBuffer {
    pub experiences: Vec<Experience>,
    pub max_size: usize,
    pub current_size: usize,
    pub priority_sum: f64,
    pub alpha: f64,
    pub beta: f64,
    pub epsilon: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Experience {
    pub state: StateVector,
    pub action: ActionVector,
    pub reward: f64,
    pub next_state: StateVector,
    pub done: bool,
    pub priority: f64,
    pub timestamp: DateTime<Utc>,
    pub trade_id: Option<TradeId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateVector {
    pub features: Vec<f64>,
    pub feature_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionVector {
    pub action_type: ActionType,
    pub parameters: Vec<f64>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActionType {
    Buy,
    Sell,
    Hold,
    AdjustStopLoss,
    AdjustTakeProfit,
}

/// Performance tracker
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PerformanceTracker {
    pub episode_rewards: Vec<f64>,
    pub episode_lengths: Vec<u64>,
    pub win_rates: Vec<f64>,
    pub sharpe_ratios: Vec<f64>,
    pub max_drawdowns: Vec<f64>,
    pub total_episodes: u64,
    pub best_episode_reward: f64,
    pub avg_episode_reward: f64,
    pub recent_win_rate: f64,
    pub recent_avg_reward: f64,
}

/// Strategy optimizer
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StrategyOptimizer {
    pub current_params: StrategyParams,
    pub best_params: Option<StrategyParams>,
    pub param_history: Vec<ParamSnapshot>,
    pub optimization_history: Vec<OptimizationStep>,
    pub current_score: f64,
    pub best_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StrategyParams {
    pub buy_threshold_p10d: u64,
    pub sell_threshold_p10d: u64,
    pub position_size_sol: f64,
    pub stop_loss_pct: f64,
    pub take_profit_levels: Vec<f64>,
    pub priority_fee_lamports: u64,
    slippage_bps: u16,
    min_liquidity_sol: f64,
    min_holder_count: u32,
    max_holder_count: u32,
    max_position_duration_hours: u64,
    min_cluster_strength: f64,
    require_cluster: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParamSnapshot {
    pub params: StrategyParams,
    pub score: f64,
    pub timestamp: DateTime<Utc>,
    pub iteration: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizationStep {
    pub iteration: u32,
    pub params_before: StrategyParams,
    pub params_after: StrategyParams,
    pub score_before: f64,
    pub score_after: f64,
    pub improvement: f64,
    pub method: OptimizationMethod,
    timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OptimizationMethod {
    GradientDescent,
    EvolutionaryStrategy,
    BayesianOptimization,
    RandomSearch,
    GridSearch,
    CMAES,
}

/// Trading model (simplified neural network)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradingModel {
    pub layers: Vec<Layer>,
    pub input_size: usize,
    pub output_size: usize,
    pub version: u32,
    pub created_at: DateTime<Utc>,
    pub accuracy: f64,
    pub loss: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Layer {
    pub weights: Array2<f64>,
    pub biases: Array1<f64>,
    pub activation: ActivationType,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActivationType {
    ReLU,
    Tanh,
    Sigmoid,
    Linear,
    LeakyReLU,
    Swish,
}

impl TradingModel {
    pub fn new(input_size: usize, hidden_layers: Vec<usize>, output_size: usize) -> Self {
        let mut layers = Vec::new();
        let mut prev_size = input_size;

        for &hidden_size in &hidden_layers {
            let weights = Array2::from_shape_fn((hidden_size, prev_size), |_| {
                rand::random::<f64>() * 0.1 - 0.05
            });
            let biases = Array1::from_shape_fn(hidden_size, |_| 0.0);
            layers.push(Layer {
                weights,
                biases,
                activation: ActivationType::ReLU,
            });
            prev_size = hidden_size;
        }

        // Output layer
        let weights = Array2::from_shape_fn((output_size, prev_size), |_| {
            rand::random::<f64>() * 0.1 - 0.05
        });
        let biases = Array1::from_shape_fn(output_size, |_| 0.0);
        layers.push(Layer {
            weights,
            biases,
            activation: ActivationType::Linear,
        });

        Self {
            layers,
            input_size,
            output_size,
            version: 1,
            created_at: Utc::now(),
            accuracy: 0.0,
            loss: f64::INFINITY,
        }
    }

    pub fn forward(&self, input: &Array1<f64>) -> Array1<f64> {
        let mut x = input.clone();

        for layer in &self.layers {
            x = layer.weights.dot(&x) + &layer.biases;

            match layer.activation {
                ActivationType::ReLU => {
                    x.mapv_inplace(|x| x.max(0.0));
                }
                ActivationType::Tanh => {
                    x.mapv_inplace(|x| x.tanh());
                }
                ActivationType::Sigmoid => {
                    x.mapv_inplace(|x| 1.0 / (1.0 + (-x).exp()));
                }
                ActivationType::Linear => {}
                ActivationType::LeakyReLU => {
                    x.mapv_inplace(|x| if x > 0.0 { x } else { 0.01 * x });
                }
                ActivationType::Swish => {
                    x.mapv_inplace(|x| x / (1.0 + (-x).exp()));
                }
            }
        }

        x
    }

    pub fn predict(&self, features: &[f64]) -> Vec<f64> {
        let input = Array1::from_vec(features.to_vec());
        let output = self.forward(&input);
        output.to_vec()
    }

    pub fn mutate(&mut self, mutation_rate: f64, mutation_strength: f64) {
        let mut rng = rand::rng();
        for layer in &mut self.layers {
            layer.weights.mapv_inplace(|w| {
                if rng.random::<f64>() < mutation_rate {
                    w + rng.random::<f64>() * mutation_strength * 2.0 - mutation_strength
                } else {
                    w
                }
            });
            layer.biases.mapv_inplace(|b| {
                if rng.random::<f64>() < mutation_rate {
                    b + rng.random::<f64>() * mutation_strength * 2.0 - mutation_strength
                } else {
                    b
                }
            });
        }
    }

    pub fn crossover(&self, other: &TradingModel) -> TradingModel {
        let mut child = self.clone();
        let mut rng = rand::rng();

        for (i, (layer_self, layer_other)) in self.layers.iter().zip(other.layers.iter()).enumerate() {
            let mut weights = layer_self.weights.clone();
            let mut biases = layer_self.biases.clone();

            for j in 0..weights.nrows() {
                for k in 0..weights.ncols() {
                    if rng.random::<f64>() < 0.5 {
                        weights[[j, k]] = layer_other.weights[[j, k]];
                    }
                }

                for j in 0..biases.len() {
                    if rng.random::<f64>() < 0.5 {
                        biases[j] = layer_other.biases[j];
                    }
                }

                child.layers[i].weights = weights;
                child.layers[i].biases = biases;
            }

            child.version = self.version.max(other.version) + 1;
            child
        }
    }
}

/// Ensemble model for robust predictions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnsembleModel {
    pub models: Vec<TradingModel>,
    pub weights: Vec<f64>,
    pub diversity_threshold: f64,
}

impl EnsembleModel {
    pub fn new(models: Vec<TradingModel>) -> Self {
        let n = models.len();
        Self {
            models,
            weights: vec![1.0 / n as f64; n],
            diversity_threshold: 0.1,
        }
    }

    pub fn predict(&self, features: &[f64]) -> Vec<f64> {
        let mut predictions = Vec::new();

        for (model, weight) in self.models.iter().zip(self.weights.iter()) {
            let pred = model.predict(features);
            predictions.push((pred, *weight));
        }

        // Weighted average
        let mut result = vec![0.0; predictions[0].0.len()];
        for (pred, weight) in predictions {
            for (i, val) in pred.iter().enumerate() {
                result[i] += val * weight;
            }
        }

        result
    }

    pub fn agreement(&self, features: &[f64]) -> f64 {
        let preds: Vec<Vec<f64>> = self.models.iter()
            .map(|m| m.predict(features))
            .collect();

        let mut agreements = 0;
        let mut total = 0;

        for i in 0..preds[0].len() {
            let mut same = true;
            for j in 1..preds.len() {
                if (preds[j][i] - preds[0][i]).abs() > 0.1 {
                    same = false;
                    break;
                }
            }
            if same {
                agreements += 1;
            }
            total += 1;
        }

        agreements as f64 / total as f64
    }
}

impl LearnerAgent {
    /// Create a new learner agent
    pub fn new(config: LearnerConfig) -> Self {
        let id = Uuid::new_v4();
        let (shutdown_sender, _) = broadcast::channel(1);

        Self {
            id: Uuid::new_v4(),
            name: "X2Y2-Learner".to_string(),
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
            model: Arc::new(RwLock::new(None)),
            experience_buffer: Arc::new(RwLock::new(ExperienceBuffer {
                experiences: Vec::new(),
                max_size: 100000,
                current_size: 0,
                priority_sum: 0.0,
                alpha: 0.6,
                beta: 0.4,
                epsilon: 1e-6,
            })),
            performance_tracker: Arc::new(RwLock::new(PerformanceTracker::default())),
            strategy_optimizer: Arc::new(RwLock::new(StrategyOptimizer::default())),
            shutdown_sender,
            config: LearnerConfig::default(),
            metrics: Arc::new(LearnerMetrics::default()),
            rng: rand::rngs::SmallRng::from_entropy(),
        }
    }

    /// Initialize the learner
    pub async fn initialize(&mut self) -> Result<(), XaxError> {
        info!("Initializing Learner Agent: {}", self.name);

        // Initialize model
        let model = TradingModel::new(
            50, // input features
            self.config.hidden_layers.clone(),
            3, // actions: buy, sell, hold
        );

        *self.model.write() = Some(model);

        // Initialize ensemble if enabled
        if self.config.enable_ensemble {
            let mut ensemble = Vec::new();
            for _ in 0..self.config.ensemble_size {
                ensemble.push(TradingModel::new(
                    50,
                    self.config.hidden_layers.clone(),
                    3,
                ));
            }
        }

        self.state.status = AgentStatus::Running;
        info!("Learner Agent initialized: {}", self.id);
        Ok(())
    }

    /// Main learner loop
    pub async fn run(&mut self) -> Result<(), XaxError> {
        info!("Starting Learner Agent main loop");

        let mut training_interval = interval(Duration::from_secs(self.config.update_interval_secs));
        let mut save_interval = interval(Duration::from_secs(self.config.auto_save_interval_secs));
        let mut exploration_decay_interval = interval(Duration::from_secs(3600)); // 1 hour

        loop {
            tokio::select! {
                _ = training_interval.tick() => {
                    if self.config.enabled && self.config.enable_online_learning {
                        if let Err(e) = self.train_step().await {
                            error!("Training step error: {}", e);
                        }
                    }
                }
                _ = save_interval.tick() => {
                    if let Err(e) = self.save_model().await {
                        error!("Model save error: {}", e);
                    }
                }
                _ = exploration_decay_interval.tick() => {
                    self.decay_exploration();
                }
            }
        }
    }

    /// Training step
    async fn train_step(&mut self) -> Result<(), XaxError> {
        let start = Instant::now();

        // Get batch from experience buffer
        let batch = self.sample_batch().await?;
        if batch.is_empty() {
            return Ok(());
        }

        // Forward pass
        let mut model = self.model.write();
        if let Some(model) = model.as_mut() {
            let mut total_loss = 0.0;
            let mut correct = 0;

            for experience in batch {
                let prediction = model.predict(&experience.state.features);
                let target = self.experience_to_target(&experience);

                // Calculate loss (MSE)
                let loss = prediction.iter()
                    .zip(target.iter())
                    .map(|(p, t)| (p - t).powi(2))
                    .sum::<f64>() / target.len() as f64;

                total_loss += loss;

                // Check if prediction matches
                let pred_action = prediction.iter()
                    .enumerate()
                    .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                    .map(|(i, _)| i)
                    .unwrap_or(0);

                let target_action = target.iter()
                    .enumerate()
                    .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                    .map(|(i, _)| i)
                    .unwrap_or(0);

                if pred_action == target_action {
                    correct += 1;
                }
            }

            let accuracy = correct as f64 / batch.len() as f64;
            let avg_loss = total_loss / batch.len() as f64;

            // Update metrics
            let mut metrics = self.metrics.lock().unwrap();
            metrics.training_cycles += 1;
            metrics.total_samples += batch.len() as u64;
            metrics.model_accuracy = accuracy;
            metrics.model_loss = avg_loss;
            metrics.training_duration_ms = start.elapsed().as_millis() as u64;
            metrics.last_training_time = Some(Utc::now());

            if accuracy > metrics.best_accuracy {
                metrics.best_accuracy = accuracy;
            }

            info!("Training cycle completed: accuracy={:.4}, loss={:.6}", accuracy, avg_loss);
        }

        // Update exploration rate
        self.decay_exploration();

        self.metrics.predictions_made += 1;
        self.metrics.model_version += 1;

        Ok(())
    }

    /// Sample batch from experience buffer
    async fn sample_batch(&self) -> Result<Vec<Experience>, XaxError> {
        let buffer = self.experience_buffer.read();
        let size = buffer.current_size.min(self.config.batch_size);

        if buffer.experiences.is_empty() {
            return Ok(vec![]);
        }

        let mut rng = rand::rng();
        let mut batch = Vec::with_capacity(size);

        for _ in 0..size {
            let idx = rng.random_range(0..buffer.experiences.len());
            batch.push(buffer.experiences[idx].clone());
        }

        Ok(batch)
    }

    /// Convert experience to target vector
    fn experience_to_target(&self, exp: &Experience) -> Vec<f64> {
        let mut target = vec![0.0; 3]; // buy, sell, hold
        match exp.action.action_type {
            ActionType::Buy => target[0] = 1.0,
            ActionType::Sell => target[1] = 1.0,
            ActionType::Hold => target[2] = 1.0,
            _ => target[2] = 1.0,
        }
        target
    }

    /// Add experience to buffer
    pub async fn add_experience(&self, experience: Experience) -> Result<(), XaxError> {
        let mut buffer = self.experience_buffer.write();
        buffer.experiences.push(experience);
        buffer.current_size = buffer.experiences.len().min(buffer.max_size);

        if buffer.experiences.len() > buffer.max_size {
            buffer.experiences.remove(0);
        }

        Ok(())
    }

    /// Record trade outcome for learning
    pub async fn record_outcome(&self, trade_id: TradeId, state: StateVector, action: ActionVector, reward: f64, next_state: StateVector, done: bool) -> Result<(), XaxError> {
        let experience = Experience {
            state,
            action,
            reward: reward * self.config.reward_scaling,
            next_state,
            done,
            priority: reward.abs(),
            timestamp: Utc::now(),
            trade_id: Some(trade_id),
        };

        self.add_experience(experience).await?;
        Ok(())
    }

    /// Decay exploration rate
    fn decay_exploration(&self) {
        let mut metrics = self.metrics.lock().unwrap();
        metrics.exploration_rate = (metrics.exploration_rate * self.config.exploration_decay)
            .max(self.config.min_exploration_rate);
    }

    /// Save model to disk
    async fn save_model(&self) -> Result<(), XaxError> {
        let model = self.model.read();
        if let Some(model) = model.as_ref() {
            let data = bincode::serialize(model)?;
            tokio::fs::write(&self.config.model_path, data).await?;
            self.metrics.lock().unwrap().model_saves += 1;
            info!("Model saved to {}", self.config.model_path);
        }
        Ok(())
    }

    /// Load model from disk
    pub async fn load_model(&mut self) -> Result<(), XaxError> {
        if tokio::fs::try_exists(&self.config.model_path).await.unwrap_or(false) {
            let data = tokio::fs::read(&self.config.model_path).await?;
            let model: TradingModel = bincode::deserialize(&data)?;
            *self.model.write() = Some(model);
            self.metrics.lock().unwrap().model_loads += 1;
            info!("Model loaded from {}", self.config.model_path);
        }
        Ok(())
    }

    /// Get model prediction
    pub async fn predict(&self, features: &[f64]) -> Result<Vec<f64>, XaxError> {
        let model = self.model.read();
        if let Some(model) = model.as_ref() {
            let prediction = model.predict(features);
            self.metrics.lock().unwrap().predictions_made += 1;
            Ok(prediction)
        } else {
            Ok(vec![0.33, 0.33, 0.34]) // Default uniform
        }
    }

    /// Get action from prediction
    pub async fn get_action(&self, features: &[f64], epsilon: f64) -> Result<ActionVector, XaxError> {
        let prediction = self.predict(features).await?;

        let mut rng = rand::rng();
        let action_type = if rng.random::<f64>() < epsilon {
            // Explore
            match rng.random_range(0..3) {
                0 => ActionType::Buy,
                1 => ActionType::Sell,
                _ => ActionType::Hold,
            }
        } else {
            // Exploit
            let best_idx = prediction.iter()
                .enumerate()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                .map(|(i, _)| i)
                .unwrap_or(2);

            match best_idx {
                0 => ActionType::Buy,
                1 => ActionType::Sell,
                _ => ActionType::Hold,
            }
        };

        Ok(ActionVector {
            action_type,
            parameters: vec![],
        })
    }

    /// Optimize strategy parameters
    pub async fn optimize_strategy(&mut self) -> Result<(), XaxError> {
        let mut optimizer = self.strategy_optimizer.write();

        // Evaluate current params
        let current_score = self.evaluate_strategy(&optimizer.current_params).await?;

        // Try mutations
        let mut best_params = optimizer.current_params.clone();
        let mut best_score = current_score;

        for _ in 0..10 {
            let mut mutated = optimizer.current_params.clone();
            mutated.mutate(0.1);
            let score = self.evaluate_strategy(&mutated).await?;

            if score > best_score {
                best_score = score;
                best_params = mutated;
            }
        }

        if best_score > current_score {
            let step = OptimizationStep {
                iteration: optimizer.optimization_history.len() as u32 + 1,
                params_before: optimizer.current_params.clone(),
                params_after: best_params.clone(),
                score_before: current_score,
                score_after: best_score,
                improvement: best_score - current_score,
                method: OptimizationMethod::EvolutionaryStrategy,
                timestamp: Utc::now(),
            };

            optimizer.optimization_history.push(step);
            optimizer.param_history.push(ParamSnapshot {
                params: best_params.clone(),
                score: best_score,
                timestamp: Utc::now(),
                iteration: optimizer.optimization_history.len() as u32,
            });

            optimizer.current_params = best_params;
            optimizer.best_params = Some(best_params.clone());
            optimizer.current_score = best_score;
            optimizer.best_score = best_score.max(optimizer.best_score);

            info!("Strategy optimized: score {:.4} -> {:.4}", current_score, best_score);
        }

        Ok(())
    }

    /// Evaluate strategy parameters
    async fn evaluate_strategy(&self, params: &StrategyParams) -> Result<f64, XaxError> {
        // Simulate or backtest with these parameters
        // For now, return a score based on recent performance
        let perf = self.performance_tracker.read();

        if perf.episode_rewards.is_empty() {
            return Ok(0.5);
        }

        let recent_rewards: Vec<f64> = perf.episode_rewards.iter().rev().take(50).cloned().collect();
        let avg_reward = recent_rewards.iter().sum::<f64>() / recent_rewards.len() as f64;
        let win_rate = perf.win_rates.last().copied().unwrap_or(0.5);
        let sharpe = perf.sharpe_ratios.last().copied().unwrap_or(0.0);
        let max_dd = perf.max_drawdowns.last().copied().unwrap_or(1.0);

        // Composite score
        let score = (avg_reward * 0.3) + (win_rate * 0.3) + (sharpe * 0.2) - (max_dd * 0.2);
        Ok(score.max(0.0).min(1.0))
    }

    /// Get model metrics
    pub async fn get_metrics(&self) -> LearnerMetrics {
        self.metrics.lock().unwrap().clone()
    }

    /// Get strategy parameters
    pub async fn get_strategy_params(&self) -> StrategyParams {
        self.strategy_optimizer.read().current_params.clone()
    }

    /// Update strategy parameters
    pub async fn update_strategy_params(&mut self, params: StrategyParams) -> Result<(), XaxError> {
        let mut optimizer = self.strategy_optimizer.write();
        optimizer.current_params = params;
        Ok(())
    }

    /// Shutdown the learner
    pub async fn shutdown(&mut self) -> Result<(), XaxError> {
        info!("Shutting down Learner Agent");
        self.state.status = AgentStatus::Stopping;

        // Save model
        self.save_model().await?;

        let _ = self.shutdown_sender.send(());
        self.state.status = AgentStatus::Stopped;
        Ok(())
    }
}

#[async_trait]
impl Agent for LearnerAgent {
    fn id(&self) -> AgentId {
        self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn agent_type(&self) -> AgentType {
        AgentType::Learner
    }

    async fn initialize(&mut self, context: &AgentContext) -> Result<(), XaxError> {
        self.initialize().await
    }

    async fn run(&mut self) -> Result<(), XaxError> {
        self.run().await
    }

    async fn decide(&self, context: &DecisionContext) -> Result<AgentDecision, XaxError> {
        Ok(AgentDecision {
            agent_id: self.id,
            decision_type: DecisionType::Hold,
            token_id: None,
            confidence: 0.5,
            reasoning: "Learning and optimizing".to_string(),
            parameters: HashMap::new(),
            timestamp: Utc::now(),
        })
    }

    async fn learn(&mut self, outcome: &LearningOutcome) -> Result<(), XaxError> {
        // Add to experience buffer
        let state = StateVector {
            features: vec![],
            feature_names: vec![],
        };
        let action = ActionVector {
            action_type: outcome.decision.decision_type.into(),
            parameters: vec![],
        };
        let next_state = StateVector {
            features: vec![],
            feature_names: vec![],
        };

        self.record_outcome(
            outcome.trade_id,
            state,
            action,
            outcome.pnl,
            next_state,
            true,
        ).await?;

        // Update performance tracker
        let mut perf = self.performance_tracker.write();
        perf.episode_rewards.push(outcome.pnl);
        perf.total_episodes += 1;

        if outcome.pnl > perf.best_episode_reward {
            perf.best_episode_reward = outcome.pnl;
        }

        let rewards: Vec<f64> = perf.episode_rewards.iter().rev().take(100).cloned().collect();
        if !rewards.is_empty() {
            perf.avg_episode_reward = rewards.iter().sum::<f64>() / rewards.len() as f64;
        }

        Ok(())
    }

    fn state(&self) -> AgentState {
        self.state.clone()
    }

    async fn shutdown(&mut self) -> Result<(), XaxError> {
        self.shutdown().await
    }
}

impl Default for ExperienceBuffer {
    fn default() -> Self {
        Self {
            experiences: Vec::new(),
            max_size: 100000,
            current_size: 0,
            priority_sum: 0.0,
            alpha: 0.6,
            beta: 0.4,
            epsilon: 1e-6,
        }
    }
}