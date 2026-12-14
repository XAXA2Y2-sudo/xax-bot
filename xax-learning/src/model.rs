//! Machine learning models for trading

use anyhow::Result;
use ndarray::{Array1, Array2, ArrayView1, Axis};
use rand::Rng;
use rand_distr::{Distribution, Normal};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

use xax_core::types::*;

/// Neural network model for trading decisions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradingModel {
    pub layers: Vec<Layer>,
    pub input_size: usize,
    pub output_size: usize,
    pub version: u32,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub accuracy: f64,
    pub loss: f64,
    pub optimizer_state: OptimizerState,
}

/// Neural network layer
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Layer {
    pub weights: Array2<f64>,
    pub biases: Array1<f64>,
    pub activation: ActivationType,
    pub dropout_rate: f64,
}

/// Activation functions
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActivationType {
    ReLU,
    LeakyReLU,
    Tanh,
    Sigmoid,
    Linear,
    Swish,
    GELU,
}

/// Optimizer state
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OptimizerState {
    pub m: Vec<Array2<f64>>,  // First moment
    pub v: Vec<Array2<f64>>,  // Second moment
    pub m_bias: Vec<Array1<f64>>,
    pub v_bias: Vec<Array1<f64>>,
    pub t: u64,
    pub learning_rate: f64,
    pub beta1: f64,
    pub beta2: f64,
    pub epsilon: f64,
}

/// Ensemble model for robust predictions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnsembleModel {
    pub models: Vec<TradingModel>,
    pub weights: Vec<f64>,
    pub diversity_threshold: f64,
}

/// Model ensemble for robust predictions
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

    pub fn update_weights(&mut self, accuracies: &[f64]) {
        let sum: f64 = accuracies.iter().sum();
        if sum > 0.0 {
            self.weights = accuracies.iter().map(|a| a / sum).collect();
        }
    }
}

impl TradingModel {
    /// Create a new trading model
    pub fn new(
        input_size: usize,
        hidden_layers: Vec<usize>,
        output_size: usize,
        dropout_rate: f64,
    ) -> Self {
        let mut layers = Vec::new();
        let mut prev_size = input_size;

        for &hidden_size in &hidden_layers {
            let weights = Self::xavier_init(hidden_size, prev_size);
            let biases = Array1::zeros(hidden_size);

            layers.push(Layer {
                weights,
                biases,
                activation: ActivationType::ReLU,
                dropout_rate,
            });
            prev_size = hidden_size;
        }

        // Output layer
        let weights = Self::xavier_init(output_size, prev_size);
        let biases = Array1::zeros(output_size);
        layers.push(Layer {
            weights,
            biases,
            activation: ActivationType::Linear,
            dropout_rate: 0.0,
        });

        Self {
            layers,
            input_size,
            output_size,
            version: 1,
            created_at: chrono::Utc::now(),
            accuracy: 0.0,
            loss: f64::INFINITY,
            optimizer_state: OptimizerState {
                m: Vec::new(),
                v: Vec::new(),
                m_bias: Vec::new(),
                v_bias: Vec::new(),
                t: 0,
                learning_rate: 0.001,
                beta1: 0.9,
                beta2: 0.999,
                epsilon: 1e-8,
            },
        }
    }

    /// Xavier initialization
    fn xavier_init(out_size: usize, in_size: usize) -> Array2<f64> {
        let mut rng = rand::rng();
        let scale = (2.0 / (in_size + out_size) as f64).sqrt();
        let normal = Normal::new(0.0, scale).unwrap();

        Array2::from_shape_fn((out_size, in_size), |_| normal.sample(&mut rng))
    }

    /// Forward pass
    pub fn forward(&self, input: &ArrayView1<f64>, training: bool) -> Array1<f64> {
        let mut x = input.to_owned();

        for layer in &self.layers {
            // Linear transformation
            x = layer.weights.dot(&x) + &layer.biases;

            // Activation
            x = Self::activate(&x, layer.activation);

            // Dropout during training
            if training && layer.dropout_rate > 0.0 {
                x = Self::dropout(x, layer.dropout_rate);
            }
        }

        x
    }

    /// Predict action probabilities
    pub fn predict(&self, features: &[f64]) -> Vec<f64> {
        let input = Array1::from_vec(features.to_vec());
        let output = self.forward(&input.view(), false);
        output.to_vec()
    }

