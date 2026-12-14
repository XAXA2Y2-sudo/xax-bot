//! Configuration management for X2Y2 trading system

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// Main configuration for the trading system
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub wallet: WalletConfig,
    pub rpc: RpcConfig,
    pub trading: TradingConfig,
    pub risk: RiskParameters,
    pub learning: LearningConfig,
    pub bundles: BundleConfig,
    pub clusters: ClusterConfig,
    pub database: DatabaseConfig,
    pub web_ui: WebUiConfig,
    pub logging: LoggingConfig,
    pub metrics: MetricsConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            wallet: WalletConfig::default(),
            rpc: RpcConfig::default(),
            trading: TradingConfig::default(),
            risk: RiskParameters::default(),
            learning: LearningConfig::default(),
            bundles: BundleConfig::default(),
            clusters: ClusterConfig::default(),
            database: DatabaseConfig::default(),
            web_ui: WebUiConfig::default(),
            logging: LoggingConfig::default(),
            metrics: MetricsConfig::default(),
        }
    }
}

/// Wallet configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletConfig {
    pub keypair_path: Option<String>,
    pub private_key_base64: Option<String>,
    pub rpc_url: String,
    pub ws_url: Option<String>,
    pub commitment: String,
}

impl Default for WalletConfig {
    fn default() -> Self {
        Self {
            keypair_path: None,
            private_key_base64: None,
            rpc_url: "http://127.0.0.1:8899".to_string(),
            ws_url: Some("ws://127.0.0.1:8900".to_string()),
            commitment: "confirmed".to_string(),
        }
    }
}

/// RPC configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcConfig {
    pub primary_url: String,
    pub fallback_urls: Vec<String>,
    pub ws_url: String,
    pub commitment: String,
    pub timeout_secs: u64,
    pub max_retries: u32,
    pub retry_delay_ms: u64,
}

impl Default for RpcConfig {
    fn default() -> Self {
        Self {
            primary_url: "http://127.0.0.1:8899".to_string(),
            fallback_urls: vec![],
            ws_url: "ws://127.0.0.1:8900".to_string(),
            commitment: "confirmed".to_string(),
            timeout_secs: 30,
            max_retries: 3,
            retry_delay_ms: 1000,
        }
    }
}

/// Trading configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradingConfig {
    pub mode: TradingMode,
    pub target_profit_sol: f64,
    pub max_concurrent_positions: usize,
    pub position_size_sol: f64,
    pub min_buy_threshold_p10d: u64,
    pub max_buy_threshold_p10d: u64,
    pub sell_threshold_p10d: u64,
    pub min_liquidity_sol: f64,
    pub min_holder_count: u32,
    pub max_holder_count: u32,
    pub enable_auto_snipe: bool,
    pub enable_cluster_trading: bool,
    pub min_cluster_strength: f64,
    pub max_position_duration_hours: u64,
    pub scan_interval_secs: u64,
    pub price_update_interval_secs: u64,
}

impl Default for TradingConfig {
    fn default() -> Self {
        Self {
            mode: TradingMode::Paper,
            target_profit_sol: 1000.0,
            max_concurrent_positions: 5,
            position_size_sol: 0.5,
            min_buy_threshold_p10d: 10,
            max_buy_threshold_p10d: 100,
            sell_threshold_p10d: 1000,
            min_liquidity_sol: 5.0,
            min_holder_count: 50,
            max_holder_count: 5000,
            enable_auto_snipe: true,
            enable_cluster_trading: true,
            min_cluster_strength: 0.6,
            max_position_duration_hours: 24,
            scan_interval_secs: 30,
            price_update_interval_secs: 5,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TradingMode {
    Paper,
    Live,
}

/// Risk parameters
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskParameters {
    pub max_position_size_sol: f64,
    pub max_total_exposure_sol: f64,
    pub max_concurrent_positions: usize,
    pub stop_loss_pct: f64,
    pub take_profit_levels: Vec<f64>,
    pub max_daily_loss_sol: f64,
    pub max_drawdown_pct: f64,
    pub max_position_duration_hours: u64,
    pub min_liquidity_sol: f64,
    pub max_slippage_bps: u16,
    pub emergency_exit_threshold: f64,
    pub max_position_duration_hours: u64,
    pub max_daily_trades: u32,
    pub cooldown_after_loss_secs: u64,
}

impl Default for RiskParameters {
    fn default() -> Self {
        Self {
            max_position_size_sol: 1.0,
            max_total_exposure_sol: 10.0,
            max_concurrent_positions: 5,
            stop_loss_pct: 15.0,
            take_profit_levels: vec![30.0, 50.0, 100.0, 200.0],
            max_daily_loss_sol: 2.0,
            max_drawdown_pct: 20.0,
            max_position_duration_hours: 24,
            min_liquidity_sol: 5.0,
            max_slippage_bps: 500,
            emergency_exit_threshold: -50.0,
            max_position_duration_hours: 24,
            max_daily_trades: 50,
            cooldown_after_loss_secs: 300,
        }
    }
}

/// Bundle configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleConfig {
    pub use_jito: bool,
    pub use_bloxroute: bool,
    pub jito_url: String,
    pub jito_tip_lamports: u64,
    pub bloxroute_url: Option<String>,
    pub bloxroute_auth_header: Option<String>,
    pub max_bundle_size: usize,
    pub tip_lamports: u64,
    pub bundle_timeout_secs: u64,
}

impl Default for BundleConfig {
    fn default() -> Self {
        Self {
            use_jito: true,
            use_bloxroute: false,
            jito_url: "https://mainnet.block-engine.jito.wtf".to_string(),
            jito_tip_lamports: 10000,
            bloxroute_url: None,
            bloxroute_auth_header: None,
            max_bundle_size: 5,
            tip_lamports: 10000,
            bundle_timeout_secs: 30,
        }
    }
}

/// Cluster detection configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterConfig {
    pub enabled: bool,
    pub min_cluster_strength: f64,
    pub min_tokens_per_cluster: usize,
    pub max_cluster_age_hours: u64,
    pub similarity_threshold: f64,
    pub scan_interval_secs: u64,
    pub keywords: Vec<String>,
    pub blacklist: Vec<String>,
}

impl Default for ClusterConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            min_cluster_strength: 0.6,
            min_tokens_per_cluster: 3,
            max_cluster_age_hours: 48,
            similarity_threshold: 0.7,
            scan_interval_secs: 300,
            keywords: vec![
                "ai", "gpt", "llm", "agent", "bot", "meme", "pepe", "doge", "shib",
                "moon", "gem", "alpha", "beta", "gamma", "delta", "omega",
                "sol", "eth", "btc", "defi", "nft", "game", "meta", "web3",
            ],
            blacklist: vec!["scam", "rug", "honeypot", "fake"],
        }
    }
}

