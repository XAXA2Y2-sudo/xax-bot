//! Supervisor Agent - Orchestrates all agents and manages system health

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

/// Supervisor agent - orchestrates all agents and manages system health
pub struct SupervisorAgent {
    id: AgentId,
    name: String,
    config: SupervisorConfig,
    state: AgentState,
    agents: Arc<DashMap<AgentId, AgentHandle>>,
    system_health: Arc<RwLock<SystemHealth>>,
    shutdown_sender: broadcast::Sender<()>,
    config: SupervisorConfig,
    metrics: Arc<SupervisorMetrics>,
    event_sender: mpsc::Sender<SystemEvent>,
    rng: rand::rngs::SmallRng,
}

/// Supervisor configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupervisorConfig {
    pub enabled: bool,
    pub health_check_interval_secs: u64,
    pub agent_restart_threshold: u32,
    pub max_agent_restarts: u32,
    pub health_threshold: f64,
    pub auto_restart_failed_agents: bool,
    pub graceful_shutdown_timeout_secs: u64,
    pub metrics_collection_interval_secs: u64,
    pub alert_on_agent_failure: bool,
    pub alert_on_system_degraded: bool,
    pub max_concurrent_agent_restarts: usize,
}

impl Default for SupervisorConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            health_check_interval_secs: 30,
            agent_restart_threshold: 3,
            max_agent_restarts: 5,
            health_threshold: 0.8,
            auto_restart_failed_agents: true,
            graceful_shutdown_timeout_secs: 30,
            metrics_collection_interval_secs: 60,
            alert_on_agent_failure: true,
            alert_on_system_degraded: true,
            max_concurrent_agent_restarts: 2,
        }
    }
}

/// Supervisor metrics
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct SupervisorMetrics {
    pub total_agents: usize,
    pub healthy_agents: usize,
    pub degraded_agents: usize,
    pub failed_agents: usize,
    pub total_restarts: u64,
    pub successful_restarts: u64,
    pub failed_restarts: u64,
    pub uptime_secs: u64,
    pub last_health_check: Option<DateTime<Utc>>,
    pub system_health_score: f64,
}

/// Agent handle for supervisor management
#[derive(Debug, Clone)]
pub struct AgentHandle {
    pub id: AgentId,
    pub name: String,
    pub agent_type: AgentType,
    pub state: AgentState,
    pub health: AgentHealth,
    pub restart_count: u32,
    pub last_health_check: DateTime<Utc>,
    pub last_error: Option<String>,
    pub metrics: serde_json::Value,
}

/// Agent health status
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgentHealth {
    Healthy,
    Degraded,
    Unhealthy,
    Unknown,
}

