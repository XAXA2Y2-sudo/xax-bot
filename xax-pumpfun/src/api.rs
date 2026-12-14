//! Pump.fun API client for fetching token data

use anyhow::{anyhow, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use solana_sdk::pubkey::Pubkey;
use std::sync::Arc;
use std::time::Duration;
use tracing::{debug, error, info, warn};

use xax_core::types::*;
use xax_core::constants::*;

/// Pump.fun API client
pub struct PumpFunApiClient {
    client: Client,
    base_url: String,
    timeout: Duration,
}

/// Token info from API
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiTokenInfo {
    pub mint: String,
    pub name: String,
    pub symbol: String,
    pub uri: String,
    pub decimals: u8,
    pub supply: String,
    pub creator: String,
    pub created_at: String,
    pub updated_at: Option<String>,
    pub is_mutable: bool,
    pub market_cap: Option<f64>,
    pub liquidity_sol: Option<f64>,
    pub volume_24h: Option<f64>,
    pub volume_1h: Option<f64>,
    pub price_change_1h: Option<f64>,
    pub price_change_24h: Option<f64>,
    pub holders: Option<u32>,
    pub transactions_1h: Option<u32>,
    pub transactions_24h: Option<u32>,
    pub bonding_curve: Option<ApiBondingCurve>,
}

/// Bonding curve from API
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiBondingCurve {
    pub virtual_sol_reserves: String,
    pub virtual_token_reserves: String,
    pub real_sol_reserves: String,
    pub real_token_reserves: String,
    pub token_total_supply: String,
    pub complete: bool,
    pub creator: String,
    pub created_at: String,
}

/// Token list response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenListResponse {
    pub tokens: Vec<ApiTokenInfo>,
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
}

/// New token response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewTokenResponse {
    pub mint: String,
    pub name: String,
    pub symbol: String,
    pub uri: String,
    pub decimals: u8,
    pub supply: String,
    pub creator: String,
    pub created_at: String,
    pub bonding_curve: ApiBondingCurve,
}

/// Market stats response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketStatsResponse {
    pub total_tokens: u64,
    pub total_volume_24h: f64,
    pub total_liquidity_sol: f64,
    pub total_market_cap: f64,
    pub avg_price_change_24h: f64,
    pub top_gainers: Vec<ApiTokenInfo>,
    pub top_losers: Vec<ApiTokenInfo>,
    pub new_tokens_24h: u64,
    pub graduated_tokens_24h: u64,
}

impl PumpFunApiClient {
    /// Create a new API client
    pub fn new(base_url: Option<String>, timeout_secs: Option<u64>) -> Self {
        Self {
            client: Client::builder()
                .timeout(Duration::from_secs(timeout_secs.unwrap_or(30)))
                .build()
                .unwrap(),
            base_url: base_url.unwrap_or_else(|| "https://pump.fun/api".to_string()),
            timeout: Duration::from_secs(timeout_secs.unwrap_or(30)),
        }
    }

    /// Get new token listings
    pub async fn get_new_tokens(&self, limit: usize, offset: usize) -> Result<TokenListResponse> {
        let url = format!("{}/tokens/new?limit={}&offset={}", self.base_url, limit, offset);
        let response = self.client.get(&url).send().await?;
        let data: TokenListResponse = response.json().await?;
        Ok(data)
    }

    /// Get token by mint
    pub async fn get_token(&self, mint: &str) -> Result<ApiTokenInfo> {
        let url = format!("{}/tokens/{}", self.base_url, mint);
        let response = self.client.get(&url).send().await?;
        let data: ApiTokenInfo = response.json().await?;
        Ok(data)
    }

    /// Get token bonding curve
    pub async fn get_bonding_curve(&self, mint: &str) -> Result<ApiBondingCurve> {
        let url = format!("{}/tokens/{}/bonding-curve", self.base_url, mint);
        let response = self.client.get(&url).send().await?;
        let data: ApiBondingCurve = response.json().await?;
        Ok(data)
    }

    /// Get tokens by creator
    pub async fn get_tokens_by_creator(&self, creator: &str, limit: usize) -> Result<TokenListResponse> {
        let url = format!("{}/tokens/creator/{}?limit={}", self.base_url, creator, limit);
        let response = self.client.get(&url).send().await?;
        let data: TokenListResponse = response.json().await?;
        Ok(data)
    }

