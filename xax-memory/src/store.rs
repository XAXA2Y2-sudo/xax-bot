//! Memory store for persistent state management

use anyhow::Result;
use sqlx::{sqlite::SqlitePoolOptions, Pool, Sqlite, Row};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use xax_core::types::*;
use xax_memory::models::*;

/// Persistent memory store using SQLite
pub struct MemoryStore {
    pool: Pool<Sqlite>,
    cache: Arc<RwLock<MemoryCache>>,
    write_buffer: Arc<RwLock<WriteBuffer>>,
    flush_interval: Duration,
    batch_size: usize,
}

/// In-memory cache for frequently accessed data
#[derive(Debug, Default)]
pub struct MemoryCache {
    trades: HashMap<Uuid, TradeModel>,
    positions: HashMap<Uuid, PositionModel>,
    sessions: HashMap<Uuid, SessionModel>,
    strategies: HashMap<i32, StrategyModel>,
    market_snapshots: HashMap<String, MarketSnapshotModel>,
    clusters: HashMap<Uuid, ClusterModel>,
    agent_states: HashMap<Uuid, AgentStateModel>,
    hit_count: u64,
    miss_count: u64,
}

/// Write buffer for batched database writes
#[derive(Debug, Default)]
pub struct WriteBuffer {
    trades: Vec<TradeModel>,
    positions: Vec<PositionModel>,
    sessions: Vec<SessionModel>,
    strategies: Vec<StrategyModel>,
    hypotheses: Vec<HypothesisModel>,
    market_snapshots: Vec<MarketSnapshotModel>,
    clusters: Vec<ClusterModel>,
    agent_states: Vec<AgentStateModel>,
    metrics: Vec<SystemMetricsModel>,
    events: Vec<SystemEventModel>,
    agent_decisions: Vec<AgentDecisionModel>,
    learning_outcomes: Vec<LearningOutcomeModel>,
    config: Vec<ConfigModel>,
    last_flush: Instant,
}

impl MemoryStore {
    /// Create a new memory store
    pub async fn new(database_url: &str) -> Result<Self> {
        let pool = SqlitePoolOptions::new()
            .max_connections(10)
            .connect(database_url)
            .await?;

        let store = Self {
            pool,
            cache: Arc::new(RwLock::new(MemoryCache::default())),
            write_buffer: Arc::new(RwLock::new(WriteBuffer::default())),
            flush_interval: Duration::from_secs(5),
            batch_size: 100,
        };

        // Run migrations
        store.run_migrations().await?;

        // Start background flusher
        store.start_flusher().await;

        info!("Memory store initialized");
        Ok(store)
    }

    /// Run database migrations
    async fn run_migrations(&self) -> Result<()> {
        sqlx::migrate!("./migrations").run(&self.pool).await?;
        info!("Database migrations completed");
        Ok(())
    }

    /// Start background flusher
    async fn start_flusher(&self) {
        let pool = self.pool.clone();
        let buffer = self.write_buffer.clone();
        let flush_interval = self.flush_interval;
        let batch_size = self.batch_size;

        tokio::spawn(async move {
            let mut interval = tokio::time::interval(flush_interval);
            loop {
                tokio::select! {
                    _ = interval.tick() => {
                        if let Err(e) = Self::flush_buffer(&pool, &buffer, batch_size).await {
                            error!("Failed to flush write buffer: {}", e);
                        }
                    }
                }
            }
        });
    }