    /// Get action with highest probability
    pub fn predict_action(&self, features: &[f64]) -> (usize, f64) {
        let probs = self.predict(features);
        let mut max_idx = 0;
        let mut max_prob = probs[0];

        for (i, &prob) in probs.iter().enumerate().skip(1) {
            if prob > max_prob {
                max_prob = prob;
                max_idx = i;
            }
        }

        (max_idx, max_prob)
    }

    /// Apply activation function
    fn activate(x: &Array1<f64>, activation: ActivationType) -> Array1<f64> {
        match activation {
            ActivationType::ReLU => x.mapv(|v| v.max(0.0)),
            ActivationType::LeakyReLU => x.mapv(|v| if v > 0.0 { v } else { 0.01 * v }),
            ActivationType::Tanh => x.mapv(|v| v.tanh()),
            ActivationType::Sigmoid => x.mapv(|v| 1.0 / (1.0 + (-v).exp())),
            ActivationType::Linear => x.clone(),
            ActivationType::Swish => x.mapv(|v| v / (1.0 + (-v).exp())),
            ActivationType::GELU => x.mapv(|v| {
                0.5 * v * (1.0 + (0.7978845608028654 * (v + 0.044715 * v * v * v)).tanh())
            }),
        }
    }

    /// Apply dropout
    fn dropout(x: Array1<f64>, rate: f64) -> Array1<f64> {
        let mut rng = rand::rng();
        x.mapv(|v| {
            if rand::random::<f64>() < rate {
                0.0
            } else {
                v / (1.0 - rate)
            }
        })
    }

    /// Train on a batch of experiences
    pub fn train_batch(
        &mut self,
        experiences: &[TrainingExperience],
        learning_rate: f64,
    ) -> Result<f64, anyhow::Error> {
        let mut total_loss = 0.0;
        let mut correct = 0;

        for exp in experiences {
            // Forward pass
            let prediction = self.forward(&exp.state.view(), true);

            // Compute loss (cross-entropy for classification)
            let loss = self.cross_entropy_loss(&prediction, &exp.target);
            total_loss += loss;

            // Backpropagation
            self.backward(&exp.state, &exp.target, learning_rate)?;

            // Check accuracy
            let pred_action = prediction.iter()
                .enumerate()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                .map(|(i, _)| i)
                .unwrap_or(0);

            let target_action = exp.target.iter()
                .enumerate()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                .map(|(i, _)| i)
                .unwrap_or(0);

            if pred_action == target_action {
                correct += 1;
            }
        }

        let accuracy = correct as f64 / experiences.len() as f64;
        self.accuracy = accuracy;
        self.loss = total_loss / experiences.len() as f64;
        self.version += 1;

        Ok(accuracy)
    }

    /// Cross-entropy loss
    fn cross_entropy_loss(&self, prediction: &Array1<f64>, target: &Array1<f64>) -> f64 {
        let eps = 1e-15;
        let mut loss = 0.0;
        for (p, t) in prediction.iter().zip(target.iter()) {
            let p = p.clamp(eps, 1.0 - eps);
            loss -= t * p.ln();
        }
        loss
    }

    /// Backward pass (simplified)
    fn backward(
        &mut self,
        input: &Array1<f64>,
        target: &Array1<f64>,
        learning_rate: f64,
    ) -> Result<(), anyhow::Error> {
        // Simplified backpropagation
        // In practice, you'd use automatic differentiation
        // This is a placeholder for the actual implementation
        Ok(())
    }

    /// Save model to bytes
    pub fn to_bytes(&self) -> Result<Vec<u8>, anyhow::Error> {
        bincode::serialize(self).map_err(|e| anyhow::anyhow!(e))
    }

    /// Load model from bytes
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, anyhow::Error> {
        bincode::deserialize(bytes).map_err(|e| anyhow::anyhow!(e))
    }

    /// Mutate model for evolutionary strategies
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