    /// Search tokens
    pub async fn search_tokens(&self, query: &str, limit: usize) -> Result<TokenListResponse> {
        let url = format!("{}/tokens/search?q={}&limit={}", self.base_url, urlencoding::encode(query), limit);
        let response = self.client.get(&url).send().await?;
        let data: TokenListResponse = response.json().await?;
        Ok(data)
    }

    /// Get new token launches
    pub async fn get_new_launches(&self, limit: usize) -> Result<Vec<NewTokenResponse>> {
        let url = format!("{}/tokens/new/launches?limit={}", self.base_url, limit);
        let response = self.client.get(&url).send().await?;
        let data: Vec<NewTokenResponse> = response.json().await?;
        Ok(data)
    }

    /// Get market stats
    pub async fn get_market_stats(&self) -> Result<MarketStatsResponse> {
        let url = format!("{}/market/stats", self.base_url);
        let response = self.client.get(&url).send().await?;
        let data: MarketStatsResponse = response.json().await?;
        Ok(data)
    }

    /// Get token price history
    pub async fn get_price_history(&self, mint: &str, interval: &str, limit: usize) -> Result<Vec<PricePoint>> {
        let url = format!("{}/tokens/{}/price-history?interval={}&limit={}", self.base_url, mint, interval, limit);
        let response = self.client.get(&url).send().await?;
        let data: Vec<PricePoint> = response.json().await?;
        Ok(data)
    }

    /// Get token holders
    pub async fn get_token_holders(&self, mint: &str, limit: usize) -> Result<Vec<HolderInfo>> {
        let url = format!("{}/tokens/{}/holders?limit={}", self.base_url, mint, limit);
        let response = self.client.get(&url).send().await?;
        let data: Vec<HolderInfo> = response.json().await?;
        Ok(data)
    }

    /// Get token transactions
    pub async fn get_token_transactions(&self, mint: &str, limit: usize) -> Result<Vec<TransactionInfo>> {
        let url = format!("{}/tokens/{}/transactions?limit={}", self.base_url, mint, limit);
        let response = self.client.get(&url).send().await?;
        let data: Vec<TransactionInfo> = response.json().await?;
        Ok(data)
    }

    /// Get graduated tokens
    pub async fn get_graduated_tokens(&self, limit: usize) -> Result<TokenListResponse> {
        let url = format!("{}/tokens/graduated?limit={}", self.base_url, limit);
        let response = self.client.get(&url).send().await?;
        let data: TokenListResponse = response.json().await?;
        Ok(data)
    }

    /// Get trending tokens
    pub async fn get_trending(&self, limit: usize, timeframe: &str) -> Result<TokenListResponse> {
        let url = format!("{}/tokens/trending?limit={}&timeframe={}", self.base_url, limit, timeframe);
        let response = self.client.get(&url).send().await?;
        let data: TokenListResponse = response.json().await?;
        Ok(data)
    }
}

/// Price point
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PricePoint {
    pub timestamp: String,
    pub price_sol: f64,
    pub price_usd: Option<f64>,
    pub volume: f64,
}

/// Holder info
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HolderInfo {
    pub address: String,
    pub amount: String,
    pub percentage: f64,
}

/// Transaction info
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionInfo {
    pub signature: String,
    pub timestamp: String,
    pub type_: String,
    pub amount_sol: f64,
    pub amount_tokens: String,
    pub price_sol: f64,
    pub fee: String,
}

/// Pump.fun WebSocket client for real-time updates
pub struct PumpFunWebSocketClient {
    url: String,
    client: Option<tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>>,
}

impl PumpFunWebSocketClient {
    /// Create a new WebSocket client
    pub fn new(url: Option<String>) -> Self {
        Self {
            url: url.unwrap_or_else(|| "wss://pump.fun/ws".to_string()),
            client: None,
        }
    }

    /// Connect to WebSocket
    pub async fn connect(&mut self) -> Result<()> {
        let (ws_stream, _) = tokio_tungstenite::connect_async(&self.url).await?;
        self.client = Some(ws_stream);
        Ok(())
    }

    /// Subscribe to new token events
    pub async fn subscribe_new_tokens(&mut self) -> Result<()> {
        if let Some(ws) = &mut self.client {
            let msg = serde_json::json!({
                "method": "subscribe",
                "params": ["new_tokens"]
            });
            ws.send(tokio_tungstenite::tungstenite::Message::Text(serde_json::to_string(&msg)?)).await?;
        }
        Ok(())
    }

