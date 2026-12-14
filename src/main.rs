//! X2Y2 Bot - Production Autonomous Trading System
//!
//! A production-grade autonomous trading system for Solana memecoins on pump.fun
//! with Jito/BloXroute bundles, cluster detection, continuous learning, and risk management.

use anyhow::{Context, Result};
use axum::{
    extract::{ws::{WebSocket, WebSocketUpgrade, Message}, State},
    http::StatusCode,
    response::{Html, IntoResponse},
    routing::{get, post},
    Router, Json,
};
use clap::{Parser, Subcommand};
use dashmap::DashMap;
use rust_embed::RustEmbed;
use std::net::SocketAddr;
use std::panic;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, RwLock};
use tokio::time::interval;
use tower_http::{cors::CorsLayer, services::ServeDir, trace::TraceLayer};
use tracing::{info, warn, error, debug};
use tracing_subscriber::{fmt, EnvFilter};
use uuid::Uuid;

use xax_core::*;
use xax_agents::*;
use xax_memory::*;
use xax_learning::*;
use xax_execution::*;
use xax_pumpfun::*;
use xax_risk::*;
use xax_cluster::*;

#[derive(RustEmbed)]
#[folder = "web/src/"]
struct Assets;

#[derive(RustEmbed)]
#[folder = "web/src/"]
struct WebAssets;

#[derive(Parser)]
#[command(name = "xax-bot")]
#[command(version = "1.0.0")]
#[command(about = "X2Y2 Autonomous Trading Bot - Production System")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    #[arg(short, long, default_value = "config.yaml")]
    config: String,

    #[arg(long)]
    dry_run: bool,

    #[arg(long, help = "Run with web UI server")]
    web: bool,

    #[arg(long, help = "RPC URL for Solana connection")]
    rpc_url: Option<String>,

    #[arg(long, help = "Web UI port")]
    web_port: Option<u16>,
}

#[derive(Subcommand)]
enum Commands {
    /// Run the trading bot with all agents
    Run,
    /// Run with web UI server
    Web,
    /// Run CLI only (no agents)
    Cli,
    /// Validate configuration
    Validate,
    /// Show status
    Status,
    /// Export data
    Export { output: String },
}

#[derive(RustEmbed)]
#[folder = "web/src/"]
struct WebAssets;

#[tokio::main]
async fn main() -> Result<()> {
    // Setup panic hook for better error reporting
    panic::set_hook(Box::new(|panic_info| {
        eprintln!("PANIC: {}", panic_info);
        if let Some(location) = panic_info.location() {
            eprintln!("Location: {}:{}", location.file(), location.line());
        }
    }));

    // Initialize tracing
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("xax=info".parse()?))
        .init();

    let cli = Cli::parse();

    // Determine mode
    let run_web = cli.web || matches!(cli.command, Some(Commands::Web));
    let config_path = cli.config.clone();
    let rpc_url = cli.rpc_url.or_else(|| std::env::var("XAX_RPC_URL").ok());
    let web_port = cli.web_port.unwrap_or(8080);

    if run_web {
        if let Err(e) = run_web_server_with_agents(config_path, rpc_url, web_port).await {
            error!("Web server failed: {}", e);
            std::process::exit(1);
        }
    } else {
        match cli.command {
            Some(Commands::Run) => { if let Err(e) = run_bot(config_path).await { error!("Bot failed: {}", e); std::process::exit(1); } }
            Some(Commands::Cli) => { if let Err(e) = run_cli(config_path).await { error!("CLI failed: {}", e); std::process::exit(1); } }
            Some(Commands::Validate) => { if let Err(e) = validate_config(config_path).await { error!("Validate failed: {}", e); std::process::exit(1); } }
            Some(Commands::Status) => { if let Err(e) = show_status(config_path).await { error!("Status failed: {}", e); std::process::exit(1); } }
            Some(Commands::Export { output }) => { if let Err(e) = export_data(config_path, output).await { error!("Export failed: {}", e); std::process::exit(1); } }
            None => { if let Err(e) = run_bot(config_path).await { error!("Bot failed: {}", e); std::process::exit(1); } }
        }
    }
    Ok(())
}