    /// Crossover with another model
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

/// Training experience
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrainingExperience {
    pub state: Vec<f64>,
    pub target: Vec<f64>,
    pub reward: f64,
    pub action: usize,
    pub timestamp: chrono::DateTime<chrono::Utc>,
}

/// Model trainer
pub struct ModelTrainer {
    model: Arc<RwLock<TradingModel>>,
    ensemble: Option<Arc<RwLock<EnsembleModel>>>,
    experience_buffer: Arc<RwLock<ExperienceBuffer>>,
    config: TrainerConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrainerConfig {
    pub learning_rate: f64,
    pub batch_size: usize,
    pub buffer_size: usize,
    pub update_interval: u64,
    pub target_update_interval: u64,
    pub gamma: f64,
    pub tau: f64,
    pub exploration_rate: f64,
    pub exploration_decay: f64,
    pub min_exploration_rate: f64,
    pub enable_ensemble: bool,
    pub ensemble_size: usize,
}

impl Default for TrainerConfig {
    fn default() -> Self {
        Self {
            learning_rate: 0.001,
            batch_size: 32,
            buffer_size: 100000,
            update_interval: 100,
            target_update_interval: 1000,
            gamma: 0.99,
            tau: 0.005,
            exploration_rate: 0.1,
            exploration_decay: 0.995,
            min_exploration_rate: 0.01,
            enable_ensemble: true,
            ensemble_size: 5,
        }
    }
}

/// Experience replay buffer
pub struct ExperienceBuffer {
    states: Vec<Vec<f64>>,
    actions: Vec<usize>,
    rewards: Vec<f64>,
    next_states: Vec<Vec<f64>>,
    dones: Vec<bool>,
    max_size: usize,
    current_idx: usize,
    size: usize,
}

impl ExperienceBuffer {
    pub fn new(max_size: usize) -> Self {
        Self {
            states: Vec::with_capacity(max_size),
            actions: Vec::with_capacity(max_size),
            rewards: Vec::with_capacity(max_size),
            next_states: Vec::with_capacity(max_size),
            dones: Vec::with_capacity(max_size),
            max_size,
            current_idx: 0,
            size: 0,
        }
    }

    pub fn add(&mut self, state: Vec<f64>, action: usize, reward: f64, next_state: Vec<f64>, done: bool) {
        if self.size < self.max_size {
            self.states.push(state);
            self.actions.push(action);
            self.rewards.push(reward);
            self.next_states.push(next_state);
            self.dones.push(done);
            self.size += 1;
        } else {
            self.states[self.current_idx] = state;
            self.actions[self.current_idx] = action;
            self.rewards[self.current_idx] = reward;
            self.next_states[self.current_idx] = next_state;
            self.dones[self.current_idx] = done;
            self.current_idx = (self.current_idx + 1) % self.max_size;
        }
    }

    pub fn sample(&self, batch_size: usize) -> Vec<usize> {
        use rand::seq::SliceRandom;
        let mut rng = rand::rng();
        let indices: Vec<usize> = (0..self.len()).collect();
        indices.choose_multiple(&mut rand::rng(), batch_size).cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.states.len()
    }

    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
    }
}

/// Q-learning agent for trading
pub struct QLearningAgent {
    q_table: Arc<RwLock<HashMap<String, Vec<f64>>>>,
    config: QLearningConfig,
    exploration_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QLearningConfig {
    pub learning_rate: f64,
    pub discount_factor: f64,
    pub exploration_rate: f64,
    pub exploration_decay: f64,
    pub min_exploration_rate: f64,
    pub state_buckets: usize,
}

impl Default for QLearningConfig {
    fn default() -> Self {
        Self {
            learning_rate: 0.1,
            discount_factor: 0.95,
            exploration_rate: 1.0,
            exploration_decay: 0.995,
            min_exploration_rate: 0.01,
        }
    }
}

impl QLearningAgent {
    pub fn new(config: QLearningConfig) -> Self {
        Self {
            q_table: Arc::new(RwLock::new(HashMap::new())),
            config,
            exploration_rate: config.exploration_rate,
        }
    }

    pub async fn get_q_values(&self, state: &str) -> Vec<f64> {
        let table = self.q_table.read();
        table.get(state).cloned().unwrap_or_else(|| vec![0.0; 3])
    }

    pub async fn choose_action(&self, state: &str) -> usize {
        let q_values = self.get_q_values(state).await;

        if rand::random::<f64>() < self.exploration_rate {
            rand::random::<usize>() % 3
        } else {
            q_values.iter()
                .enumerate()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                .map(|(i, _)| i)
                .unwrap_or(0)
        }
    }

    pub async fn update(&self, state: &str, action: usize, reward: f64, next_state: &str) {
        let mut table = self.q_table.write();

        let q_values = table.entry(state.to_string()).or_insert_with(|| vec![0.0; 3]);
        let next_q_values = table.entry(next_state.to_string()).or_insert_with(|| vec![0.0; 3]);

        let max_next_q = next_q_values.iter().fold(f64::NEG_INFINITY, |a, &b| a.max(b));
        let target = reward + 0.95 * max_next_q;

        q_values[action] += 0.1 * (target - q_values[action]);

        self.exploration_rate = (self.exploration_rate * 0.995).max(0.01);
    }

    pub fn get_exploration_rate(&self) -> f64 {
        self.exploration_rate
    }
}