/// Database configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseConfig {
    pub url: String,
    pub max_connections: u32,
    pub min_connections: u32,
    pub connect_timeout_secs: u64,
    pub idle_timeout_secs: u64,
    pub max_lifetime_secs: u64,
    pub run_migrations: bool,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            url: "sqlite://xax.db?mode=rwc".to_string(),
            max_connections: 10,
            min_connections: 1,
            connect_timeout_secs: 30,
            idle_timeout_secs: 600,
            max_lifetime_secs: 3600,
            run_migrations: true,
        }
    }
}

/// Web UI configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebUiConfig {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub ws_path: String,
    pub static_path: String,
    pub enable_cors: bool,
    pub cors_origins: Vec<String>,
}

impl Default for WebUiConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            host: "0.0.0.0".to_string(),
            port: 8080,
            ws_path: "/ws".to_string(),
            static_path: "web/src".to_string(),
            enable_cors: true,
            cors_origins: vec!["*".to_string()],
        }
    }
}

/// Logging configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggingConfig {
    pub level: String,
    pub format: LogFormat,
    pub file_path: Option<PathBuf>,
    pub max_file_size_mb: u64,
    pub max_files: u32,
    pub include_timestamp: bool,
    pub include_thread_id: bool,
    pub include_file_line: bool,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            level: "info".to_string(),
            format: LogFormat::Json,
            file_path: Some(PathBuf::from("logs/xax.log")),
            max_file_size_mb: 100,
            max_files: 10,
            include_timestamp: true,
            include_thread_id: true,
            include_file_line: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LogFormat {
    Json,
    Text,
    Compact,
}

/// Metrics configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricsConfig {
    pub enabled: bool,
    pub prometheus_enabled: bool,
    pub prometheus_port: u16,
    pub export_interval_secs: u64,
    pub histogram_buckets: Vec<f64>,
}

impl Default for MetricsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            prometheus_enabled: false,
            prometheus_port: 9090,
            export_interval_secs: 60,
            histogram_buckets: vec![
                0.001, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
            ],
        }
    }
}

impl Config {
    /// Load configuration from file
    pub fn load(path: &str) -> anyhow::Result<Self> {
        let content = std::fs::read_to_string(path)?;
        let config: Config = serde_yaml::from_str(&content)?;
        Ok(config)
    }

    /// Save configuration to file
    pub fn save(&self, path: &str) -> anyhow::Result<()> {
        let content = serde_yaml::to_string(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }

    /// Load from environment with defaults
    pub fn from_env() -> Self {
        let mut config = Config::default();

        if let Ok(val) = std::env::var("XAX_RPC_URL") {
            config.rpc.primary_url = val;
        }
        if let Ok(val) = std::env::var("XAX_WS_URL") {
            config.rpc.ws_url = val;
        }
        if let Ok(val) = std::env::var("XAX_PRIVATE_KEY") {
            wallet.private_key_base64 = Some(val);
        }
        if let Ok(val) = std::env::var("XAX_MODE") {
            config.trading.mode = match val.as_str() {
                "live" => TradingMode::Live,
                _ => TradingMode::Paper,
            };
        }
        if let Ok(val) = std::env::var("XAX_TARGET_PROFIT") {
            config.trading.target_profit_sol = val.parse().unwrap_or(1000.0);
        }
        if let Ok(val) = std::env::var("XAX_WEB_PORT") {
            config.web_ui.port = val.parse().unwrap_or(8080);
        }
        if let Ok(val) = std::env::var("XAX_DB_URL") {
            config.database.url = val;
        }

        config
    }
}