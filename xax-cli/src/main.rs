//! X2Y2 Trading Bot - Command Line Interface with TUI
//!
//! Features:
//! - Terminal UI with real-time monitoring
//! - Trade execution (buy/sell)
//! - Bundle management
//! - Watch mode

use anyhow::{anyhow, Result};
use clap::{Parser, Subcommand};
use console::style;
use dirs;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::io;
use tokio::sync::RwLock;
use tracing::{error, info, warn, Level};
use tracing_subscriber::{fmt, EnvFilter};

use xax_bot_core::*;
use xax_pumpfun_client::PumpFunClient;
use xax_strategy::StrategyConfig;

mod tui;
use tui::{App as TuiApp, Mode};

/// X2Y2 Trading Bot CLI
#[derive(Parser)]
#[command(name = "xax-bot")]
#[command(version = "0.1.0")]
#[command(author = "X2Y2 Team")]
#[command(about = "Memecoin trading bot UI for pump.fun with MEV support")]
struct Cli {
    /// Custom config file path
    #[arg(short, long, value_name = "PATH")]
    config: Option<PathBuf>,

    /// RPC URL
    #[arg(short, long, value_name = "URL")]
    rpc_url: Option<String>,

    /// Private key (base64 encoded 64-byte array)
    #[arg(long, value_name = "KEY")]
    private_key: Option<String>,

    /// Run in watch mode (CLI only, no auto-trading)
    #[arg(long)]
    watch: bool,

    /// Enable auto-buy mode
    #[arg(long)]
    auto: bool,

    /// Disable all trading
    #[arg(long, action = clap::ArgAction::SetTrue)]
    no_trade: bool,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Run the trading bot with TUI
    Run,

    /// Send a buy transaction
    Buy {
        /// Token address
        token: String,

        /// Amount in SOL
        #[arg(value_name = "AMOUNT")]
        amount: f64,
    },

    /// Send a sell transaction
    Sell {
        /// Token address
        token: String,

        /// Amount in tokens (optional, -1 for sell all)
        #[arg(value_name = "TOKENS", default_value = "-1")]
        amount: i64,
    },

    /// List recent trades
    Trades,

    /// Show position status
    Status,
}

pub struct AppState {
    /// Bot configuration
    config: BotConfig,
    /// Pump.fun client
    pumpfun_client: Option<PumpFunClient>,
    /// Active trades (protected for async access)
    active_trades: RwLock<Vec<Trade>>,
    /// Token list
    token_list: RwLock<std::collections::HashSet<String>>,
}

impl AppState {
    pub fn new(config: BotConfig) -> Self {
        Self {
            config,
            pumpfun_client: None,
            active_trades: RwLock::new(Vec::new()),
            token_list: RwLock::new(std::collections::HashSet::new()),
        }
    }

    pub async fn initialize(&mut self) -> Result<()> {
        info!("Initializing X2Y2 bot UI...");

        let keypair = self.load_wallet()?;

        let rpc_url = self
            .rpc_url()
            .ok_or_else(|| anyhow!("No RPC URL provided. Use --rpc-url or set XAX_RPC_URL"))?;

        info!("Using RPC endpoint: {}", rpc_url);

        // Initialize pump.fun client
        self.pumpfun_client = Some(PumpFunClient::new(keypair, rpc_url).await?);

        Ok(())
    }

    fn load_wallet(&self) -> Result<solana_sdk::signer::Keypair> {
        if let Some(key) = &self.config.private_key {
            let key_bytes = base64::decode(key)?
                .try_into()
                .map_err(|_| anyhow!("Invalid private key length"))?;
            return solana_sdk::signer::Keypair::from_bytes(&key_bytes)
                .map_err(|e| anyhow!("Invalid keypair: {}", e));
        }

        // Try to load from default keypair file
        let default_path = dirs::config_dir()
            .map(|d| d.join("solana/id.json"))
            .ok();

        if let Some(path) = default_path {
            if path.exists() {
                let content = std::fs::read_to_string(&path)?;
                let key: Vec<u8> = serde_json::from_str(&content)?;
                return solana_sdk::signer::Keypair::from_bytes(&key)
                    .map_err(|e| anyhow!("Invalid keypair: {}", e));
            }
        }

        Ok(solana_sdk::signer::Keypair::default())
    }

    fn rpc_url(&self) -> Option<String> {
        self.config.rpc_endpoints.first().cloned()
    }

    pub async fn execute_buy(&self, token: &str, amount_sol: f64) -> Result<Trade> {
        let client = self.pumpfun_client.as_ref()
            .ok_or_else(|| anyhow!("Pump.fun client not initialized"))?;

        let result = client.buy_tokens(token.to_string(), amount_sol).await?;

        let trade = Trade::new(
            uuid::Uuid::new_v4().to_string(),
            result.token_address.clone(),
            result.trade_type,
            result.amount,
            result.amount_sol,
        );

        let mut trades = self.active_trades.write().await;
        trades.push(trade.clone());

        info!("Buy executed: {} tokens for {} SOL", result.amount, amount_sol);

        Ok(trade)
    }

