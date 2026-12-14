//! X2Y2 Bot - Trading Bot with Web UI

use anyhow::Result;
use axum::{
    extract::{ws::{WebSocket, WebSocketUpgrade, Message}, State},
    http::StatusCode,
    response::{Html, IntoResponse},
    routing::{get, post},
    Router, Json,
};
use futures::{SinkExt, StreamExt};
use rand::Rng;
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use solana_sdk::{signature::Keypair, signer::Signer};
use std::{net::SocketAddr, sync::Arc, time::{Duration, SystemTime, UNIX_EPOCH}};
use tokio::{sync::{broadcast, RwLock}, time::interval};
use tower_http::{cors::CorsLayer, services::ServeDir, trace::TraceLayer};
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

#[derive(RustEmbed)]
#[folder = "web/src/"]
struct Assets;

#[derive(Clone, Serialize, Deserialize)]
struct Trade {
    id: String,
    token: String,
    #[serde(rename = "type")]
    trade_type: String,
    amount: u64,
    signature: String,
    status: String,
    timestamp: u64,
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct BotStats {
    total_balance: u64,
    open_positions: usize,
    today_pnl: i64,
    total_volume: u64,
    win_rate: f64,
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct Wallet {
    address: String,
    balance: u64,
}

#[derive(Serialize, Deserialize, Clone)]
struct Activity {
    #[serde(rename = "type")]
    activity_type: String,
    token: String,
    amount: u64,
    timestamp: u64,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(tag = "type")]
enum ServerMessage {
    State { payload: ServerState },
    TradeUpdate { payload: Trade },
    StatsUpdate { payload: BotStats },
    WalletUpdate { payload: Wallet },
    Error { payload: String },
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct ServerState {
    trades: Vec<Trade>,
    stats: BotStats,
    wallet: Wallet,
    activities: Vec<Activity>,
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum ClientMessage {
    GetState,
    ExecuteTrade { payload: TradeRequest },
}

#[derive(Deserialize)]
struct TradeRequest {
    #[serde(rename = "type")]
    trade_type: String,
    token: String,
    amount: f64,
    slippage: f64,
    priority_fee: u64,
}

struct AppState {
    trades: RwLock<Vec<Trade>>,
    stats: RwLock<BotStats>,
    wallet: RwLock<Wallet>,
    activities: RwLock<Vec<Activity>>,
    tx: broadcast::Sender<ServerMessage>,
    keypair: Keypair,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::from_default_env().add_directive("xax_bot=info".parse()?)
        )
        .init();

    let keypair = Keypair::new();
    let wallet_address = keypair.pubkey().to_string();

    let wallet = Wallet {
        address: wallet_address.clone(),
        balance: 10_000_000_000, // 10 SOL for demo
    };

    let state = Arc::new(AppState {
        trades: RwLock::new(Vec::new()),
        stats: RwLock::new(BotStats::default()),
        wallet: RwLock::new(wallet),
        activities: RwLock::new(Vec::new()),
        tx: broadcast::channel(100).0,
        keypair,
    });

    // Start background tasks
    let state_clone = state.clone();
    tokio::spawn(async move {
        run_price_updates(state_clone).await;
    });

    let state_clone = state.clone();
    tokio::spawn(async move {
        run_mock_trades(state_clone).await;
    });

    let app = Router::new()
        .route("/", get(serve_index))
        .route("/ws", get(ws_handler))
        .route("/api/trade", post(execute_trade))
        .route("/api/state", get(get_state))
        .nest_service("/assets", ServeDir::new("web/src"))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], 8080));
    println!("🚀 X2Y2 Bot Web UI running at http://{}", addr);
    println!("   Connect your browser to http://127.0.0.1:8080");

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

async fn serve_index() -> impl IntoResponse {
    match Assets::get("index.html") {
        Some(content) => {
            let html = std::str::from_utf8(content.data.as_ref()).unwrap_or("");
            Html(html.to_string()).into_response()
        }
        None => (StatusCode::NOT_FOUND, "index.html not found").into_response(),
    }
}

async fn ws_handler(ws: WebSocketUpgrade, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    ws.on_upgrade(|socket| handle_socket(socket, state))
}

async fn handle_socket(socket: axum::extract::ws::WebSocket, state: Arc<AppState>) {
    let mut rx = state.tx.subscribe();

    // Send initial state
    let initial_state = get_server_state(&state).await;
    let mut socket = socket;

    if let Ok(msg) = serde_json::to_string(&ServerMessage::State { payload: initial_state }) {
        let _ = socket.send(axum::extract::ws::Message::Text(msg)).await;
    }

    // Handle incoming messages and broadcast updates
    let mut socket = socket;
    loop {
        tokio::select! {
            Some(Ok(msg)) = socket.next() => {
                if let axum::extract::ws::Message::Text(text) = msg {
                    if let Ok(client_msg) = serde_json::from_str::<ClientMessage>(&text) {
                        match client_msg {
                            ClientMessage::GetState => {
                                let state_data = get_server_state(&state).await;
                                if let Ok(msg) = serde_json::to_string(&ServerMessage::State { payload: state_data }) {
                                    let _ = socket.send(axum::extract::ws::Message::Text(msg)).await;
                                }
                            }
                            ClientMessage::ExecuteTrade { payload } => {
                                let _ = execute_trade_internal(state.clone(), payload).await;
                            }
                        }
                    }
                }
            }
            Ok(server_msg) = rx.recv() => {
                if let Ok(msg) = serde_json::to_string(&server_msg) {
                    if socket.send(axum::extract::ws::Message::Text(msg)).await.is_err() {
                        break;
                    }
                }
            }
            else => break,
        }
    }
}

async fn get_server_state(state: &AppState) -> ServerState {
    ServerState {
        trades: state.trades.read().await.clone(),
        stats: state.stats.read().await.clone(),
        wallet: state.wallet.read().await.clone(),
        activities: state.activities.read().await.clone(),
    }
}

async fn get_state(State(state): State<Arc<AppState>>) -> Json<ServerState> {
    Json(get_server_state(&state).await)
}

async fn execute_trade(State(state): State<Arc<AppState>>, Json(req): Json<TradeRequest>) -> impl IntoResponse {
    match execute_trade_internal(state, req).await {
        Ok(trade) => Json(trade).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn execute_trade_internal(state: Arc<AppState>, req: TradeRequest) -> Result<Trade> {
    let trade_type = req.trade_type.to_lowercase();
    let is_buy = trade_type == "buy";

    let amount_lamports = (req.amount * 1_000_000_000.0) as u64;
    let trade = Trade {
        id: Uuid::new_v4().to_string(),
        token: req.token.clone(),
        trade_type: if is_buy { "Buy".to_string() } else { "Sell".to_string() },
        amount: amount_lamports,
        signature: format!("sig_{}", Uuid::new_v4().to_string().replace("-", "")),
        status: "Pending".to_string(),
        timestamp: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
    };

    // Add to trades
    state.trades.write().await.push(trade.clone());

    // Add activity
    let activity = Activity {
        activity_type: if is_buy { "Buy" } else { "Sell" }.to_string(),
        token: req.token,
        amount: amount_lamports,
        timestamp: trade.timestamp,
    };
    state.activities.write().await.push(activity.clone());

    // Update stats
    {
        let mut stats = state.stats.write().await;
        stats.total_volume += amount_lamports;
        if is_buy {
            stats.open_positions += 1;
        } else if stats.open_positions > 0 {
            stats.open_positions -= 1;
        }
    }

    // Broadcast updates
    let _ = state.tx.send(ServerMessage::TradeUpdate { payload: trade.clone() });
    let _ = state.tx.send(ServerMessage::StatsUpdate { payload: state.stats.read().await.clone() });
    let _ = state.tx.send(ServerMessage::WalletUpdate { payload: state.wallet.read().await.clone() });

    // Simulate confirmation after a delay
    let state_clone = state.clone();
    let trade_id = trade.id.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let mut trades = state_clone.trades.write().await;
        if let Some(t) = trades.iter_mut().find(|t| t.id == trade_id) {
            t.status = "Confirmed".to_string();
        }
        let _ = state_clone.tx.send(ServerMessage::StatsUpdate { payload: state_clone.stats.read().await.clone() });
    });

    Ok(trade)
}

async fn run_price_updates(state: Arc<AppState>) {
    let mut interval = interval(Duration::from_secs(5));
    loop {
        interval.tick().await;
        let state_data = get_server_state(&state).await;
        let _ = state.tx.send(ServerMessage::State { payload: state_data });
    }
}

async fn run_mock_trades(state: Arc<AppState>) {
    let mut interval = interval(Duration::from_secs(15));
    let tokens = [
        "7GcV5uM5fJ6vXhK3wYqZtN9pL2mR8sV4nB",
        "9WzN3xP8kL1mQ7rT4yU6oI2pA5sD8fG1hJ",
        "4KjH8gF2dS6aZ9xC3vB5nM1qW7eR4tY8uI",
    ];

    loop {
        interval.tick().await;
        let should_trade = rand::thread_rng().gen_range(0.0..1.0) < 0.3;
        if should_trade {
            let token = tokens[rand::thread_rng().gen_range(0..tokens.len())];
            let amount = (rand::thread_rng().gen_range(0.05..0.55)) * 1_000_000_000.0;

            let trade = Trade {
                id: Uuid::new_v4().to_string(),
                token: token.to_string(),
                trade_type: if rand::thread_rng().gen_bool(0.5) { "Buy".to_string() } else { "Sell".to_string() },
                amount: amount as u64,
                signature: format!("sig_{}", Uuid::new_v4().to_string().replace("-", "")),
                status: "Confirmed".to_string(),
                timestamp: SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs(),
            };

            state.trades.write().await.push(trade.clone());

            let activity = Activity {
                activity_type: trade.trade_type.clone(),
                token: trade.token.clone(),
                amount: trade.amount,
                timestamp: trade.timestamp,
            };
            state.activities.write().await.push(activity.clone());

            let mut stats = state.stats.write().await;
            stats.total_volume += trade.amount;
            if trade.trade_type == "Buy" {
                stats.open_positions += 1;
            } else if stats.open_positions > 0 {
                stats.open_positions -= 1;
            }

            let _ = state.tx.send(ServerMessage::TradeUpdate { payload: trade });
            let _ = state.tx.send(ServerMessage::StatsUpdate { payload: stats.clone() });
        }
    }
}