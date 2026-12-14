//! Cluster Agent - Narrative/Cluster detection and trading

use async_trait::async_trait;
use dashmap::DashMap;
use parking_lot::RwLock;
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

/// Cluster agent for narrative detection and cluster-based trading
pub struct ClusterAgent {
    id: AgentId,
    name: String,
    config: ClusterConfig,
    state: AgentState,
    clusters: Arc<DashMap<Uuid, Cluster>>,
    token_clusters: Arc<DashMap<TokenId, Vec<Uuid>>>,
    cluster_memory: Arc<ClusterMemoryStore>,
    market_data: Arc<RwLock<HashMap<TokenId, MarketSnapshot>>>,
    shutdown_sender: broadcast::Sender<()>,
    config: ClusterAgentConfig,
    metrics: Arc<ClusterMetrics>,
    rng: rand::rngs::SmallRng,
}

/// Cluster agent configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterAgentConfig {
    pub enabled: bool,
    pub scan_interval_secs: u64,
    pub min_cluster_strength: f64,
    pub min_tokens_per_cluster: usize,
    pub max_cluster_age_hours: u64,
    pub similarity_threshold: f64,
    pub keywords: Vec<String>,
    pub blacklist: Vec<String>,
    pub min_cluster_size: usize,
    pub max_cluster_age_secs: u64,
    pub strength_decay_per_hour: f64,
    pub min_tokens_for_cluster: usize,
    pub enable_cross_cluster_arbitrage: bool,
}

impl Default for ClusterAgentConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            scan_interval_secs: 300,
            min_cluster_strength: 0.6,
            min_tokens_per_cluster: 3,
            max_cluster_age_hours: 48,
            similarity_threshold: 0.7,
            keywords: vec![
                "ai", "gpt", "llm", "agent", "bot", "meme", "pepe", "doge", "shib",
                "moon", "gem", "alpha", "beta", "gamma", "delta", "omega",
                "sol", "eth", "btc", "defi", "nft", "game", "meta", "web3",
            ],
            blacklist: vec!["scam", "rug", "honeypot", "fake", "honeypot"],
            min_cluster_size: 3,
            max_cluster_age_secs: 48 * 3600,
            strength_decay_per_hour: 0.02,
            min_tokens_for_cluster: 3,
            enable_cross_cluster_arbitrage: true,
        }
    }
}

/// Cluster metrics
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ClusterMetrics {
    pub clusters_detected: u64,
    pub clusters_active: u64,
    pub tokens_analyzed: u64,
    pub clusters_by_strength: HashMap<String, u64>,
    pub cross_cluster_opportunities: u64,
    pub narratives_detected: u64,
}

