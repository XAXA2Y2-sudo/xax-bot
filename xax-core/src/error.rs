//! Error types for X2Y2 trading system

use thiserror::Error;
use solana_sdk::signature::Signature;

/// Main error type for X2Y2
#[derive(Error, Debug)]
pub enum XaxError {
    #[error("Configuration error: {0}")]
    Config(String),

    #[error("RPC error: {0}")]
    Rpc(String),

    #[error("RPC timeout after {timeout_secs}s")]
    RpcTimeout { timeout_secs: u64 },

    #[error("RPC rate limited: {0}")]
    RpcRateLimited(String),

    #[error("WebSocket error: {0}")]
    WebSocket(String),

    #[error("WebSocket disconnected: {0}")]
    WebSocketDisconnected(String),

    #[error("Wallet error: {0}")]
    Wallet(String),

    #[error("Insufficient balance: have {have} SOL, need {need} SOL")]
    InsufficientBalance { have: f64, need: f64 },

    #[error("Trade execution failed: {0}")]
    TradeExecution(String),

    #[error("Trade simulation failed: {0}")]
    TradeSimulation(String),

    #[error("Transaction failed: {signature} - {reason}")]
    TransactionFailed { signature: String, reason: String },

    #[error("Transaction timeout: {signature}")]
    TransactionTimeout { signature: String },

    #[error("Bundle submission failed: {0}")]
    BundleSubmission(String),

    #[error("Bundle timeout: {bundle_id}")]
    BundleTimeout { bundle_id: String },

    #[error("Bundle rejected: {bundle_id} - {reason}")]
    BundleRejected { bundle_id: String, reason: String },

    #[error("Pump.fun error: {0}")]
    PumpFun(String),

    #[error("Token not found: {mint}")]
    TokenNotFound { mint: String },

    #[error("Bonding curve error: {0}")]
    BondingCurve(String),

    #[error("Slippage exceeded: expected {expected} bps, got {actual} bps")]
    SlippageExceeded { expected: u16, actual: u16 },

    #[error("Insufficient liquidity: have {have} SOL, need {need} SOL")]
    InsufficientLiquidity { have: f64, need: f64 },

    #[error("Token already graduated: {mint}")]
    TokenGraduated { mint: String },

    #[error("Cluster detection error: {0}")]
    ClusterDetection(String),

    #[error("Risk check failed: {0}")]
    RiskCheckFailed(String),

    #[error("Position limit exceeded: max {max}, current {current}")]
    PositionLimitExceeded { max: usize, current: usize },

    #[error("Position not found: {position_id}")]
    PositionNotFound { position_id: String },

    #[error("Risk limit exceeded: {limit_type} - {current} > {limit}")]
    RiskLimitExceeded { limit_type: String, current: f64, limit: f64 },

    #[error("Daily loss limit exceeded: {current} SOL > {limit} SOL")]
    DailyLossLimitExceeded { current: f64, limit: f64 },

    #[error("Drawdown limit exceeded: {current_pct}% > {limit_pct}%")]
    DrawdownLimitExceeded { current_pct: f64, limit_pct: f64 },

    #[error("Emergency exit triggered: {reason}")]
    EmergencyExit { reason: String },

    #[error("Stop loss triggered: {position_id} at {price}")]
    StopLossTriggered { position_id: String, price: f64 },

    #[error("Take profit triggered: {position_id} at level {level}")]
    TakeProfitTriggered { position_id: String, level: usize },

    #[error("Position duration exceeded: {hours}h > {max_hours}h")]
    DurationExceeded { hours: u64, max_hours: u64 },

    #[error("Learning error: {0}")]
    Learning(String),

    #[error("Model not found: {path}")]
    ModelNotFound { path: String },

    #[error("Model training failed: {0}")]
    ModelTrainingFailed(String),

    #[error("Insufficient training data: have {have}, need {need}")]
    InsufficientTrainingData { have: usize, need: usize },

    #[error("Database error: {0}")]
    Database(String),

    #[error("Migration failed: {0}")]
    MigrationFailed(String),

    #[error("Serialization error: {0}")]
    Serialization(String),

    #[error("Deserialization error: {0}")]
    Deserialization(String),

    #[error("Configuration error: {0}")]
    Configuration(String),

    #[error("WebSocket error: {0}")]
    WebSocketError(String),

    #[error("HTTP error: {status} - {body}")]
    HttpError { status: u16, body: String },

    #[error("Rate limited: retry after {retry_after_secs}s")]
    RateLimited { retry_after_secs: u64 },

    #[error("Authentication failed: {0}")]
    AuthenticationFailed(String),

    #[error("Authorization failed: {0}")]
    AuthorizationFailed(String),

    #[error("Not found: {resource}")]
    NotFound { resource: String },

    #[error("Already exists: {resource}")]
    AlreadyExists { resource: String },

    #[error("Invalid input: {field} - {reason}")]
    InvalidInput { field: String, reason: String },

    #[error("Timeout: {operation} after {timeout_secs}s")]
    Timeout { operation: String, timeout_secs: u64 },

    #[error("Cancelled: {operation}")]
    Cancelled { operation: String },

    #[error("Internal error: {0}")]
    Internal(String),

    #[error("Not implemented: {feature}")]
    NotImplemented { feature: String },

    #[error("Unavailable: {service}")]
    Unavailable { service: String },
}

/// Result type alias
pub type Result<T> = std::result::Result<T, XaxError>;

/// Convert from solana_client error
impl From<solana_client::client_error::ClientError> for XaxError {
    fn from(err: solana_client::client_error::ClientError) -> Self {
        XaxError::Rpc(err.to_string())
    }
}