    /// Subscribe to token updates
    pub async fn subscribe_token(&mut self, mint: &str) -> Result<()> {
        if let Some(ws) = &mut self.client {
            let msg = serde_json::json!({
                "method": "subscribe",
                "params": ["token", mint]
            });
            ws.send(tokio_tungstenite::tungstenite::Message::Text(serde_json::to_string(&msg)?)).await?;
        }
        Ok(())
    }

    /// Receive next message
    pub async fn next_message(&mut self) -> Result<Option<serde_json::Value>> {
        if let Some(ws) = &mut self.client {
            if let Some(msg) = ws.next().await {
                let msg = msg?;
                if let tokio_tungstenite::tungstenite::Message::Text(text) = msg {
                    let value: serde_json::Value = serde_json::from_str(&text)?;
                    return Ok(Some(value));
                }
            }
        }
        Ok(None)
    }

    /// Close connection
    pub async fn close(&mut self) -> Result<()> {
        if let Some(mut ws) = self.client.take() {
            ws.close(None).await?;
        }
        Ok(())
    }
}

/// Market data aggregator
pub struct MarketDataAggregator {
    api_client: PumpFunApiClient,
    cache: Arc<tokio::sync::RwLock<HashMap<String, ApiTokenInfo>>>,
    update_interval: Duration,
}

impl MarketDataAggregator {
    /// Create a new market data aggregator
    pub fn new(api_client: PumpFunApiClient, update_interval_secs: u64) -> Self {
        Self {
            api_client,
            cache: Arc::new(tokio::sync::RwLock::new(HashMap::new())),
            update_interval: Duration::from_secs(update_interval_secs),
        }
    }

    /// Start background updates
    pub async fn start_updates(&self) {
        let api = self.api_client.clone();
        let cache = self.cache.clone();
        let interval = self.update_interval;

        tokio::spawn(async move {
            let mut interval = tokio::time::interval(interval);
            loop {
                interval.tick().await;
                if let Err(e) = Self::update_cache(&api, &cache).await {
                    error!("Failed to update market cache: {}", e);
                }
            }
        });
    }

    /// Update cache with latest data
    async fn update_cache(
        api: &PumpFunApiClient,
        cache: &Arc<tokio::sync::RwLock<HashMap<String, ApiTokenInfo>>>,
    ) -> Result<()> {
        // Get new tokens
        let new_tokens = api.get_new_tokens(100, 0).await?;
        let mut cache = cache.write();

        for token in new_tokens.tokens {
            cache.insert(token.mint.clone(), token);
        }

        // Get trending
        let trending = api.get_trending(50, "1h").await?;
        for token in trending.tokens {
            cache.insert(token.mint.clone(), token);
        }

        // Get new launches
        let launches = api.get_new_launches(50).await?;
        for token in launches {
            cache.insert(token.mint.clone(), token.into());
        }

        Ok(())
    }

    /// Get token from cache
    pub async fn get_token(&self, mint: &str) -> Option<ApiTokenInfo> {
        self.cache.read().get(mint).cloned()
    }

    /// Get all cached tokens
    pub async fn get_all_tokens(&self) -> Vec<ApiTokenInfo> {
        self.cache.read().values().cloned().collect()
    }

    /// Get trending tokens
    pub async fn get_trending(&self, limit: usize) -> Vec<ApiTokenInfo> {
        self.cache.read()
            .values()
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .take(limit)
            .collect()
    }
}

impl From<NewTokenResponse> for ApiTokenInfo {
    fn from(n: NewTokenResponse) -> Self {
        ApiTokenInfo {
            mint: n.mint,
            name: n.name,
            symbol: n.symbol,
            uri: n.uri,
            decimals: n.decimals,
            supply: n.supply,
            creator: n.creator,
            created_at: n.created_at,
            updated_at: None,
            is_mutable: true,
            market_cap: None,
            liquidity_sol: None,
            volume_24h: None,
            volume_1h: None,
            price_change_1h: None,
            price_change_24h: None,
            holders: None,
            transactions_1h: None,
            transactions_24h: None,
            bonding_curve: Some(n.bonding_curve),
        }
    }
}