/// Cluster memory store
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ClusterMemoryStore {
    pub clusters: HashMap<Uuid, ClusterMemory>,
    pub token_to_clusters: HashMap<TokenId, Vec<Uuid>>,
    pub narrative_history: Vec<NarrativeEvent>,
    pub cluster_performance: HashMap<Uuid, ClusterPerformance>,
    pub last_updated: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ClusterMemory {
    pub cluster_id: Uuid,
    pub name: String,
    pub total_tokens: u64,
    pub total_trades: u64,
    pub winning_trades: u64,
    pub total_pnl: f64,
    pub avg_return: f64,
    pub best_token: Option<TokenId>,
    pub worst_token: Option<TokenId>,
    pub avg_hold_time: u64,
    pub strength_history: Vec<(DateTime<Utc>, f64)>,
    pub narrative_keywords: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ClusterPerformance {
    pub cluster_id: Uuid,
    pub total_trades: u64,
    pub winning_trades: u64,
    pub total_pnl: f64,
    pub avg_return: f64,
    pub best_return: f64,
    pub worst_return: f64,
    pub sharpe_ratio: f64,
    pub max_drawdown_pct: f64,
    pub avg_hold_time_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NarrativeEvent {
    pub event_id: Uuid,
    pub cluster_id: Uuid,
    pub event_type: NarrativeEventType,
    pub description: String,
    pub strength_change: f64,
    pub token_count_change: i32,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NarrativeEventType {
    Formed,
    Strengthened,
    Weakened,
    Dissolved,
    Merged,
    Split,
    TokenAdded,
    TokenRemoved,
}

impl ClusterAgent {
    /// Create a new cluster agent
    pub fn new(config: ClusterAgentConfig) -> Self {
        let id = Uuid::new_v4();
        let (shutdown_sender, _) = broadcast::channel(1);

        Self {
            id: Uuid::new_v4(),
            name: "X2Y2-Cluster".to_string(),
            config: ClusterConfig::default(),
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
            clusters: Arc::new(DashMap::new()),
            token_clusters: Arc::new(DashMap::new()),
            cluster_memory: Arc::new(ClusterMemoryStore::default()),
            market_data: Arc::new(RwLock::new(HashMap::new())),
            shutdown_sender,
            config: ClusterAgentConfig::default(),
            metrics: Arc::new(ClusterMetrics::default()),
            rng: rand::rngs::SmallRng::from_entropy(),
        }
    }

    /// Initialize the agent
    pub async fn initialize(&mut self) -> Result<(), XaxError> {
        info!("Initializing Cluster Agent: {}", self.name);
        self.state.status = AgentStatus::Running;
        info!("Cluster Agent initialized: {}", self.id);
        Ok(())
    }

    /// Main agent loop
    pub async fn run(&mut self) -> Result<(), XaxError> {
        info!("Starting Cluster Agent main loop");

        let mut scan_interval = interval(Duration::from_secs(self.config.scan_interval_secs));
        let mut decay_interval = interval(Duration::from_secs(3600)); // 1 hour
        let mut cleanup_interval = interval(Duration::from_secs(3600)); // 1 hour

        loop {
            tokio::select! {
                _ = scan_interval.tick() => {
                    if self.config.enabled {
                        if let Err(e) = self.scan_and_detect().await {
                            error!("Cluster scan error: {}", e);
                        }
                    }
                }
                _ = decay_interval.tick() => {
                    self.decay_cluster_strengths().await;
                }
                _ = cleanup_interval.tick() => {
                    self.cleanup_old_clusters().await;
                }
            }
        }
    }

    /// Scan for new clusters
    async fn scan_and_detect(&mut self) -> Result<(), XaxError> {
        info!("Scanning for new clusters...");

        // Get all known tokens from market data
        let tokens: Vec<TokenId> = self.market_data.read().keys().cloned().collect();

        if tokens.len() < self.config.min_tokens_for_cluster {
            return Ok(());
        }

        // Analyze tokens for narrative similarity
        let clusters = self.detect_clusters(&tokens).await?;

        for cluster in clusters {
            self.add_or_update_cluster(cluster).await?;
        }

        self.metrics.clusters_detected += 1;
        self.metrics.clusters_active = self.clusters.len() as u64;

        Ok(())
    }

    /// Detect clusters from tokens using NLP similarity
    async fn detect_clusters(&self, tokens: &[TokenId]) -> Result<Vec<Cluster>, XaxError> {
        let mut clusters = Vec::new();
        let mut processed = std::collections::HashSet::new();

        for token in tokens {
            if processed.contains(token) {
                continue;
            }

            // Find similar tokens
            let mut cluster_tokens = vec![token.clone()];
            let token_name = token.symbol.to_lowercase();

            for other in tokens {
                if processed.contains(other) || other == token {
                    continue;
                }

                let similarity = self.calculate_similarity(&token_name, &other.symbol.to_lowercase());
                if similarity >= self.config.similarity_threshold {
                    cluster_tokens.push(other.clone());
                    processed.insert(other.clone());
                }
            }

            if cluster_tokens.len() >= self.config.min_tokens_per_cluster {
                // Check for narrative keywords
                let mut narrative_keywords = Vec::new();
                for token in &cluster_tokens {
                    for keyword in &self.config.keywords {
                        if token.symbol.to_lowercase().contains(keyword) ||
                           token.name.to_lowercase().contains(keyword) {
                            narrative_keywords.push(keyword.clone());
                        }
                    }
                }

                // Remove blacklisted
                narrative_keywords.retain(|k| !self.config.blacklist.contains(k));

                if !narrative_keywords.is_empty() || self.config.min_tokens_per_cluster <= cluster_tokens.len() {
                    let cluster = Cluster {
                        cluster_id: Uuid::new_v4(),
                        name: self.generate_cluster_name(&cluster_tokens, &narrative_keywords),
                        description: format!("Cluster with {} tokens", cluster_tokens.len()),
                        keywords: narrative_keywords,
                        tokens: cluster_tokens.clone(),
                        strength: self.calculate_cluster_strength(&cluster_tokens),
                        formed_at: Utc::now(),
                        last_updated: Utc::now(),
                        status: ClusterStatus::Active,
                    };

                    clusters.push(cluster);
                    processed.insert(token.clone());
                }
            }
        }

        Ok(clusters)
    }

    /// Calculate similarity between two token names
    fn calculate_similarity(&self, a: &str, b: &str) -> f64 {
        // Jaccard similarity on character n-grams
        let a_ngrams: std::collections::HashSet<String> = a.chars()
            .collect::<Vec<_>>()
            .windows(2)
            .map(|w| w.iter().collect::<String>())
            .collect();

        let b_ngrams: std::collections::HashSet<String> = b.chars()
            .collect::<Vec<_>>()
            .windows(2)
            .map(|w| w.iter().collect::<String>())
            .collect();

        let intersection = a_ngrams.intersection(&b_ngrams).count();
        let union = a_ngrams.union(&b_ngrams).count();

        if union == 0 {
            0.0
        } else {
            intersection as f64 / union as f64
        }
    }

    /// Generate cluster name from tokens and keywords
    fn generate_cluster_name(&self, tokens: &[TokenId], keywords: &[String]) -> String {
        if !keywords.is_empty() {
            format!("{} Cluster", keywords[0].to_uppercase())
        } else if !tokens.is_empty() {
            format!("{} Cluster", tokens[0].symbol.to_uppercase())
        } else {
            "Unknown Cluster".to_string()
        }
    }

    /// Calculate cluster strength
    fn calculate_cluster_strength(&self, tokens: &[TokenId]) -> f64 {
        // Base strength from token count
        let count_strength = (tokens.len() as f64 / 10.0).min(1.0) * 0.3;

        // Strength from keyword overlap
        let keyword_strength = 0.4; // Placeholder

        // Strength from price correlation (placeholder)
        let correlation_strength = 0.3;

        (count_strength + keyword_strength + correlation_strength).min(1.0)
    }

    /// Add or update cluster
    async fn add_or_update_cluster(&mut self, cluster: Cluster) -> Result<(), XaxError> {
        let cluster_id = cluster.cluster_id;

        // Check if cluster already exists
        if let Some(existing) = self.clusters.get(&cluster_id) {
            // Update existing cluster
            let mut existing_mut = existing.clone();
            existing_mut.tokens = cluster.tokens;
            existing_mut.strength = cluster.strength;
            existing_mut.last_updated = Utc::now();
            existing_mut.keywords = cluster.keywords;
            *existing_mut = existing_mut;
        } else {
            // New cluster
            self.metrics.clusters_detected += 1;

            // Update token -> cluster mapping
            for token in &cluster.tokens {
                self.token_clusters
                    .entry(token.clone())
                    .or_default()
                    .push(cluster.cluster_id);
            }

            // Store in memory
            let memory = ClusterMemory {
                cluster_id: cluster.cluster_id,
                name: cluster.name.clone(),
                total_tokens: cluster.tokens.len() as u64,
                narrative_keywords: cluster.keywords.clone(),
                ..Default::default()
            };
            self.cluster_memory.clusters.insert(cluster.cluster_id, memory);
            self.cluster_memory.narrative_history.push(NarrativeEvent {
                event_id: Uuid::new_v4(),
                cluster_id: cluster.cluster_id,
                event_type: NarrativeEventType::Formed,
                description: format!("Cluster formed: {}", cluster.name),
                strength_change: cluster.strength,
                token_count_change: cluster.tokens.len() as i32,
                timestamp: Utc::now(),
            });

            self.clusters.insert(cluster.cluster_id, cluster);
        }

        Ok(())
    }

    /// Decay cluster strengths over time
    async fn decay_cluster_strengths(&self) {
        let decay = self.config.strength_decay_per_hour;
        let mut to_remove = Vec::new();

        for mut entry in self.clusters.iter_mut() {
            let cluster = entry.value_mut();
            cluster.strength = (cluster.strength - decay).max(0.0);

            if cluster.strength < 0.1 {
                to_remove.push(entry.key().clone());
            }
        }

        for id in to_remove {
            self.clusters.remove(&id);
        }
    }

    /// Cleanup old clusters
    async fn cleanup_old_clusters(&self) {
        let now = Utc::now();
        let max_age = Duration::from_secs(self.config.max_cluster_age_secs);
        let mut to_remove = Vec::new();

        for entry in self.clusters.iter() {
            let cluster = entry.value();
            if now.signed_duration_since(cluster.formed_at).to_std().unwrap_or(Duration::MAX) > max_age {
                to_remove.push(entry.key().clone());
            }
        }

        for id in to_remove {
            if let Some((_, cluster)) = self.clusters.remove(&id) {
                // Clean up token mappings
                for token in &cluster.tokens {
                    if let Some(mut entry) = self.token_clusters.get_mut(&token) {
                        entry.retain(|id| *id != cluster.cluster_id);
                    }
                }

                // Record dissolution
                self.cluster_memory.narrative_history.push(NarrativeEvent {
                    event_id: Uuid::new_v4(),
                    cluster_id: cluster.cluster_id,
                    event_type: NarrativeEventType::Dissolved,
                    description: format!("Cluster dissolved: {}", cluster.name),
                    strength_change: -cluster.strength,
                    token_count_change: -(cluster.tokens.len() as i32),
                    timestamp: Utc::now(),
                });
            }
        }
    }

    /// Get clusters for a token
    pub fn get_clusters_for_token(&self, token: &TokenId) -> Vec<Cluster> {
        self.token_clusters
            .get(token)
            .map(|ids| {
                ids.iter()
                    .filter_map(|id| self.clusters.get(id).map(|e| e.value().clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Get active clusters
    pub fn get_active_clusters(&self, min_strength: f64) -> Vec<Cluster> {
        self.clusters
            .iter()
            .filter(|e| e.value().strength >= min_strength)
            .map(|e| e.value().clone())
            .collect()
    }

    /// Get cluster by ID
    pub fn get_cluster(&self, cluster_id: &Uuid) -> Option<Cluster> {
        self.clusters.get(cluster_id).map(|e| e.value().clone())
    }

    /// Get cluster strength
    pub fn get_cluster_strength(&self, cluster_id: &Uuid) -> Option<f64> {
        self.clusters.get(cluster_id).map(|e| e.value().strength)
    }

    /// Shutdown the agent
    pub async fn shutdown(&mut self) -> Result<(), XaxError> {
        info!("Shutting down Cluster Agent");
        self.state.status = AgentStatus::Stopping;
        let _ = self.shutdown_sender.send(());
        self.state.status = AgentStatus::Stopped;
        Ok(())
    }
}

#[async_trait]
impl Agent for ClusterAgent {
    fn id(&self) -> AgentId {
        self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn agent_type(&self) -> AgentType {
        AgentType::ClusterTrader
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
            reasoning: "Monitoring clusters".to_string(),
            parameters: HashMap::new(),
            timestamp: Utc::now(),
        })
    }

    async fn learn(&mut self, outcome: &LearningOutcome) -> Result<(), XaxError> {
        Ok(())
    }

    fn state(&self) -> AgentState {
        self.state.clone()
    }

    async fn shutdown(&mut self) -> Result<(), XaxError> {
        self.shutdown().await
    }
}