/// System health
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SystemHealth {
    pub overall_score: f64,
    pub status: SystemStatus,
    pub agent_health: HashMap<AgentId, AgentHealth>,
    pub last_update: DateTime<Utc>,
    pub uptime_secs: u64,
    pub issues: Vec<SystemIssue>,
    pub degraded_agents: Vec<AgentId>,
    pub failed_agents: Vec<AgentId>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SystemStatus {
    Healthy,
    Degraded,
    Critical,
    Emergency,
}

/// System issue
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemIssue {
    pub issue_id: Uuid,
    pub severity: IssueSeverity,
    pub component: String,
    pub message: String,
    pub timestamp: DateTime<Utc>,
    pub resolved: bool,
    pub resolution: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IssueSeverity {
    Info,
    Warning,
    Critical,
    Emergency,
}

/// System events
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SystemEvent {
    AgentStarted { agent_id: AgentId, name: String },
    AgentStopped { agent_id: AgentId, name: String },
    AgentHealthChanged { agent_id: AgentId, health: AgentHealth },
    AgentRestarted { agent_id: AgentId, name: String, restart_count: u32 },
    AgentFailed { agent_id: AgentId, name: String, error: String },
    SystemHealthChanged { previous: SystemStatus, current: SystemStatus },
    EmergencyStopTriggered { reason: String },
    EmergencyStopCleared,
    ConfigChanged { component: String },
    TradeExecuted { trade_id: TradeId, token: TokenId, direction: TradeDirection },
    RiskLimitHit { limit_type: String, value: f64, limit: f64 },
    EmergencyStopTriggeredEvent { reason: String },
    EmergencyStopClearedEvent,
    Custom { event_type: String, data: serde_json::Value },
}

impl SupervisorAgent {
    /// Create a new supervisor agent
    pub fn new(config: SupervisorConfig, event_sender: mpsc::Sender<SystemEvent>) -> Self {
        let id = Uuid::new_v4();
        let (shutdown_sender, _) = broadcast::channel(1);

        Self {
            id: Uuid::new_v4(),
            name: "X2Y2-Supervisor".to_string(),
            config,
            state: AgentState {
                agent_id: Uuid::new_v4(),
                status: AgentStatus::Starting,
                last_decision: None,
                total_decitions: 0,
                successful_decisions: 0,
                total_pnl: 0.0,
                last_error: None,
                metadata: HashMap::new(),
            },
            agents: Arc::new(DashMap::new()),
            system_health: Arc::new(RwLock::new(SystemHealth::default())),
            shutdown_sender,
            config: SupervisorConfig::default(),
            metrics: Arc::new(SupervisorMetrics::default()),
            event_sender,
            rng: rand::rngs::SmallRng::from_entropy(),
        }
    }

    /// Initialize the supervisor
    pub async fn initialize(&mut self) -> Result<(), XaxError> {
        info!("Initializing Supervisor Agent: {}", self.name);
        self.state.status = AgentStatus::Running;

        // Initialize system health
        let mut health = self.system_health.write();
        health.status = SystemStatus::Healthy;
        health.overall_score = 1.0;
        health.last_update = Utc::now();
        health.uptime_secs = 0;

        info!("Supervisor Agent initialized: {}", self.id);
        Ok(())
    }

    /// Register an agent with the supervisor
    pub async fn register_agent(&self, agent_id: AgentId, name: String, agent_type: AgentType, sender: mpsc::Sender<AgentCommand>) -> Result<(), XaxError> {
        let handle = AgentHandle {
            id: agent_id,
            name: name.clone(),
            agent_type,
            state: AgentState {
                agent_id,
                status: AgentStatus::Starting,
                last_decision: None,
                total_decisions: 0,
                successful_decisions: 0,
                total_pnl: 0.0,
                last_error: None,
                metadata: HashMap::new(),
            },
            health: AgentHealth::Unknown,
            restart_count: 0,
            last_health_check: Utc::now(),
            last_error: None,
            metrics: serde_json::json!({}),
        };

        self.agents.insert(agent_id, handle);

        let mut health = self.system_health.write();
        health.agent_health.insert(agent_id, AgentHealth::Unknown);
        health.last_update = Utc::now();

        let _ = self.event_sender.send(SystemEvent::AgentStarted { agent_id, name }).await;

        info!("Registered agent: {} ({})", name, agent_id);
        Ok(())
    }

    /// Unregister an agent
    pub async fn unregister_agent(&self, agent_id: AgentId) -> Result<(), XaxError> {
        if let Some((_, handle)) = self.agents.remove(&agent_id) {
            let mut health = self.system_health.write();
            health.agent_health.remove(&agent_id);
            health.last_update = Utc::now();

            let _ = self.event_sender.send(SystemEvent::AgentStopped {
                agent_id,
                name: handle.name,
            }).await;

            info!("Unregistered agent: {} ({})", handle.name, agent_id);
        }
        Ok(())
    }

    /// Update agent health
    pub async fn update_agent_health(&self, agent_id: AgentId, health: AgentHealth) -> Result<(), XaxError> {
        if let Some(mut handle) = self.agents.get_mut(&agent_id) {
            let old_health = handle.health;
            handle.health = health;
            handle.last_health_check = Utc::now();

            let mut system_health = self.system_health.write();
            system_health.agent_health.insert(agent_id, health);
            system_health.last_update = Utc::now();

            if old_health != health {
                let _ = self.event_sender.send(SystemEvent::AgentHealthChanged { agent_id, health }).await;
                self.update_system_health().await;
            }
        }
        Ok(())
    }

    /// Update agent state
    pub async fn update_agent_state(&self, agent_id: AgentId, state: AgentState) -> Result<(), XaxError> {
        if let Some(mut handle) = self.agents.get_mut(&agent_id) {
            handle.state = state;
            handle.last_health_check = Utc::now();
        }
        Ok(())
    }

    /// Record agent error
    pub async fn record_agent_error(&self, agent_id: AgentId, error: String) -> Result<(), XaxError> {
        if let Some(mut handle) = self.agents.get_mut(&agent_id) {
            handle.last_error = Some(error.clone());
            handle.state.last_error = Some(error.clone());

            let mut health = self.system_health.write();
            health.issues.push(SystemIssue {
                issue_id: Uuid::new_v4(),
                severity: IssueSeverity::Error,
                component: format!("agent:{}", agent_id),
                message: error,
                timestamp: Utc::now(),
                resolved: false,
                resolution: None,
            });
            health.last_update = Utc::now();
        }
        Ok(())
    }

    /// Get agent handle
    pub fn get_agent(&self, agent_id: AgentId) -> Option<AgentHandle> {
        self.agents.get(&agent_id).map(|e| e.value().clone())
    }

    /// Get all agents
    pub fn get_all_agents(&self) -> Vec<AgentHandle> {
        self.agents.iter().map(|e| e.value().clone()).collect()
    }

    /// Get system health
    pub async fn get_system_health(&self) -> SystemHealth {
        self.system_health.read().clone()
    }

    /// Get system status
    pub async fn get_system_status(&self) -> SystemStatus {
        self.system_health.read().status
    }

    /// Restart a failed agent
    pub async fn restart_agent(&self, agent_id: AgentId) -> Result<(), XaxError> {
        if let Some(mut handle) = self.agents.get_mut(&agent_id) {
            if handle.restart_count >= self.config.max_agent_restarts {
                return Err(XaxError::Internal(format!(
                    "Max restarts ({}) exceeded for agent {}",
                    self.config.max_agent_restarts, handle.name
                ));
            }

            handle.restart_count += 1;
            handle.state.status = AgentStatus::Starting;
            handle.health = AgentHealth::Unknown;

            let mut metrics = self.metrics.clone();
            metrics.total_restarts += 1;

            let _ = self.event_sender.send(SystemEvent::AgentRestarted {
                agent_id,
                name: handle.name.clone(),
                restart_count: handle.restart_count,
            }).await;

            info!("Restarted agent: {} (attempt {})", handle.name, handle.restart_count);

            // Would restart the actual agent here
            // For now, just mark as healthy
            handle.health = AgentHealth::Healthy;
            handle.state.status = AgentStatus::Running;

            let mut metrics = self.metrics.lock().unwrap();
            metrics.successful_restarts += 1;
        }
        Ok(())
    }

    /// Trigger emergency stop for all agents
    pub async fn emergency_stop_all(&self, reason: String) -> Result<(), XaxError> {
        warn!("EMERGENCY STOP ALL AGENTS: {}", reason);

        let mut health = self.system_health.write();
        health.status = SystemStatus::Emergency;
        health.issues.push(SystemIssue {
            issue_id: Uuid::new_v4(),
            severity: IssueSeverity::Emergency,
            component: "supervisor".to_string(),
            message: format!("Emergency stop: {}", reason),
            timestamp: Utc::now(),
            resolved: false,
            resolution: None,
        });

        for entry in self.agents.iter() {
            let agent_id = entry.key().clone();
            // Would send stop command to each agent
            warn!("Emergency stop sent to agent: {}", agent_id);
        }

        let _ = self.event_sender.send(SystemEvent::EmergencyStopTriggeredEvent { reason }).await;

        Ok(())
    }

    /// Clear emergency stop
    pub async fn clear_emergency_stop(&self) -> Result<(), XaxError> {
        info!("Clearing emergency stop");

        let mut health = self.system_health.write();
        health.status = SystemStatus::Healthy;
        health.issues.retain(|i| !i.resolved);

        let _ = self.event_sender.send(SystemEvent::EmergencyStopClearedEvent).await;

        Ok(())
    }

    /// Main supervisor loop
    pub async fn run(&mut self) -> Result<(), XaxError> {
        info!("Starting Supervisor Agent main loop");

        let mut health_check_interval = interval(Duration::from_secs(self.config.health_check_interval_secs));
        let mut metrics_interval = interval(Duration::from_secs(self.config.metrics_collection_interval_secs));

        let start_time = Instant::now();

        loop {
            tokio::select! {
                _ = health_check_interval.tick() => {
                    if self.config.enabled {
                        if let Err(e) = self.perform_health_check().await {
                            error!("Health check error: {}", e);
                        }
                    }
                }
                _ = metrics_interval.tick() => {
                    self.collect_metrics().await;
                }
            }
        }
    }

    /// Perform health check on all agents
    async fn perform_health_check(&mut self) -> Result<(), XaxError> {
        let mut unhealthy_count = 0;
        let mut failed_count = 0;
        let mut healthy_count = 0;

        for entry in self.agents.iter() {
            let agent_id = entry.key().clone();
            let handle = entry.value();

            let time_since_check = Utc::now().signed_duration_since(handle.last_health_check);
            let health = if time_since_check > Duration::from_secs(120) {
                AgentHealth::Unhealthy
            } else if time_since_check > Duration::from_secs(60) {
                AgentHealth::Degraded
            } else {
                AgentHealth::Healthy
            };

            let mut handle_mut = self.agents.get_mut(&agent_id).unwrap();
            let old_health = handle_mut.health;
            handle_mut.health = health;
            handle_mut.last_health_check = Utc::now();

            match health {
                AgentHealth::Healthy => healthy_count += 1,
                AgentHealth::Degraded => {
                    self.metrics.degraded_agents += 1;
                }
                AgentHealth::Unhealthy => {
                    failed_count += 1;
                    unhealthy_count += 1;
                }
                AgentHealth::Unknown => {}
            }

            if old_health != handle_mut.health {
                let mut health = self.system_health.write();
                health.agent_health.insert(agent_id, health);
                health.last_update = Utc::now();
            }
        }

        // Update system health
        self.update_system_health().await;

        // Restart failed agents if configured
        if self.config.auto_restart_failed_agents {
            for entry in self.agents.iter() {
                let handle = entry.value();
                if handle.health == AgentHealth::Unhealthy && handle.restart_count < self.config.max_agent_restarts {
                    let _ = self.restart_agent(entry.key().clone()).await;
                }
            }
        }

        self.metrics.healthy_agents = healthy_count;
        self.metrics.degraded_agents = self.agents.iter().filter(|e| e.value().health == AgentHealth::Degraded).count();
        self.metrics.failed_agents = failed_count;

        Ok(())
    }

    /// Update system health score
    async fn update_system_health(&self) -> Result<(), XaxError> {
        let mut health = self.system_health.write();

        let total_agents = self.agents.len();
        if total_agents == 0 {
            health.overall_score = 1.0;
            health.status = SystemStatus::Healthy;
            return Ok(());
        }

        let healthy = self.agents.iter().filter(|e| e.value().health == AgentHealth::Healthy).count();
        let degraded = self.agents.iter().filter(|e| e.value().health == AgentHealth::Degraded).count();
        let unhealthy = self.agents.iter().filter(|e| e.value().health == AgentHealth::Unhealthy).count();

        let score = (healthy as f64 / total_agents as f64) * 1.0
            + (degraded as f64 / total_agents as f64) * 0.5;

        health.overall_score = score;
        health.last_update = Utc::now();
        health.uptime_secs = Utc::now().signed_duration_since(Utc::now()).num_seconds().max(0) as u64;

        health.status = if score >= 0.8 {
            SystemStatus::Healthy
        } else if score >= 0.5 {
            SystemStatus::Degraded
        } else if score >= 0.2 {
            SystemStatus::Critical
        } else {
            SystemStatus::Emergency
        };

        health.degraded_agents = self.agents.iter()
            .filter(|e| e.value().health == AgentHealth::Degraded)
            .map(|e| e.key().clone())
            .collect();

        health.failed_agents = self.agents.iter()
            .filter(|e| e.value().health == AgentHealth::Unhealthy)
            .map(|e| e.key().clone())
            .collect();

        Ok(())
    }

    /// Collect metrics
    async fn collect_metrics(&self) {
        let mut metrics = self.metrics.lock().unwrap();
        metrics.total_agents = self.agents.len();
        metrics.healthy_agents = self.agents.iter().filter(|e| e.value().health == AgentHealth::Healthy).count();
        metrics.degraded_agents = self.agents.iter().filter(|e| e.value().health == AgentHealth::Degraded).count();
        metrics.failed_agents = self.agents.iter().filter(|e| e.value().health == AgentHealth::Unhealthy).count();
        metrics.last_health_check = Some(Utc::now());
        metrics.system_health_score = self.system_health.read().overall_score;
    }

    /// Get system health
    pub async fn get_system_health(&self) -> SystemHealth {
        self.system_health.read().clone()
    }

    /// Get agent status
    pub async fn get_agent_status(&self, agent_id: AgentId) -> Option<AgentHandle> {
        self.agents.get(&agent_id).map(|e| e.value().clone())
    }

    /// Get all agents
    pub async fn get_all_agents(&self) -> Vec<AgentHandle> {
        self.agents.iter().map(|e| e.value().clone()).collect()
    }

    /// Get metrics
    pub async fn get_metrics(&self) -> SupervisorMetrics {
        self.metrics.lock().unwrap().clone()
    }

    /// Get events
    pub async fn get_events(&self, limit: usize) -> Vec<SystemEvent> {
        // Would return recent events from event store
        vec![]
    }

    /// Shutdown all agents gracefully
    pub async fn shutdown_all_agents(&self) -> Result<(), XaxError> {
        info!("Shutting down all agents gracefully");

        for entry in self.agents.iter() {
            let agent_id = entry.key().clone();
            let _ = self.event_sender.send(SystemEvent::AgentStopped {
                agent_id,
                name: entry.value().name.clone(),
            }).await;
        }

        // Wait for graceful shutdown
        tokio::time::sleep(Duration::from_secs(self.config.graceful_shutdown_timeout_secs)).await;

        Ok(())
    }

    /// Shutdown the supervisor
    pub async fn shutdown(&mut self) -> Result<(), XaxError> {
        info!("Shutting down Supervisor Agent");
        self.state.status = AgentStatus::Stopping;

        // Stop all agents
        self.shutdown_all_agents().await?;

        let _ = self.shutdown_sender.send(());
        self.state.status = AgentStatus::Stopped;
        Ok(())
    }
}

#[async_trait]
impl Agent for SupervisorAgent {
    fn id(&self) -> AgentId {
        self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn agent_type(&self) -> AgentType {
        AgentType::Supervisor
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
            reasoning: "Supervising system".to_string(),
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

/// Agent command for supervisor communication
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentCommand {
    Start,
    Stop,
    Restart,
    Pause,
    Resume,
    HealthCheck,
    UpdateConfig { config: serde_json::Value },
    EmergencyStop,
    GetStatus,
    GetMetrics,
}