    pub async fn execute_sell(&self, token: &str, amount_tokens: i64) -> Result<Trade> {
        let client = self.pumpfun_client.as_ref()
            .ok_or_else(|| anyhow!("Pump.fun client not initialized"))?;

        let amount = if amount_tokens < 0 {
            1_000_000 // Placeholder
        } else {
            amount_tokens as u64
        };

        let result = client.sell_tokens(token.to_string(), amount).await?;

        let mut trades = self.active_trades.write().await;
        if let Some(trade) = trades.iter_mut().find(|t| t.token_address == token) {
            trade.finalize_success(Some("Sell executed".to_string()));
        }

        Ok(result.into())
    }

    pub async fn get_trades(&self) -> Vec<Trade> {
        self.active_trades.read().await.clone()
    }
}

fn setup_logging() {
    let filter = EnvFilter::from_default_env()
        .add_directive(if cfg!(debug_assertions) {
            Level::DEBUG.into()
        } else {
            Level::INFO.into()
        });

    fmt().with_env_filter(filter).init();
}

fn load_config(config_path: Option<&PathBuf>) -> Result<BotConfig> {
    let default_path = dirs::config_dir()
        .map(|d| d.join("xax-bot").join("config.json"));

    let config_file = config_path
        .or_else(|| default_path.as_deref())
        .ok_or_else(|| anyhow!("No config file found. Use --config to specify."))?;

    if !config_file.exists() {
        warn!("Config file not found at {:?}, creating default", config_file);
        let default_config = BotConfig::default();
        if let Some(parent) = config_file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        serde_json::to_string_pretty(&default_config)?;
        std::fs::write(config_file, serde_json::to_string_pretty(&default_config)?)?;
        return Ok(default_config);
    }

    let content = std::fs::read_to_string(&config_file)?;
    let config: BotConfig = serde_json::from_str(&content)?;

    Ok(config)
}

fn print_status(trades: &[Trade], stats: &BotStats) {
    println!("\n{}", style("=== X2Y2 Bot Status ===").bold());
    println!();
    println!("  Trades: {}", stats.total_trades);
    println!("  Volume: {:.3} SOL", stats.total_volume);
    println!("  Positions: {}", stats.position_count);
    println!("  Profit: {:.6} SOL", stats.total_profit);

    if !trades.is_empty() {
        println!("\n{}", style("Active Positions:").bold());
        for trade in trades {
            println!("  {} -> {:?}", trade.token_address[..10].as_str(), trade.status);
        }
    }
    println!();
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    setup_logging();

    let config = load_config(cli.config.as_deref())?;
    let mut state = AppState::new(config);
    state.initialize().await?;

    // TUI mode
    if cli.watch || cli.command.is_none() {
        return run_tui_mode(state).await;
    }

    match cli.command {
        Some(Commands::Buy { token, amount }) => {
            state.execute_buy(&token, amount).await?;
            println!("✓ Buy transaction sent: {}", token);
        }
        Some(Commands::Sell { token, amount }) => {
            state.execute_sell(&token, amount).await?;
            println!("✓ Sell transaction sent: {}", token);
        }
        Some(Commands::Trades) => {
            let trades = state.get_trades().await;
            println!("\n{:5} | {:10} | {:10} | {:10}", "ID", "Token", "Type", "Status");
            println!("{}", "-".repeat(50));
            for trade in &trades {
                println!("{:5} | {:10} | {:10} | {:?}",
                    trade.id[..8].to_string(),
                    trade.token_address,
                    format!("{:?}", trade.trade_type),
                    trade.status
                );
            }
        }
        Some(Commands::Status) => {
            let trades = state.get_trades().await;
            let stats = BotStats {
                total_trades: trades.len() as u64,
                total_profit: 0.0,
                total_volume: 0.0,
                position_count: trades.len(),
            };
            print_status(&trades, &stats);
        }
        _ => {}
    }

    Ok(())
}

async fn run_tui_mode(state: AppState) -> Result<()> {
    use ratatui::backend::CrosstermBackend;
    use ratatui::Terminal;

    let mut app = TuiApp::new();
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;

    loop {
        let trades = state.get_trades().await;
        let _stats = BotStats {
            total_trades: trades.len() as u64,
            total_profit: 0.0,
            total_volume: 0.0,
            position_count: trades.len(),
        };

        app.run(&mut terminal)?;

        if app.should_quit {
            break;
        }
    }

    Ok(())
}