/// Convert from solana_sdk signature error
impl From<solana_sdk::signature::SignatureError> for XaxError {
    fn from(err: solana_sdk::signature::SignatureError) -> Self {
        XaxError::Wallet(err.to_string())
    }
}

/// Convert from serde_json error
impl From<serde_json::Error> for XaxError {
    fn from(err: serde_json::Error) -> Self {
        XaxError::Serialization(err.to_string())
    }
}

/// Convert from serde_yaml error
impl From<serde_yaml::Error> for XaxError {
    fn from(err: serde_yaml::Error) -> Self {
        XaxError::Serialization(err.to_string())
    }
}

/// Convert from sqlx error
impl From<sqlx::Error> for XaxError {
    fn from(err: sqlx::Error) -> Self {
        XaxError::Database(err.to_string())
    }
}

/// Convert from reqwest error
impl From<reqwest::Error> for XaxError {
    fn from(err: reqwest::Error) -> Self {
        XaxError::HttpError {
            status: err.status().map(|s| s.as_u16()).unwrap_or(0),
            body: err.to_string(),
        }
    }
}

/// Convert from tungstenite error
impl From<tungstenite::Error> for XaxError {
    fn from(err: tungstenite::Error) -> Self {
        XaxError::WebSocketError(err.to_string())
    }
}

/// Convert from tokio_tungstenite error
impl From<tokio_tungstenite::tungstenite::Error> for XaxError {
    fn from(err: tokio_tungstenite::tungstenite::Error) -> Self {
        XaxError::WebSocketError(err.to_string())
    }
}

/// Convert from tokio::time::error::Elapsed
impl From<tokio::time::error::Elapsed> for XaxError {
    fn from(err: tokio::time::error::Elapsed) -> Self {
        XaxError::Timeout {
            operation: "unknown".to_string(),
            timeout_secs: 0,
        }
    }
}

/// Convert from std::io::Error
impl From<std::io::Error> for XaxError {
    fn from(err: std::io::Error) -> Self {
        XaxError::Internal(err.to_string())
    }
}

/// Convert from uuid::Error
impl From<uuid::Error> for XaxError {
    fn from(err: uuid::Error) -> Self {
        XaxError::Internal(err.to_string())
    }
}

/// Convert from chrono ParseError
impl From<chrono::ParseError> for XaxError {
    fn from(err: chrono::ParseError) -> Self {
        XaxError::Internal(err.to_string())
    }
}

/// Convert from bs58 decode error
impl From<bs58::decode::Error> for XaxError {
    fn from(err: bs58::decode::Error) -> Self {
        XaxError::Wallet(err.to_string())
    }
}

/// Convert from base64 decode error
impl From<base64::DecodeError> for XaxError {
    fn from(err: base64::DecodeError) -> Self {
        XaxError::Wallet(err.to_string())
    }
}

/// Convert from hex decode error
impl From<hex::FromHexError> for XaxError {
    fn from(err: hex::FromHexError) -> Self {
        XaxError::Internal(err.to_string())
    }
}

/// Convert from url::ParseError
impl From<url::ParseError> for XaxError {
    fn from(err: url::ParseError) -> Self {
        XaxError::Internal(err.to_string())
    }
}

/// Convert from bincode error
impl From<bincode::Error> for XaxError {
    fn from(err: bincode::Error) -> Self {
        XaxError::Serialization(err.to_string())
    }
}

/// Convert from tokio::sync::broadcast::error::RecvError
impl From<tokio::sync::broadcast::error::RecvError> for XaxError {
    fn from(err: tokio::sync::broadcast::error::RecvError) -> Self {
        XaxError::Internal(err.to_string())
    }
}

/// Convert from tokio::sync::mpsc::error::SendError
impl<T> From<tokio::sync::mpsc::error::SendError<T>> for XaxError {
    fn from(err: tokio::sync::mpsc::error::SendError<T>) -> Self {
        XaxError::Internal(err.to_string())
    }
}

/// Convert from tokio::sync::oneshot::error::RecvError
impl From<tokio::sync::oneshot::error::RecvError> for XaxError {
    fn from(err: tokio::sync::oneshot::error::RecvError) -> Self {
        XaxError::Internal(err.to_string())
    }
}

/// Convert from anyhow::Error
impl From<anyhow::Error> for XaxError {
    fn from(err: anyhow::Error) -> Self {
        XaxError::Internal(err.to_string())
    }
}

/// Helper trait for converting errors with context
pub trait ErrorContext<T> {
    fn context(self, msg: &str) -> Result<T>;
    fn with_context<F>(self, f: F) -> Result<T>
    where
        F: FnOnce() -> String;
}

impl<T, E> ErrorContext<T> for std::result::Result<T, E>
where
    E: Into<XaxError>,
{
    fn context(self, msg: &str) -> Result<T> {
        self.map_err(|e| e.into()).map_err(|e| XaxError::Internal(format!("{}: {}", msg, e)))
    }

    fn with_context<F>(self, f: F) -> Result<T>
    where
        F: FnOnce() -> String,
    {
        self.map_err(|e| e.into()).map_err(|e| XaxError::Internal(format!("{}: {}", f(), e)))
    }
}

/// Macro for creating internal errors with context
#[macro_export]
macro_rules! internal_err {
    ($($arg:tt)*) => {
        $crate::error::XaxError::Internal(format!($($arg)*))
    };
}

/// Macro for creating internal errors with context
#[macro_export]
macro_rules! internal_err_ctx {
    ($ctx:expr, $($arg:tt)*) => {
        $crate::error::XaxError::Internal(format!("{}: {}", $ctx, format!($($arg)*)))
    };
}