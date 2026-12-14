//! Cluster analysis and trading signal generation

use anyhow::Result;
use dashmap::DashMap;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc};
use tokio::time::{interval, timeout};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use xax_core::types::*;
use xax_core::constants::*;
use xax_cluster::detector::*;

/// Cluster analyzer for generating trading signals from clusters
pub struct ClusterAnalyzer {
    id: AgentId,
    name: String,
    config: AnalyzerConfig,
    state: AgentState,
    detector: Arc<ClusterDetector>,
    signals: Arc<DashMap<Uuid, TradingSignal>>,
    signal_history: Arc<RwLock<Vec<SignalRecord>>>,
    cluster_performance: Arc<RwLock<HashMap<Uuid, ClusterPerformance>>>,
    shutdown_sender: broadcast::Sender<()>,
    config: AnalyzerConfig,
    metrics: Arc<AnalyzerMetrics>,
    rng: rand::rngs::SmallRng,
}

/// Analyzer configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyzerConfig {
    pub enabled: bool,
    pub signal_generation_interval_secs: u64,
    pub min_cluster_strength_for_signal: f64,
    pub min_tokens_in_cluster: usize,
    pub signal_confidence_threshold: f64,
    pub max_signals_per_cluster: usize,
    pub signal_expiry_secs: u64,
    pub enable_momentum_signals: bool,
    pub enable_reversal_signals: bool,
    pub enable_breakout_signals: bool,
    pub momentum_lookback_hours: u64,
    pub reversal_rsi_threshold: f64,
    pub breakout_volume_multiplier: f64,
}

impl Default for AnalyzerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            signal_generation_interval_secs: 60,
            min_cluster_strength_for_signal: 0.6,
            min_tokens_in_cluster: 3,
            signal_confidence_threshold: 0.7,
            max_signals_per_cluster: 3,
            signal_expiry_secs: 3600,
            enable_momentum_signals: true,
            enable_reversal_signals: true,
            enable_breakout_signals: true,
            momentum_lookback_hours: 4,
            reversal_rsi_threshold: 30.0,
            breakout_volume_multiplier: 2.0,
        }
    }
}

/// Analyzer metrics
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct AnalyzerMetrics {
    pub signals_generated: u64,
    pub signals_executed: u64,
    pub signals_expired: u64,
    pub signals_by_type: HashMap<String, u64>,
    pub avg_signal_confidence: f64,
    pub signal_accuracy: f64,
    pub profitable_signals: u64,
    pub losing_signals: u64,
}