async fn run_web_server_with_agents(config_path: String, rpc_url: Option<String>, web_port: u16) -> Result<()> {
    info!("Starting X2Y2 Autonomous Trading Bot with Web UI");
    info!("Loading config from: {}", config_path);

    // Load configuration
    let mut config = Config::load(&config_path).unwrap_or_else(|_| {
        warn!("Config not found, using defaults");
        Config::default()
    });

    // Override RPC URL if provided
    if let Some(url) = rpc_url {
        config.rpc.primary_url = url;
    }
    config.web_ui.port = web_port;

    // Initialize memory store
    let memory = Arc::new(MemoryStore::new(&config.database.url).await
        .context("Failed to initialize memory store")?);

    // Initialize Solana client
    let solana_client = Arc::new(SolanaClient::new(
        &config.rpc.primary_url,
        config.rpc.ws_url.as_deref(),
        load_keypair(&config)?,
        solana_sdk::commitment_config::CommitmentConfig::confirmed(),
    ).context("Failed to create Solana client")?);

    // Initialize execution clients
    let pump_fun_client = Arc::new(ExecPumpFunClient::new(
        solana_client.clone(),
        ExecPumpFunConfig::default(),
    ));

    let bundle_client = Arc::new(BundleClient::new(
        solana_client.clone(),
        BundleConfig::default(),
    ));

    // Initialize agents
    let mut sniper = SniperAgent::new(
        SniperConfig::default(),
        mpsc::channel(100).0,
        Arc::new(AgentMemory::new(Uuid::new_v4())),
    );

    let mut cluster_detector = ClusterDetector::new(DetectorConfig::default());
    let cluster_detector = Arc::new(cluster_detector);

    let mut cluster_analyzer = ClusterAnalyzer::new(
        cluster_detector.clone(),
        AnalyzerConfig::default(),
    );

    let mut risk_manager = RiskManager::new(
        RiskManagerConfig::default(),
        mpsc::channel(100).0,
    );

    let mut learner = LearnerAgent::new(LearnerConfig::default());
    learner.initialize().await?;

    let (event_sender, mut event_receiver) = mpsc::channel(100);
    let mut supervisor = SupervisorAgent::new(SupervisorConfig::default(), event_sender);

    // Register agents with supervisor
    supervisor.register_agent(sniper.id(), "Sniper".to_string(), AgentType::SniperAuto, mpsc::channel(10).0).await?;
    supervisor.register_agent(cluster_detector.id(), "ClusterDetector".to_string(), AgentType::ClusterTrader, mpsc::channel(10).0).await?;
    supervisor.register_agent(cluster_analyzer.id(), "ClusterAnalyzer".to_string(), AgentType::ClusterTrader, mpsc::channel(10).0).await?;
    supervisor.register_agent(risk_manager.id(), "RiskManager".to_string(), AgentType::RiskManager, mpsc::channel(10).0).await?;
    supervisor.register_agent(learner.id(), "Learner".to_string(), AgentType::Learner, mpsc::channel(10).0).await?;

    // Initialize agents
    sniper.initialize().await?;
    cluster_detector.initialize().await?;
    cluster_analyzer.initialize().await?;
    risk_manager.initialize().await?;
    learner.initialize().await?;
    supervisor.initialize().await?;

    // Shared state for web UI
    let app_state = Arc::new(AppState {
        memory: memory.clone(),
        sniper: Arc::new(tokio::sync::RwLock::new(sniper)),
        cluster_detector: cluster_detector.clone(),
        cluster_analyzer: Arc::new(tokio::sync::RwLock::new(cluster_analyzer)),
        risk_manager: Arc::new(tokio::sync::RwLock::new(risk_manager)),
        learner: Arc::new(tokio::sync::RwLock::new(learner)),
        supervisor: Arc::new(tokio::sync::RwLock::new(supervisor)),
    });

    // Start agents in background
    let sniper_handle = tokio::spawn(async move {
        let mut sniper = SniperAgent::new(
            SniperConfig::default(),
            mpsc::channel(100).0,
            Arc::new(AgentMemory::new(Uuid::new_v4())),
        );
        if let Err(e) = sniper.initialize().await {
            error!("Sniper init failed: {}", e);
            return;
        }
        if let Err(e) = sniper.run().await {
            error!("Sniper error: {}", e);
        }
    });

    let cluster_detector_handle = tokio::spawn(async move {
        let mut detector = ClusterDetector::new(DetectorConfig::default());
        if let Err(e) = detector.initialize().await {
            error!("ClusterDetector init failed: {}", e);
            return;
        }
        if let Err(e) = detector.run().await {
            error!("ClusterDetector error: {}", e);
        }
    });

    let cluster_analyzer_handle = tokio::spawn(async move {
        let mut analyzer = ClusterAnalyzer::new(
            Arc::new(ClusterDetector::new(DetectorConfig::default())),
            AnalyzerConfig::default(),
        );
        if let Err(e) = analyzer.initialize().await {
            error!("ClusterAnalyzer init failed: {}", e);
            return;
        }
        if let Err(e) = analyzer.run().await {
            error!("ClusterAnalyzer error: {}", e);
        }
    });

    let risk_handle = tokio::spawn(async move {
        let mut risk = RiskManager::new(RiskManagerConfig::default(), mpsc::channel(100).0);
        if let Err(e) = risk.initialize().await {
            error!("RiskManager init failed: {}", e);
            return;
        }
        if let Err(e) = risk.run().await {
            error!("RiskManager error: {}", e);
        }
    });

    let learner_handle = tokio::spawn(async move {
        let mut learner = LearnerAgent::new(LearnerConfig::default());
        if let Err(e) = learner.initialize().await {
            error!("Learner init failed: {}", e);
            return;
        }
        if let Err(e) = learner.run().await {
            error!("Learner error: {}", e);
        }
    });

    let (event_sender, mut event_receiver) = mpsc::channel(100);
    let mut supervisor = SupervisorAgent::new(SupervisorConfig::default(), event_sender);
    supervisor.initialize().await.ok();

    let supervisor_handle = tokio::spawn(async move {
        if let Err(e) = supervisor.run().await {
            error!("Supervisor error: {}", e);
        }
    });

    // Event processing loop
    let event_handle = tokio::spawn(async move {
        while let Some(event) = event_receiver.recv().await {
            match event {
                SystemEvent::AgentFailed { agent_id, name, error } => {
                    error!("Agent {} ({}) failed: {}", name, agent_id, error);
                }
                SystemEvent::EmergencyStopTriggeredEvent { reason } => {
                    warn!("EMERGENCY STOP: {}", reason);
                }
                SystemEvent::RiskLimitHit { limit_type, value, limit } => {
                    warn!("Risk limit hit: {} = {} > {}", limit_type, value, limit);
                }
                _ => {}
            }
        }
    });

    // Start web server
    let app = Router::new()
        .route("/", get(serve_index))
        .route("/ws", get(ws_handler))
        .route("/api/state", get(get_state))
        .route("/api/trade", post(execute_trade))
        .route("/api/agents", get(get_agents))
        .route("/api/trades", get(get_trades))
        .route("/api/positions", get(get_positions))
        .route("/api/clusters", get(get_clusters))
        .route("/api/signals", get(get_signals))
        .route("/api/risk", get(get_risk))
        .route("/api/config", get(get_config))
        .route("/api/config", post(update_config))
        .nest_service("/assets", ServeDir::new("web/src"))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(app_state);

    let addr = SocketAddr::from(([0, 0, 0, 0], 8080));
    info!("Web server listening on http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await
        .context("Failed to bind to address")?;
    info!("Web server listening on http://{}", addr);

    axum::serve(listener, app).await
        .context("Web server failed")?;

    Ok(())
}

async fn run_bot(config_path: String) -> Result<()> {
    info!("Starting X2Y2 Autonomous Trading Bot");
    info!("Loading config from: {}", config_path);

    let config = Config::load(&config_path).unwrap_or_else(|_| {
        warn!("Config not found, using defaults");
        Config::default()
    });

    let memory = Arc::new(MemoryStore::new(&config.database.url).await?);

    let solana_client = Arc::new(SolanaClient::new(
        &config.rpc.primary_url,
        config.rpc.ws_url.as_deref(),
        load_keypair(&config)?,
        solana_sdk::commitment_config::CommitmentConfig::confirmed(),
    )?);

    let pump_fun_client = Arc::new(ExecPumpFunClient::new(
        solana_client.clone(),
        ExecPumpFunConfig::default(),
    ));

    let bundle_client = Arc::new(BundleClient::new(
        solana_client.clone(),
        BundleConfig::default(),
    ));

    let mut sniper = SniperAgent::new(
        SniperConfig::default(),
        mpsc::channel(100).0,
        Arc::new(AgentMemory::new(Uuid::new_v4())),
    );

    let mut cluster_detector = ClusterDetector::new(DetectorConfig::default());
    let cluster_detector = Arc::new(cluster_detector);

    let mut cluster_analyzer = ClusterAnalyzer::new(
        cluster_detector.clone(),
        AnalyzerConfig::default(),
    );

    let mut risk_manager = RiskManager::new(
        RiskManagerConfig::default(),
        mpsc::channel(100).0,
    );

    let mut learner = LearnerAgent::new(LearnerConfig::default());
    learner.initialize().await?;

    let (event_sender, mut event_receiver) = mpsc::channel(100);
    let mut supervisor = SupervisorAgent::new(SupervisorConfig::default(), event_sender);

    supervisor.register_agent(sniper.id(), "Sniper".to_string(), AgentType::SniperAuto, mpsc::channel(10).0).await?;
    supervisor.register_agent(cluster_detector.id(), "ClusterDetector".to_string(), AgentType::ClusterTrader, mpsc::channel(10).0).await?;
    supervisor.register_agent(cluster_analyzer.id(), "ClusterAnalyzer".to_string(), AgentType::ClusterTrader, mpsc::channel(10).0).await?;
    supervisor.register_agent(risk_manager.id(), "RiskManager".to_string(), AgentType::RiskManager, mpsc::channel(10).0).await?;
    supervisor.register_agent(learner.id(), "Learner".to_string(), AgentType::Learner, mpsc::channel(10).0).await?;

    sniper.initialize().await?;
    cluster_detector.initialize().await?;
    cluster_analyzer.initialize().await?;
    risk_manager.initialize().await?;
    learner.initialize().await?;
    supervisor.initialize().await?;

    let sniper_handle = tokio::spawn(async move {
        if let Err(e) = sniper.run().await {
            error!("Sniper error: {}", e);
        }
    });

    let cluster_detector_handle = tokio::spawn(async move {
        if let Err(e) = cluster_detector.run().await {
            error!("Cluster detector error: {}", e);
        }
    });

    let cluster_analyzer_handle = tokio::spawn(async move {
        if let Err(e) = cluster_analyzer.run().await {
            error!("Cluster analyzer error: {}", e);
        }
    });

    let risk_handle = tokio::spawn(async move {
        if let Err(e) = risk_manager.run().await {
            error!("Risk manager error: {}", e);
        }
    });

    let learner_handle = tokio::spawn(async move {
        if let Err(e) = learner.run().await {
            error!("Learner error: {}", e);
        }
    });

    let (event_sender, mut event_receiver) = mpsc::channel(100);
    let mut supervisor = SupervisorAgent::new(SupervisorConfig::default(), event_sender);
    supervisor.initialize().await?;

    let supervisor_handle = tokio::spawn(async move {
        if let Err(e) = supervisor.run().await {
            error!("Supervisor error: {}", e);
        }
    });

    let event_handle = tokio::spawn(async move {
        while let Some(event) = event_receiver.recv().await {
            match event {
                SystemEvent::AgentFailed { agent_id, name, error } => {
                    error!("Agent {} ({}) failed: {}", name, agent_id, error);
                }
                SystemEvent::EmergencyStopTriggeredEvent { reason } => {
                    warn!("EMERGENCY STOP: {}", reason);
                }
                SystemEvent::RiskLimitHit { limit_type, value, limit } => {
                    warn!("Risk limit hit: {} = {} > {}", limit_type, value, limit);
                }
                _ => {}
            }
        }
    });

    tokio::select! {
        _ = sniper_handle => {},
        _ = cluster_detector_handle => {},
        _ = cluster_analyzer_handle => {},
        _ = risk_handle => {},
        _ = learner_handle => {},
        _ = supervisor_handle => {},
        _ = event_handle => {},
    }

    Ok(())
}

async fn run_web_server(config_path: String) -> Result<()> {
    info!("Starting X2Y2 Web Server");

    let config = Config::load(&config_path).unwrap_or_else(|_| Config::default());

    let app = Router::new()
        .route("/", get(serve_index))
        .route("/ws", get(ws_handler))
        .route("/api/state", get(get_state))
        .route("/api/trade", post(execute_trade))
        .nest_service("/assets", ServeDir::new("web/src"))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(AppState {
        });

    let addr = SocketAddr::from(([127, 0, 0, 1], config.web_ui.port));
    info!("Web server listening on http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

async fn serve_index() -> impl IntoResponse {
    match WebAssets::get("index.html") {
        Some(content) => Html(std::str::from_utf8(&content.data).unwrap_or("")).into_response(),
        None => (StatusCode::NOT_FOUND, "index.html not found").into_response(),
    }
}

async fn ws_handler(ws: WebSocketUpgrade, State(state): State<AppState>) -> impl IntoResponse {
    ws.on_upgrade(|socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: AppState) {
    // Handle WebSocket connections
}

async fn get_state(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({}))
}

async fn execute_trade(State(state): State<AppState>, Json(req): Json<TradeRequest>) -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok" }))
}

async fn get_agents(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({}))
}

async fn get_trades(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({}))
}

