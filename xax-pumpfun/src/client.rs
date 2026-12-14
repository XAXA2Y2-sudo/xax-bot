//! Pump.fun high-level client

use anyhow::{anyhow, Result};
use solana_sdk::pubkey::Pubkey;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tracing::{debug, error, info, warn};

use xax_core::types::*;
use xax_core::constants::*;
use xax_core::constants::pump_fun::*;
use xax_core::constants::discriminators::*;
use xax_execution::{SolanaClient, PumpFunClient as ExecPumpFunClient, PumpFunConfig as ExecPumpFunConfig};
use xax_core::traits::*;

/// High-level Pump.fun client for trading
pub struct PumpFunClient {
    exec_client: ExecPumpFunClient,
    client: Arc<SolanaClient>,
    config: PumpFunClientConfig,
    semaphore: Arc<Semaphore>,
}

/// High-level configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PumpFunClientConfig {
    pub program_id: Pubkey,
    pub priority_fee_lamports: u64,
    pub slippage_bps: u16,
    pub compute_units: u32,
    pub use_jito_bundles: bool,
    pub jito_tip_lamports: u64,
    pub max_slippage_bps: u16,
    pub min_liquidity_sol: f64,
    pub min_holder_count: u32,
    pub max_holder_count: u32,
    pub max_concurrent_trades: usize,
    pub scan_interval_secs: u64,
    pub auto_sell_on_graduation: bool,
    pub graduation_slippage_bps: u16,
}

impl Default for PumpFunClientConfig {
    fn default() -> Self {
        Self {
            program_id: PUMP_FUN_PROGRAM_ID,
            priority_fee_lamports: 15000,
            slippage_bps: 500,
            compute_units: 200_000,
            use_jito_bundles: true,
            jito_tip_lamports: 15000,
            max_slippage_bps: 5000,
            min_liquidity_sol: 5.0,
            min_holder_count: 50,
            max_holder_count: 5000,
            max_concurrent_trades: 10,
            scan_interval_secs: 30,
            auto_sell_on_graduation: true,
            graduation_slippage_bps: 1000,
        }
    }
}

/// Pump.fun client
pub struct PumpFunClient {
    exec_client: Arc<ExecPumpFunClient>,
    client: Arc<SolanaClient>,
    config: PumpFunClientConfig,
    semaphore: Arc<Semaphore>,
    active_trades: Arc<tokio::sync::RwLock<std::collections::HashMap<Pubkey, TradeInfo>>>,
}

#[derive(Debug, Clone)]
struct TradeInfo {
    token_mint: Pubkey,
    entry_price: f64,
    amount_sol: f64,
    amount_tokens: u64,
    entry_time: chrono::DateTime<chrono::Utc>,
    stop_loss: Option<f64>,
    take_profit_levels: Vec<f64>,
    status: TradeStatus,
}