/// Trading signal
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradingSignal {
    pub signal_id: Uuid,
    pub cluster_id: Uuid,
    pub cluster_name: String,
    pub signal_type: SignalType,
    pub direction: TradeDirection,
    pub token: TokenId,
    pub entry_price: f64,
    pub target_price: f64,
    pub stop_loss: f64,
    pub confidence: f64,
    pub strength: f64,
    pub reasoning: String,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub status: SignalStatus,
    pub metadata: serde_json::Value,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SignalType {
    Momentum,
    Reversal,
    Breakout,
    ClusterFormation,
    ClusterDissolution,
    CrossClusterArbitrage,
    NarrativeShift,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SignalStatus {
    Active,
    Executed,
    Expired,
    Cancelled,
    Failed,
}

/// Signal record for history
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignalRecord {
    pub signal: TradingSignal,
    pub executed_at: Option<DateTime<Utc>>,
    pub execution_price: Option<f64>,
    pub exit_price: Option<f64>,
    pub pnl: Option<f64>,
    pub outcome: Option<SignalOutcome>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SignalOutcome {
    Profit,
    Loss,
    Breakeven,
    Expired,
    Cancelled,
}

/// Cluster performance tracking
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ClusterPerformance {
    pub cluster_id: Uuid,
    pub total_signals: u64,
    pub executed_signals: u64,
    pub profitable_signals: u64,
    pub total_pnl: f64,
    pub avg_return: f64,
    pub win_rate: f64,
    pub best_signal_pnl: f64,
    pub worst_signal_pnl: f64,
    pub avg_confidence: f64,
    pub signal_accuracy: f64,
}

impl ClusterAnalyzer {
    /// Create a new cluster analyzer
    pub fn new(detector: Arc<ClusterDetector>, config: AnalyzerConfig) -> Self {
        let id = Uuid::new_v4();
        let (shutdown_sender, _) = broadcast::channel(1);

        Self {
            id: Uuid::new_v4(),
            name: "X2Y2-ClusterAnalyzer".to_string(),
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
            detector,
            signals: Arc::new(DashMap::new()),
            signal_history: Arc::new(RwLock::new(Vec::new())),
            cluster_performance: Arc::new(RwLock::new(HashMap::new())),
            shutdown_sender,
            config: AnalyzerConfig::default(),
            metrics: Arc::new(AnalyzerMetrics::default()),
            rng: rand::rngs::SmallRng::from_entropy(),
        }
    }

    /// Initialize the analyzer
    pub async fn initialize(&mut self) -> Result<(), anyhow::Error> {
        info!("Initializing Cluster Analyzer: {}", self.name);
        self.state.status = AgentStatus::Running;
        info!("Cluster Analyzer initialized: {}", self.id);
        Ok(())
    }

    /// Main analyzer loop
    pub async fn run(&mut self) -> Result<(), anyhow::Error> {
        info!("Starting Cluster Analyzer main loop");

        let mut signal_interval = interval(Duration::from_secs(self.config.signal_generation_interval_secs));
        let mut expiry_interval = interval(Duration::from_secs(60)); // Check expiries every minute

        loop {
            tokio::select! {
                _ = signal_interval.tick() => {
                    if self.config.enabled {
                        if let Err(e) = self.generate_signals().await {
                            error!("Signal generation error: {}", e);
                        }
                    }
                }
                _ = expiry_interval.tick() => {
                    self.expire_old_signals().await;
                }
            }
        }
    }

    /// Generate trading signals from clusters
    async fn generate_signals(&mut self) -> Result<(), anyhow::Error> {
        let clusters = self.detector.get_active_clusters(self.config.min_cluster_strength_for_signal);

        for cluster in clusters {
            if cluster.tokens.len() < self.config.min_tokens_in_cluster {
                continue;
            }

            // Generate different types of signals
            if self.config.enable_momentum_signals {
                if let Some(signal) = self.generate_momentum_signal(&cluster).await? {
                    self.add_signal(signal).await?;
                }
            }

            if self.config.enable_reversal_signals {
                if let Some(signal) = self.generate_reversal_signal(&cluster).await? {
                    self.add_signal(signal).await?;
                }
            }

            if self.config.enable_breakout_signals {
                if let Some(signal) = self.generate_breakout_signal(&cluster).await? {
                    self.add_signal(signal).await?;
                }
            }

            // Cluster formation signal
            if let Some(signal) = self.generate_formation_signal(&cluster).await? {
                self.add_signal(signal).await?;
            }
        }

        self.metrics.signals_generated += 1;
        Ok(())
    }

    /// Generate momentum signal
    async fn generate_momentum_signal(&self, cluster: &Cluster) -> Result<Option<TradingSignal>, anyhow::Error> {
        // Check if cluster has strong upward momentum
        let momentum_score = self.calculate_momentum_score(cluster).await?;

        if momentum_score > 0.7 {
            // Select best token in cluster
            let best_token = self.select_best_token(&cluster).await?;

            let signal = TradingSignal {
                signal_id: Uuid::new_v4(),
                cluster_id: cluster.cluster_id,
                cluster_name: cluster.name.clone(),
                signal_type: SignalType::Momentum,
                direction: TradeDirection::Buy,
                token: best_token.clone(),
                entry_price: 0.0, // Would be filled at execution
                target_price: 0.0,
                stop_loss: 0.0,
                confidence: momentum_score,
                strength: cluster.strength,
                reasoning: format!("Strong momentum in {} cluster", cluster.name),
                created_at: Utc::now(),
                expires_at: Utc::now() + chrono::Duration::seconds(self.config.signal_expiry_secs as i64),
                status: SignalStatus::Active,
                metadata: serde_json::json!({
                    "momentum_score": momentum_score,
                    "cluster_strength": cluster.strength,
                }),
            };

            Ok(Some(signal))
        } else {
            Ok(None)
        }
    }

    /// Generate reversal signal
    async fn generate_reversal_signal(&self, cluster: &Cluster) -> Result<Option<TradingSignal>, anyhow::Error> {
        // Check for oversold conditions in cluster
        let reversal_score = self.calculate_reversal_score(cluster).await?;

        if reversal_score > 0.7 {
            let best_token = self.select_best_token(&cluster).await?;

            let signal = TradingSignal {
                signal_id: Uuid::new_v4(),
                cluster_id: cluster.cluster_id,
                cluster_name: cluster.name.clone(),
                signal_type: SignalType::Reversal,
                direction: TradeDirection::Buy,
                token: best_token.clone(),
                entry_price: 0.0,
                target_price: 0.0,
                stop_loss: 0.0,
                confidence: reversal_score,
                strength: cluster.strength,
                reasoning: format!("Reversal opportunity in {} cluster", cluster.name),
                created_at: Utc::now(),
                expires_at: Utc::now() + chrono::Duration::seconds(self.config.signal_expiry_secs as i64),
                status: SignalStatus::Active,
                metadata: serde_json::json!({
                    "reversal_score": reversal_score,
                    "cluster_strength": cluster.strength,
                }),
            };

            Ok(Some(signal))
        } else {
            Ok(None)
        }
    }

    /// Generate breakout signal
    async fn generate_breakout_signal(&self, cluster: &Cluster) -> Result<Option<TradingSignal>, anyhow::Error> {
        // Check for volume breakout
        let breakout_score = self.calculate_breakout_score(cluster).await?;

        if breakout_score > 0.7 {
            let best_token = self.select_best_token(&cluster).await?;

            let signal = TradingSignal {
                signal_id: Uuid::new_v4(),
                cluster_id: cluster.cluster_id,
                cluster_name: cluster.name.clone(),
                signal_type: SignalType::Breakout,
                direction: TradeDirection::Buy,
                token: best_token.clone(),
                entry_price: 0.0,
                target_price: 0.0,
                stop_loss: 0.0,
                confidence: breakout_score,
                strength: cluster.strength,
                reasoning: format!("Volume breakout in {} cluster", cluster.name),
                created_at: Utc::now(),
                expires_at: Utc::now() + chrono::Duration::seconds(self.config.signal_expiry_secs as i64),
                status: SignalStatus::Active,
                metadata: serde_json::json!({
                    "breakout_score": breakout_score,
                    "cluster_strength": cluster.strength,
                }),
            };

            Ok(Some(signal))
        } else {
            Ok(None)
        }
    }

    /// Generate cluster formation signal
    async fn generate_formation_signal(&self, cluster: &Cluster) -> Result<Option<TradingSignal>, anyhow::Error> {
        // Signal on new cluster formation
        let age_hours = (Utc::now() - cluster.formed_at).num_hours();

        if age_hours <= 1 && cluster.strength > 0.7 {
            let best_token = self.select_best_token(&cluster).await?;

            let signal = TradingSignal {
                signal_id: Uuid::new_v4(),
                cluster_id: cluster.cluster_id,
                cluster_name: cluster.name.clone(),
                signal_type: SignalType::ClusterFormation,
                direction: TradeDirection::Buy,
                token: best_token.clone(),
                entry_price: 0.0,
                target_price: 0.0,
                stop_loss: 0.0,
                confidence: cluster.strength,
                strength: cluster.strength,
                reasoning: format!("New cluster formed: {}", cluster.name),
                created_at: Utc::now(),
                expires_at: Utc::now() + chrono::Duration::seconds(self.config.signal_expiry_secs as i64),
                status: SignalStatus::Active,
                metadata: serde_json::json!({
                    "cluster_age_hours": age_hours,
                    "cluster_strength": cluster.strength,
                }),
            };

            Ok(Some(signal))
        } else {
            Ok(None)
        }
    }

    /// Calculate momentum score for cluster
    async fn calculate_momentum_score(&self, cluster: &Cluster) -> Result<f64, anyhow::Error> {
        // Simplified momentum calculation
        let token_count = cluster.tokens.len() as f64;
        let strength = cluster.strength;

        // Base momentum from cluster strength and token count
        let momentum = (strength * 0.6 + (token_count / 10.0).min(1.0) * 0.4).min(1.0);

        Ok(momentum)
    }

    /// Calculate reversal score
    async fn calculate_reversal_score(&self, cluster: &Cluster) -> Result<f64, anyhow::Error> {
        // Simplified reversal score based on cluster weakening
        let age_hours = (Utc::now() - cluster.formed_at).num_hours() as f64;
        let strength = cluster.strength;

        // Older clusters with declining strength might be reversal candidates
        let reversal = (1.0 - strength) * 0.5 + (age_hours / 24.0).min(1.0) * 0.5;

        Ok(reversal.min(1.0))
    }

    /// Calculate breakout score
    async fn calculate_breakout_score(&self, cluster: &Cluster) -> Result<f64, anyhow::Error> {
        // Simplified breakout score
        let token_count = cluster.tokens.len() as f64;
        let strength = cluster.strength;

        let breakout = (token_count / 10.0).min(1.0) * 0.5 + strength * 0.5;

        Ok(breakout.min(1.0))
    }

    /// Select best token from cluster
    async fn select_best_token(&self, cluster: &Cluster) -> Result<TokenId, anyhow::Error> {
        // For now, return first token
        // In production, would analyze each token's metrics
        cluster.tokens.first().cloned()
            .ok_or_else(|| anyhow::anyhow!("No tokens in cluster"))
    }

    /// Add signal to active signals
    async fn add_signal(&self, signal: TradingSignal) -> Result<(), anyhow::Error> {
        self.signals.insert(signal.signal_id, signal.clone());
        self.metrics.signals_generated += 1;
        self.metrics.signals_by_type
            .entry(format!("{:?}", signal.signal_type))
            .and_modify(|c| *c += 1)
            .or_insert(1);

        // Add to history
        let record = SignalRecord {
            signal: signal.clone(),
            executed_at: None,
            execution_price: None,
            exit_price: None,
            pnl: None,
            outcome: None,
        };
        self.signal_history.write().push(record);

        info!("Generated signal: {:?} for {}", signal.signal_type, signal.token.symbol);
        Ok(())
    }

    /// Expire old signals
    async fn expire_old_signals(&self) {
        let now = Utc::now();
        let mut expired = Vec::new();

        for entry in self.signals.iter() {
            if entry.value().expires_at < now {
                expired.push(entry.key().clone());
            }
        }

        for id in expired {
            if let Some((_, signal)) = self.signals.remove(&id) {
                signal.status = SignalStatus::Expired;
                self.metrics.signals_expired += 1;

                // Add to history
                let record = SignalRecord {
                    signal: signal.clone(),
                    executed_at: None,
                    execution_price: None,
                    exit_price: None,
                    pnl: None,
                    outcome: Some(SignalOutcome::Expired),
                };
                self.signal_history.write().push(record);
            }
        }
    }

    /// Execute a signal
    pub async fn execute_signal(&self, signal_id: Uuid) -> Result<(), anyhow::Error> {
        if let Some(mut signal) = self.signals.get_mut(&signal_id) {
            signal.status = SignalStatus::Executed;
            self.metrics.signals_executed += 1;
        }
        Ok(())
    }

    /// Cancel a signal
    pub async fn cancel_signal(&self, signal_id: Uuid) -> Result<(), anyhow::Error> {
        if let Some(mut signal) = self.signals.get_mut(&signal_id) {
            signal.status = SignalStatus::Cancelled;
            self.metrics.signals_expired += 1;
        }
        Ok(())
    }

    /// Record signal outcome
    pub async fn record_outcome(
        &self,
        signal_id: Uuid,
        execution_price: f64,
        exit_price: f64,
        pnl: f64,
    ) -> Result<(), anyhow::Error> {
        if let Some(mut signal) = self.signals.get_mut(&signal_id) {
            signal.status = SignalStatus::Executed;

            let outcome = if pnl > 0.0 { SignalOutcome::Profit }
            else if pnl < 0.0 { SignalOutcome::Loss }
            else { SignalOutcome::Breakeven };

            let record = SignalRecord {
                signal: signal.clone(),
                executed_at: Some(Utc::now()),
                execution_price: Some(execution_price),
                exit_price: Some(exit_price),
                pnl: Some(pnl),
                outcome: Some(outcome),
            };

            self.signal_history.write().push(record);

            // Update metrics
            self.metrics.signals_executed += 1;
            if pnl > 0.0 {
                self.metrics.profitable_signals += 1;
            } else {
                self.metrics.losing_signals += 1;
            }
        }
        Ok(())
    }

    /// Get active signals
    pub fn get_active_signals(&self) -> Vec<TradingSignal> {
        self.signals.iter()
            .filter(|e| e.value().status == SignalStatus::Active)
            .map(|e| e.value().clone())
            .collect()
    }

    /// Get signals for cluster
    pub fn get_signals_for_cluster(&self, cluster_id: &Uuid) -> Vec<TradingSignal> {
        self.signals.iter()
            .filter(|e| e.value().cluster_id == *cluster_id)
            .map(|e| e.value().clone())
            .collect()
    }

    /// Get signal history
    pub fn get_signal_history(&self, limit: usize) -> Vec<SignalRecord> {
        self.signal_history.read().iter()
            .rev()
            .take(limit)
            .cloned()
            .collect()
    }

    /// Get metrics
    pub async fn get_metrics(&self) -> AnalyzerMetrics {
        self.metrics.clone()
    }

    /// Get cluster performance
    pub async fn get_cluster_performance(&self, cluster_id: &Uuid) -> Option<ClusterPerformance> {
        self.cluster_performance.read().get(cluster_id).cloned()
    }

    /// Update cluster performance
    pub async fn update_cluster_performance(&self, cluster_id: Uuid, pnl: f64, success: bool) {
        let mut perf = self.cluster_performance.write();
        let entry = perf.entry(cluster_id).or_default();
        perf.cluster_id = cluster_id;
        perf.total_signals += 1;
        if success {
            perf.profitable_signals += 1;
            perf.winning_trades += 1;
        }
        perf.total_pnl += 1.0; // Simplified
    }

    /// Shutdown the analyzer
    pub async fn shutdown(&mut self) -> Result<(), anyhow::Error> {
        info!("Shutting down Cluster Analyzer");
        self.state.status = AgentStatus::Stopping;
        let _ = self.shutdown_sender.send(());
        self.state.status = AgentStatus::Stopped;
        Ok(())
    }
}

impl xax_core::traits::Agent for ClusterAnalyzer {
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
            reasoning: "Analyzing clusters".to_string(),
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