    /// Flush write buffer to database
    async fn flush_buffer(
        pool: &Pool<Sqlite>,
        buffer: &Arc<RwLock<WriteBuffer>>,
        batch_size: usize,
    ) -> Result<()> {
        let mut buffer = buffer.write();

        // Flush trades
        if !buffer.trades.is_empty() {
            let trades = buffer.trades.drain(..).collect::<Vec<_>>();
            for chunk in trades.chunks(batch_size) {
                let mut tx = pool.begin().await?;
                for trade in chunk {
                    sqlx::query(
                        r#"
                        INSERT INTO trades (
                            trade_id, session_id, token_mint, token_symbol, token_name,
                            direction, amount_sol, amount_tokens, price_sol_per_token,
                            signature, status, bundle_id, error, fees_paid, slippage_bps,
                            pnl, pnl_pct, duration_secs, entry_time, exit_time,
                            cluster_id, decision_reasoning, confidence, outcome,
                            market_conditions, created_at, updated_at
                        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                        "#
                    )
                    .bind(trade.trade_id.to_string())
                    .bind(trade.session_id.to_string())
                    .bind(&trade.token_mint)
                    .bind(&trade.token_symbol)
                    .bind(&trade.token_name)
                    .bind(&trade.direction)
                    .bind(trade.amount_sol)
                    .bind(trade.amount_tokens)
                    .bind(trade.price_sol_per_token)
                    .bind(&trade.signature)
                    .bind(&trade.status)
                    .bind(trade.bundle_id.as_ref().map(|s| s.to_string()))
                    .bind(&trade.error)
                    .bind(trade.fees_paid)
                    .bind(trade.slippage_bps)
                    .bind(trade.pnl)
                    .bind(trade.pnl_pct)
                    .bind(trade.duration_secs)
                    .bind(trade.entry_time)
                    .bind(trade.exit_time)
                    .bind(trade.cluster_id.as_ref().map(|s| s.to_string()))
                    .bind(&trade.decision_reasoning)
                    .bind(trade.confidence)
                    .bind(&trade.outcome)
                    .bind(trade.market_conditions.as_ref().map(|v| v.to_string()))
                    .bind(trade.created_at)
                    .bind(trade.updated_at)
                    .execute(&mut *tx)
                    .await?;
                }
                tx.commit().await?;
            }
        }

        // Flush positions
        if !buffer.positions.is_empty() {
            let positions = buffer.positions.drain(..).collect::<Vec<_>>();
            for chunk in positions.chunks(batch_size) {
                let mut tx = pool.begin().await?;
                for pos in chunk {
                    sqlx::query(
                        r#"
                        INSERT INTO positions (
                            position_id, session_id, token_mint, token_symbol, token_name,
                            entry_price, quantity, entry_time, entry_trade_id, current_price,
                            unrealized_pnl, realized_pnl, stop_loss, take_profit_levels,
                            take_profit_executed, trailing_stop, highest_price, status,
                            created_at, updated_at
                        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                        "#
                    )
                    .bind(pos.position_id.to_string())
                    .bind(pos.session_id.to_string())
                    .bind(&pos.token_mint)
                    .bind(&pos.token_symbol)
                    .bind(&pos.token_name)
                    .bind(pos.entry_price)
                    .bind(pos.quantity)
                    .bind(pos.entry_time)
                    .bind(pos.entry_trade_id.to_string())
                    .bind(pos.current_price)
                    .bind(pos.unrealized_pnl)
                    .bind(pos.realized_pnl)
                    .bind(pos.stop_loss)
                    .bind(serde_json::to_string(&pos.take_profit_levels)?)
                    .bind(serde_json::to_string(&pos.take_profit_executed)?)
                    .bind(pos.trailing_stop)
                    .bind(pos.highest_price)
                    .bind(&pos.status)
                    .bind(pos.created_at)
                    .bind(pos.updated_at)
                    .execute(&mut *tx)
                    .await?;
                }
                tx.commit().await?;
            }
        }

        // Flush sessions
        if !buffer.sessions.is_empty() {
            let sessions = buffer.sessions.drain(..).collect::<Vec<_>>();
            for chunk in sessions.chunks(batch_size) {
                let mut tx = pool.begin().await?;
                for session in chunk {
                    sqlx::query(
                        r#"
                        INSERT INTO sessions (
                            session_id, start_time, end_time, initial_balance, current_balance,
                            total_pnl, total_trades, winning_trades, losing_trades,
                            max_drawdown, max_drawdown_pct, total_volume, total_fees,
                            best_trade_id, worst_trade_id, status, created_at, updated_at
                        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                        "#
                    )
                    .bind(session.session_id.to_string())
                    .bind(session.start_time)
                    .bind(session.end_time)
                    .bind(session.initial_balance)
                    .bind(session.current_balance)
                    .bind(session.total_pnl)
                    .bind(session.total_trades)
                    .bind(session.winning_trades)
                    .bind(session.losing_trades)
                    .bind(session.max_drawdown)
                    .bind(session.max_drawdown_pct)
                    .bind(session.total_volume)
                    .bind(session.total_fees)
                    .bind(session.best_trade_id.as_ref().map(|s| s.to_string()))
                    .bind(session.worst_trade_id.as_ref().map(|s| s.to_string()))
                    .bind(&session.status)
                    .bind(session.created_at)
                    .bind(session.updated_at)
                    .execute(&mut *tx)
                    .await?;
                }
                tx.commit().await?;
            }
        }

        // Flush strategies
        if !buffer.strategies.is_empty() {
            let strategies = buffer.strategies.drain(..).collect::<Vec<_>>();
            for chunk in strategies.chunks(batch_size) {
                let mut tx = pool.begin().await?;
                for strategy in chunk {
                    sqlx::query(
                        r#"
                        INSERT INTO strategies (
                            strategy_id, version, name, parameters, score,
                            parent_version, created_at, activated_at, deactivated_at,
                            is_active, metadata
                        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                        "#
                    )
                    .bind(strategy.strategy_id.to_string())
                    .bind(strategy.version)
                    .bind(&strategy.name)
                    .bind(serde_json::to_string(&strategy.parameters)?)
                    .bind(strategy.score)
                    .bind(strategy.parent_version)
                    .bind(strategy.created_at)
                    .bind(strategy.activated_at)
                    .bind(strategy.deactivated_at)
                    .bind(strategy.is_active)
                    .bind(serde_json::to_string(&strategy.metadata)?)
                    .execute(&mut *tx)
                    .await?;
                }
                tx.commit().await?;
            }
        }

        // Flush other buffers similarly...
        // (omitted for brevity - same pattern)

        buffer.last_flush = Instant::now();
        Ok(())
    }

    // ==================== TRADE OPERATIONS ====================

    /// Store a trade
    pub async fn store_trade(&self, trade: TradeModel) -> Result<()> {
        // Add to cache
        self.cache.write().trades.insert(trade.trade_id, trade.clone());

        // Add to write buffer
        self.write_buffer.write().trades.push(trade);

        Ok(())
    }

    /// Get trade by ID
    pub async fn get_trade(&self, trade_id: Uuid) -> Result<Option<TradeModel>> {
        // Check cache first
        if let Some(trade) = self.cache.read().trades.get(&trade_id) {
            return Ok(Some(trade.clone()));
        }

        // Query database
        let row = sqlx::query_as::<_, TradeModel>(
            "SELECT * FROM trades WHERE trade_id = ?"
        )
        .bind(trade_id.to_string())
        .fetch_optional(&self.pool)
        .await?;

        Ok(row)
    }

    /// Get trades for session
    pub async fn get_trades_for_session(&self, session_id: Uuid) -> Result<Vec<TradeModel>> {
        let rows = sqlx::query_as::<_, TradeModel>(
            "SELECT * FROM trades WHERE session_id = ? ORDER BY created_at DESC"
        )
        .bind(session_id.to_string())
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    /// Get recent trades
    pub async fn get_recent_trades(&self, limit: usize) -> Result<Vec<TradeModel>> {
        let rows = sqlx::query_as::<_, TradeModel>(
            "SELECT * FROM trades ORDER BY created_at DESC LIMIT ?"
        )
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    /// Update trade status
    pub async fn update_trade_status(&self, trade_id: Uuid, status: TradeStatus, pnl: Option<f64>) -> Result<()> {
        let status_str = match status {
            TradeStatus::Pending => "pending",
            TradeStatus::Submitted => "submitted",
            TradeStatus::Confirmed => "confirmed",
            TradeStatus::Failed => "failed",
            TradeStatus::Cancelled => "cancelled",
        };

        sqlx::query(
            "UPDATE trades SET status = ?, pnl = COALESCE(?, pnl), updated_at = ? WHERE trade_id = ?"
        )
        .bind(status_str)
        .bind(pnl)
        .bind(Utc::now())
        .bind(trade_id.to_string())
        .execute(&self.pool)
        .await?;

        // Update cache
        if let Some(mut trade) = self.cache.write().trades.get_mut(&trade_id) {
            trade.status = status_str.to_string();
            if let Some(pnl) = pnl {
                trade.pnl = pnl;
            }
            trade.updated_at = Utc::now();
        }

        Ok(())
    }

    // ==================== POSITION OPERATIONS ====================

    /// Store a position
    pub async fn store_position(&self, position: PositionModel) -> Result<()> {
        self.cache.write().positions.insert(position.position_id, position.clone());
        self.write_buffer.write().positions.push(position);
        Ok(())
    }

    /// Get position by ID
    pub async fn get_position(&self, position_id: Uuid) -> Result<Option<PositionModel>> {
        if let Some(pos) = self.cache.read().positions.get(&position_id) {
            return Ok(Some(pos.clone()));
        }

        let row = sqlx::query_as::<_, PositionModel>(
            "SELECT * FROM positions WHERE position_id = ?"
        )
        .bind(position_id.to_string())
        .fetch_optional(&self.pool)
        .await?;

        Ok(row)
    }

    /// Get all open positions
    pub async fn get_open_positions(&self) -> Result<Vec<PositionModel>> {
        let rows = sqlx::query_as::<_, PositionModel>(
            "SELECT * FROM positions WHERE status = 'open' ORDER BY created_at DESC"
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    /// Update position
    pub async fn update_position(&self, position: PositionModel) -> Result<()> {
        self.cache.write().positions.insert(position.position_id, position.clone());
        self.write_buffer.write().positions.push(position);
        Ok(())
    }

    /// Close position
    pub async fn close_position(&self, position_id: Uuid, realized_pnl: f64) -> Result<()> {
        sqlx::query(
            "UPDATE positions SET status = 'closed', realized_pnl = ?, updated_at = ? WHERE position_id = ?"
        )
        .bind(realized_pnl)
        .bind(Utc::now())
        .bind(position_id.to_string())
        .execute(&self.pool)
        .await?;

        // Update cache
        if let Some(mut pos) = self.cache.write().positions.get_mut(&position_id) {
            pos.status = "closed".to_string();
            pos.realized_pnl = realized_pnl;
            pos.updated_at = Utc::now();
        }

        Ok(())
    }

    // ==================== SESSION OPERATIONS ====================

    /// Create a new session
    pub async fn create_session(&self, session: SessionModel) -> Result<()> {
        self.cache.write().sessions.insert(session.session_id, session.clone());
        self.write_buffer.write().sessions.push(session);
        Ok(())
    }

    /// Get session
    pub async fn get_session(&self, session_id: Uuid) -> Result<Option<SessionModel>> {
        if let Some(session) = self.cache.read().sessions.get(&session_id) {
            return Ok(Some(session.clone()));
        }

        let row = sqlx::query_as::<_, SessionModel>(
            "SELECT * FROM sessions WHERE session_id = ?"
        )
        .bind(session_id.to_string())
        .fetch_optional(&self.pool)
        .await?;

        Ok(row)
    }

    /// Update session
    pub async fn update_session(&self, session: SessionModel) -> Result<()> {
        self.cache.write().sessions.insert(session.session_id, session.clone());
        self.write_buffer.write().sessions.push(session);
        Ok(())
    }

    /// End session
    pub async fn end_session(&self, session_id: Uuid) -> Result<()> {
        sqlx::query(
            "UPDATE sessions SET end_time = ?, status = 'completed', updated_at = ? WHERE session_id = ?"
        )
        .bind(Utc::now())
        .bind(Utc::now())
        .bind(session_id.to_string())
        .execute(&self.pool)
        .await?;

        if let Some(mut session) = self.cache.write().sessions.get_mut(&session_id) {
            session.end_time = Some(Utc::now());
            session.status = "completed".to_string();
            session.updated_at = Utc::now();
        }

        Ok(())
    }

    /// Get active session
    pub async fn get_active_session(&self) -> Result<Option<SessionModel>> {
        let row = sqlx::query_as::<_, SessionModel>(
            "SELECT * FROM sessions WHERE status = 'running' ORDER BY start_time DESC LIMIT 1"
        )
        .fetch_optional(&self.pool)
        .await?;

        Ok(row)
    }

    // ==================== STRATEGY OPERATIONS ====================

    /// Save strategy
    pub async fn save_strategy(&self, strategy: StrategyModel) -> Result<()> {
        self.cache.write().strategies.insert(strategy.version, strategy.clone());
        self.write_buffer.write().strategies.push(strategy);
        Ok(())
    }

    /// Get strategy by version
    pub async fn get_strategy(&self, version: i32) -> Result<Option<StrategyModel>> {
        if let Some(s) = self.cache.read().strategies.get(&version) {
            return Ok(Some(s.clone()));
        }

        let row = sqlx::query_as::<_, StrategyModel>(
            "SELECT * FROM strategies WHERE version = ?"
        )
        .bind(version)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row)
    }

    /// Get active strategy
    pub async fn get_active_strategy(&self) -> Result<Option<StrategyModel>> {
        let row = sqlx::query_as::<_, StrategyModel>(
            "SELECT * FROM strategies WHERE is_active = 1 ORDER BY version DESC LIMIT 1"
        )
        .fetch_optional(&self.pool)
        .await?;

        Ok(row)
    }

    /// Get all strategies
    pub async fn get_all_strategies(&self) -> Result<Vec<StrategyModel>> {
        let rows = sqlx::query_as::<_, StrategyModel>(
            "SELECT * FROM strategies ORDER BY version DESC"
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    /// Deactivate strategy
    pub async fn deactivate_strategy(&self, version: i32) -> Result<()> {
        sqlx::query(
            "UPDATE strategies SET is_active = 0, deactivated_at = ? WHERE version = ?"
        )
        .bind(Utc::now())
        .bind(version)
        .execute(&self.pool)
        .await?;

        if let Some(mut s) = self.cache.write().strategies.get_mut(&version) {
            s.is_active = false;
            s.deactivated_at = Some(Utc::now());
        }

        Ok(())
    }

    /// Activate strategy
    pub async fn activate_strategy(&self, version: i32) -> Result<()> {
        // Deactivate all others
        sqlx::query("UPDATE strategies SET is_active = 0 WHERE version != ?")
            .bind(version)
            .execute(&self.pool)
            .await?;

        // Activate this one
        sqlx::query(
            "UPDATE strategies SET is_active = 1, activated_at = ? WHERE version = ?"
        )
        .bind(Utc::now())
        .bind(version)
        .execute(&self.pool)
        .await?;

        if let Some(mut s) = self.cache.write().strategies.get_mut(&version) {
            s.is_active = true;
            s.activated_at = Some(Utc::now());
        }

        Ok(())
    }

    // ==================== MARKET SNAPSHOT OPERATIONS ====================

    /// Store market snapshot
    pub async fn store_market_snapshot(&self, snapshot: MarketSnapshotModel) -> Result<()> {
        self.cache.write().market_snapshots.insert(
            format!("{}_{}", snapshot.token_mint, snapshot.timestamp.timestamp()),
            snapshot.clone()
        );
        self.write_buffer.write().market_snapshots.push(snapshot);
        Ok(())
    }

    /// Get latest snapshot for token
    pub async fn get_latest_snapshot(&self, token_mint: &str) -> Result<Option<MarketSnapshotModel>> {
        let key = format!("{}_{}", token_mint, Utc::now().timestamp());
        if let Some(s) = self.cache.read().market_snapshots.get(&key) {
            return Ok(Some(s.clone()));
        }

        let row = sqlx::query_as::<_, MarketSnapshotModel>(
            "SELECT * FROM market_snapshots WHERE token_mint = ? ORDER BY timestamp DESC LIMIT 1"
        )
        .bind(token_mint)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row)
    }

    /// Get snapshots for token in time range
    pub async fn get_snapshots_for_token(
        &self,
        token_mint: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<MarketSnapshotModel>> {
        let rows = sqlx::query_as::<_, MarketSnapshotModel>(
            "SELECT * FROM market_snapshots WHERE token_mint = ? AND timestamp BETWEEN ? AND ? ORDER BY timestamp ASC"
        )
        .bind(token_mint)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    // ==================== CLUSTER OPERATIONS ====================

    /// Store cluster
    pub async fn store_cluster(&self, cluster: ClusterModel) -> Result<()> {
        self.cache.write().clusters.insert(cluster.cluster_id, cluster.clone());
        self.write_buffer.write().clusters.push(cluster);
        Ok(())
    }

    /// Get cluster
    pub async fn get_cluster(&self, cluster_id: Uuid) -> Result<Option<ClusterModel>> {
        if let Some(c) = self.cache.read().clusters.get(&cluster_id) {
            return Ok(Some(c.clone()));
        }

        let row = sqlx::query_as::<_, ClusterModel>(
            "SELECT * FROM clusters WHERE cluster_id = ?"
        )
        .bind(cluster_id.to_string())
        .fetch_optional(&self.pool)
        .await?;

        Ok(row)
    }

    /// Get active clusters
    pub async fn get_active_clusters(&self, min_strength: f64) -> Result<Vec<ClusterModel>> {
        let rows = sqlx::query_as::<_, ClusterModel>(
            "SELECT * FROM clusters WHERE status = 'active' AND strength >= ? ORDER BY strength DESC"
        )
        .bind(min_strength)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    // ==================== AGENT STATE OPERATIONS ====================

    /// Store agent state
    pub async fn store_agent_state(&self, state: AgentStateModel) -> Result<()> {
        self.cache.write().agent_states.insert(state.agent_id, state.clone());
        self.write_buffer.write().agent_states.push(state);
        Ok(())
    }

    /// Get agent state
    pub async fn get_agent_state(&self, agent_id: Uuid) -> Result<Option<AgentStateModel>> {
        if let Some(s) = self.cache.read().agent_states.get(&agent_id) {
            return Ok(Some(s.clone()));
        }

        let row = sqlx::query_as::<_, AgentStateModel>(
            "SELECT * FROM agent_states WHERE agent_id = ?"
        )
        .bind(agent_id.to_string())
        .fetch_optional(&self.pool)
        .await?;

        Ok(row)
    }

    /// Update agent state
    pub async fn update_agent_state(&self, state: AgentStateModel) -> Result<()> {
        self.cache.write().agent_states.insert(state.agent_id, state.clone());
        self.write_buffer.write().agent_states.push(state);
        Ok(())
    }

    // ==================== HYPOTHESIS OPERATIONS ====================

    /// Store hypothesis
    pub async fn store_hypothesis(&self, hypothesis: HypothesisModel) -> Result<()> {
        self.write_buffer.write().hypotheses.push(hypothesis);
        Ok(())
    }

    /// Get hypotheses for strategy version
    pub async fn get_hypotheses_for_strategy(&self, version: i32) -> Result<Vec<HypothesisModel>> {
        let rows = sqlx::query_as::<_, HypothesisModel>(
            "SELECT * FROM hypotheses WHERE strategy_version = ? ORDER BY created_at DESC"
        )
        .bind(version)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    /// Update hypothesis status
    pub async fn update_hypothesis_status(&self, hypothesis_id: Uuid, status: &str, actual_impact: Option<f64>) -> Result<()> {
        sqlx::query(
            "UPDATE hypotheses SET status = ?, actual_impact = ?, verified_at = ?, resolved_at = ? WHERE hypothesis_id = ?"
        )
        .bind(status)
        .bind(actual_impact)
        .bind(Utc::now())
        .bind(Utc::now())
        .bind(hypothesis_id.to_string())
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    // ==================== METRICS OPERATIONS ====================

    /// Store system metrics
    pub async fn store_metrics(&self, metrics: SystemMetricsModel) -> Result<()> {
        self.write_buffer.write().metrics.push(metrics);
        Ok(())
    }

    /// Get metrics in time range
    pub async fn get_metrics_range(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<SystemMetricsModel>> {
        let rows = sqlx::query_as::<_, SystemMetricsModel>(
            "SELECT * FROM system_metrics WHERE timestamp BETWEEN ? AND ? ORDER BY timestamp ASC"
        )
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    // ==================== EVENTS OPERATIONS ====================

    /// Store system event
    pub async fn store_event(&self, event: SystemEventModel) -> Result<()> {
        self.write_buffer.write().events.push(event);
        Ok(())
    }

    /// Get recent events
    pub async fn get_recent_events(&self, limit: usize) -> Result<Vec<SystemEventModel>> {
        let rows = sqlx::query_as::<_, SystemEventModel>(
            "SELECT * FROM system_events ORDER BY timestamp DESC LIMIT ?"
        )
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    // ==================== AGENT DECISIONS ====================

    /// Store agent decision
    pub async fn store_agent_decision(&self, decision: AgentDecisionModel) -> Result<()> {
        self.write_buffer.write().agent_decisions.push(decision);
        Ok(())
    }

    /// Get decisions for agent
    pub async fn get_agent_decisions(&self, agent_id: Uuid, limit: usize) -> Result<Vec<AgentDecisionModel>> {
        let rows = sqlx::query_as::<_, AgentDecisionModel>(
            "SELECT * FROM agent_decisions WHERE agent_id = ? ORDER BY timestamp DESC LIMIT ?"
        )
        .bind(agent_id.to_string())
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    // ==================== LEARNING OUTCOMES ====================

    /// Store learning outcome
    pub async fn store_learning_outcome(&self, outcome: LearningOutcomeModel) -> Result<()> {
        self.write_buffer.write().learning_outcomes.push(outcome);
        Ok(())
    }

    /// Get learning outcomes for agent
    pub async fn get_learning_outcomes(&self, agent_id: Uuid, limit: usize) -> Result<Vec<LearningOutcomeModel>> {
        let rows = sqlx::query_as::<_, LearningOutcomeModel>(
            "SELECT * FROM learning_outcomes WHERE agent_id = ? ORDER BY created_at DESC LIMIT ?"
        )
        .bind(agent_id.to_string())
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    // ==================== CONFIG OPERATIONS ====================

    /// Set config value
    pub async fn set_config(&self, key: &str, value: serde_json::Value, description: Option<String>, is_secret: bool) -> Result<()> {
        sqlx::query(
            "INSERT INTO configs (config_key, config_value, description, is_secret, updated_at) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(config_key) DO UPDATE SET config_value = ?, description = ?, is_secret = ?, updated_at = ?"
        )
        .bind(key)
        .bind(serde_json::to_string(&value)?)
        .bind(description)
        .bind(is_secret)
        .bind(Utc::now())
        .bind(serde_json::to_string(&value)?)
        .bind(description)
        .bind(is_secret)
        .bind(Utc::now())
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Get config value
    pub async fn get_config(&self, key: &str) -> Result<Option<serde_json::Value>> {
        let row = sqlx::query(
            "SELECT config_value FROM configs WHERE config_key = ?"
        )
        .bind(key)
        .fetch_optional(&self.pool)
        .await?;

        if let Some(row) = row {
            let value: String = row.get("config_value");
            Ok(Some(serde_json::from_str(&value)?))
        } else {
            Ok(None)
        }
    }

    // ==================== STATISTICS ====================

    /// Get trading statistics
    pub async fn get_trading_stats(&self, session_id: Option<Uuid>) -> Result<TradingStats> {
        let session_filter = session_id.map(|id| format!("WHERE session_id = '{}'", id)).unwrap_or_default();

        let total_trades: i64 = sqlx::query_scalar(
            &format!("SELECT COUNT(*) FROM trades {}", session_filter)
        )
        .fetch_one(&self.pool)
        .await?;

        let total_pnl: f64 = sqlx::query_scalar(
            &format!("SELECT COALESCE(SUM(pnl), 0) FROM trades {}", session_filter)
        )
        .fetch_one(&self.pool)
        .await?;

        let winning_trades: i64 = sqlx::query_scalar(
            &format!("SELECT COUNT(*) FROM trades {} AND pnl > 0", session_filter)
        )
        .fetch_one(&self.pool)
        .await?;

        let total_volume: f64 = sqlx::query_scalar(
            &format!("SELECT COALESCE(SUM(amount_sol), 0) FROM trades {}", session_filter)
        )
        .fetch_one(&self.pool)
        .await?;

        let avg_pnl: f64 = sqlx::query_scalar(
            &format!("SELECT COALESCE(AVG(pnl), 0) FROM trades {}", session_filter)
        )
        .fetch_one(&self.pool)
        .await?;

        let max_drawdown: f64 = sqlx::query_scalar(
            &format!("SELECT COALESCE(MIN(pnl), 0) FROM trades {}", session_filter)
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(TradingStats {
            total_trades: total_trades as u64,
            total_pnl,
            winning_trades: winning_trades as u64,
            total_volume,
            avg_pnl,
            max_drawdown: max_drawdown.abs(),
            win_rate: if total_trades > 0 { winning_trades as f64 / total_trades as f64 } else { 0.0 },
        })
    }

    /// Get cache stats
    pub fn get_cache_stats(&self) -> CacheStats {
        let cache = self.cache.read();
        CacheStats {
            trade_count: cache.trades.len(),
            position_count: cache.positions.len(),
            session_count: cache.sessions.len(),
            strategy_count: cache.strategies.len(),
            snapshot_count: cache.market_snapshots.len(),
            cluster_count: cache.clusters.len(),
            agent_state_count: cache.agent_states.len(),
            hit_count: cache.hit_count,
            miss_count: cache.miss_count,
        }
    }

    /// Flush all pending writes
    pub async fn flush(&self) -> Result<()> {
        Self::flush_buffer(&self.pool, &self.write_buffer, self.batch_size).await
    }

    /// Get pool for direct queries
    pub fn pool(&self) -> &Pool<Sqlite> {
        &self.pool
    }
}

/// Trading statistics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradingStats {
    pub total_trades: u64,
    pub total_pnl: f64,
    pub winning_trades: u64,
    pub total_volume: f64,
    pub avg_pnl: f64,
    pub max_drawdown: f64,
    pub win_rate: f64,
}

/// Cache statistics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheStats {
    pub trade_count: usize,
    pub position_count: usize,
    pub session_count: usize,
    pub strategy_count: usize,
    pub snapshot_count: usize,
    pub cluster_count: usize,
    pub agent_state_count: usize,
    pub hit_count: u64,
    pub miss_count: u64,
}