async fn get_positions(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({}))
}

async fn get_clusters(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({}))
}

async fn get_signals(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({}))
}

async fn get_risk(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({}))
}

async fn get_config(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({}))
}

async fn update_config(State(state): State<AppState>, Json(req): Json<serde_json::Value>) -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok" }))
}

async fn execute_trade(State(state): State<AppState>, Json(req): Json<TradeRequest>) -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok" }))
}

#[derive(Clone)]
struct AppState {
    memory: Arc<MemoryStore>,
    sniper: Arc<tokio::sync::RwLock<SniperAgent>>,
    cluster_detector: Arc<ClusterDetector>,
    cluster_analyzer: Arc<tokio::sync::RwLock<ClusterAnalyzer>>,
    risk_manager: Arc<tokio::sync::RwLock<RiskManager>>,
    learner: Arc<tokio::sync::RwLock<LearnerAgent>>,
    supervisor: Arc<tokio::sync::RwLock<SupervisorAgent>>,
}

async fn validate_config(config_path: String) -> Result<()> {
    let config = Config::load(&config_path)?;
    info!("Configuration valid!");
    info!("Mode: {:?}", config.trading.mode);
    info!("Target profit: {} SOL", config.trading.target_profit_sol);
    Ok(())
}

async fn show_status(config_path: String) -> Result<()> {
    let config = Config::load(&config_path).unwrap_or_else(|_| Config::default());
    println!("X2Y2 Bot Status");
    println!("===============");
    println!("Mode: {:?}", config.trading.mode);
    println!("Target profit: {} SOL", config.trading.target_profit_sol);
    println!("RPC: {}", config.rpc.primary_url);
    Ok(())
}

async fn export_data(config_path: String, output: String) -> Result<()> {
    let config = Config::load(&config_path).unwrap_or_else(|_| Config::default());
    let memory = MemoryStore::new(&config.database.url).await?;
    let stats = memory.get_trading_stats(None).await?;
    let json = serde_json::to_string_pretty(&stats)?;
    std::fs::write(output, json)?;
    println!("Exported to {}", output);
    Ok(())
}

fn load_keypair(config: &Config) -> Result<Keypair> {
    if let Some(key) = &config.wallet.private_key_base64 {
        let bytes = base64::decode(key)?;
        Ok(Keypair::from_bytes(&bytes)?)
    } else if let Some(path) = &config.wallet.keypair_path {
        let content = std::fs::read_to_string(path)?;
        let bytes: Vec<u8> = serde_json::from_str(&content)?;
        Ok(Keypair::from_bytes(&bytes)?)
    } else {
        Err(anyhow::anyhow!("No keypair configured"))
    }
}