impl PumpFunClient {
    /// Create a new Pump.fun client
    pub fn new(
        exec_client: ExecPumpFunClient,
        client: Arc<SolanaClient>,
        config: PumpFunClientConfig,
    ) -> Self {
        Self {
            exec_client: Arc::new(exec_client),
            client,
            config,
            semaphore: Arc::new(Semaphore::new(10)),
            active_trades: Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::new())),
        }
    }

    /// Buy tokens on bonding curve
    pub async fn buy(
        &self,
        token_mint: &Pubkey,
        amount_sol: f64,
    ) -> Result<TradeResult> {
        let _permit = self.semaphore.acquire().await?;

        let result = self.exec_client.buy(token_mint, amount_sol, self.config.slippage_bps).await?;

        // Track the trade
        let trade_info = TradeInfo {
            token_mint: *token_mint,
            entry_price: result.price_sol_per_token,
            amount_sol: result.amount_sol,
            amount_tokens: result.amount_tokens,
            entry_time: chrono::Utc::now(),
            stop_loss: None,
            take_profit_levels: vec![30.0, 50.0, 100.0, 200.0],
            status: TradeStatus::Confirmed,
        };

        self.active_trades.write().insert(*token_mint, trade_info);

        Ok(result.into())
    }

    /// Sell tokens
    pub async fn sell(
        &self,
        token_mint: &Pubkey,
        amount_tokens: u64,
    ) -> Result<TradeResult> {
        let _permit = self.semaphore.acquire().await?;

        let result = self.exec_client.sell(token_mint, amount_tokens, self.config.slippage_bps).await?;

        // Remove from active trades
        self.active_trades.write().remove(token_mint);

        Ok(result.into())
    }

    /// Sell all tokens for a mint
    pub async fn sell_all(&self, token_mint: &Pubkey) -> Result<TradeResult> {
        let _permit = self.semaphore.acquire().await?;

        // Get token balance
        let balance = self.get_token_balance(token_mint).await?;

        if balance == 0 {
            return Err(anyhow::anyhow!("No balance to sell"));
        }

        let result = self.sell(token_mint, balance).await?;

        self.active_trades.write().remove(token_mint);

        Ok(result)
    }

    /// Get token balance
    pub async fn get_token_balance(&self, token_mint: &Pubkey) -> Result<u64> {
        self.client.get_token_balance(token_mint).await
    }

    /// Check if token is graduated
    pub async fn is_graduated(&self, token_mint: &Pubkey) -> Result<bool> {
        self.exec_client.is_graduated(token_mint).await
    }

    /// Get token price
    pub async fn get_price(&self, token_mint: &Pubkey) -> Result<f64> {
        self.exec_client.get_price(token_mint).await
    }

    /// Get bonding curve state
    pub async fn get_bonding_curve(&self, token_mint: &Pubkey) -> Result<BondingCurveState> {
        self.exec_client.get_bonding_curve(token_mint).await
    }

    /// Get token metadata
    pub async fn get_token_metadata(&self, token_mint: &Pubkey) -> Result<TokenMetadata> {
        self.exec_client.get_token_metadata(token_mint).await
    }

    /// Check if token meets buy criteria
    pub async fn check_buy_criteria(&self, token_mint: &Pubkey) -> Result<bool> {
        let bonding_curve = self.get_bonding_curve(token_mint).await?;

        // Check if graduated
        if bonding_curve.complete {
            return Ok(false);
        }

        // Check liquidity
        let liquidity_sol = bonding_curve.real_sol_reserves as f64 / 1e9;
        if liquidity_sol < self.config.min_liquidity_sol {
            return Ok(false);
        }

        // Check holder count (would need additional API call)
        // For now, skip

        // Check price
        let price = self.exec_client.calculate_price(&bonding_curve);
        if price == 0.0 {
            return Ok(false);
        }

        Ok(true)
    }

    /// Get active trades
    pub async fn get_active_trades(&self) -> Vec<TradeInfo> {
        self.active_trades.read().values().cloned().collect()
    }

    /// Remove trade from tracking
    pub async fn remove_trade(&self, token_mint: &Pubkey) {
        self.active_trades.write().remove(token_mint);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeInfo {
    pub token_mint: Pubkey,
    pub entry_price: f64,
    pub amount_sol: f64,
    pub amount_tokens: u64,
    pub entry_time: chrono::DateTime<chrono::Utc>,
    pub stop_loss: Option<f64>,
    pub take_profit_levels: Vec<f64>,
    pub status: TradeStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeResult {
    pub signature: String,
    pub token_mint: Pubkey,
    pub amount_sol: f64,
    pub amount_tokens: u64,
    pub price_sol_per_token: f64,
    pub fees_paid: u64,
    pub slippage_bps: u16,
    pub is_bundle: bool,
    pub bundle_id: Option<String>,
    pub timestamp: chrono::DateTime<chrono::Utc>,
}

impl From<xax_execution::pump_fun::PumpFunTradeResult> for TradeResult {
    fn from(r: xax_execution::pump_fun::PumpFunTradeResult) -> Self {
        Self {
            signature: r.signature,
            token_mint: r.token_mint,
            amount_sol: r.amount_sol,
            amount_tokens: r.amount_tokens,
            price_sol_per_token: r.price_sol_per_token,
            fees_paid: r.fees_paid,
            slippage_bps: r.slippage_bps,
            is_bundle: r.is_bundle,
            bundle_id: r.bundle_id,
            timestamp: r.timestamp,
        }
    }
}

impl From<TradeResult> for xax_core::types::TradeResult {
    fn from(r: TradeResult) -> Self {
        Self {
            trade_id: uuid::Uuid::new_v4(),
            token_address: r.token_mint.to_string(),
            trade_type: TradeDirection::Buy,
            amount: r.amount_tokens,
            amount_sol: r.amount_sol,
            signature: r.signature,
            status: TradeStatus::Confirmed,
            timestamp: r.timestamp,
            bundle_id: r.bundle_id,
            error: None,
        }
    }
}