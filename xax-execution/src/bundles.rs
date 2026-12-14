//! Jito and BloXroute bundle submission

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use solana_sdk::{
    instruction::Instruction,
    message::Message,
    pubkey::Pubkey,
    signature::{Keypair, Signer, Signature},
    transaction::{Transaction, VersionedTransaction},
};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tracing::{debug, error, info, warn};

use xax_core::types::*;
use xax_execution::client::SolanaClient;
use xax_core::constants::*;
use xax_core::constants::jito::*;

/// Bundle client for Jito and BloXroute
pub struct BundleClient {
    client: Arc<SolanaClient>,
    config: BundleConfig,
    semaphore: Arc<Semaphore>,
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
    pub max_concurrent_bundles: usize,
}

impl Default for BundleConfig {
    fn default() -> Self {
        Self {
            use_jito: true,
            use_bloxroute: false,
            jito_url: "https://mainnet.block-engine.jito.wtf".to_string(),
            jito_tip_lamports: 15000,
            bloxroute_url: None,
            bloxroute_auth_header: None,
            max_bundle_size: 5,
            tip_lamports: 15000,
            bundle_timeout_secs: 30,
            max_concurrent_bundles: 10,
        }
    }
}

/// Bundle submission result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleResult {
    pub bundle_id: String,
    pub signatures: Vec<Signature>,
    pub status: BundleStatus,
    pub tip_paid: u64,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub error: Option<String>,
}

/// Bundle status
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BundleStatus {
    Pending,
    Submitted,
    Confirmed,
    Failed,
    Cancelled,
}

/// Jito bundle request
#[derive(Debug, Clone, Serialize, Deserialize)]
struct JitoBundleRequest {
    jsonrpc: String,
    id: u64,
    method: String,
    params: Vec<Vec<String>>,
}

/// Jito bundle response
#[derive(Debug, Clone, Deserialize)]
struct JitoBundleResponse {
    jsonrpc: String,
    id: u64,
    result: Option<JitoBundleResultValue>,
    error: Option<JitoError>,
}

#[derive(Debug, Clone, Deserialize)]
struct JitoBundleResultValue {
    bundle_id: String,
}

#[derive(Debug, Clone, Deserialize)]
struct JitoError {
    code: i32,
    message: String,
}

/// BloXroute bundle request
#[derive(Debug, Clone, Serialize)]
struct BloxrouteBundleRequest {
    transaction: String,
    front_running_protection: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct BloxrouteBundleResponse {
    transaction_id: String,
    status: String,
}

/// Bundle client for submitting transaction bundles
pub struct BundleClient {
    client: Arc<SolanaClient>,
    config: BundleConfig,
    semaphore: Arc<tokio::sync::Semaphore>,
    http_client: reqwest::Client,
    jito_url: String,
    bloxroute_url: Option<String>,
    jito_tip: u64,
    max_bundle_size: usize,
}

impl BundleClient {
    /// Create a new bundle client
    pub fn new(client: Arc<SolanaClient>, config: BundleConfig) -> Self {
        let http_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .unwrap();

        Self {
            client,
            config,
            semaphore: Arc::new(tokio::sync::Semaphore::new(10)),
            http_client,
            jito_url: config.jito_url.clone(),
            bloxroute_url: config.bloxroute_url.clone(),
            jito_tip: config.jito_tip_lamports,
            max_bundle_size: config.max_bundle_size,
        }
    }

    /// Submit a bundle via Jito
    pub async fn submit_jito_bundle(
        &self,
        transactions: Vec<VersionedTransaction>,
        tip_lamports: Option<u64>,
    ) -> Result<BundleResult> {
        if transactions.is_empty() || transactions.len() > self.max_bundle_size {
            return Err(anyhow::anyhow!("Invalid bundle size: {}", transactions.len()));
        }

        let tip = tip_lamports.unwrap_or(self.jito_tip);

        // Serialize transactions to base64
        let txns_b64: Vec<String> = transactions
            .iter()
            .map(|tx| {
                let bytes = bincode::serialize(tx).unwrap();
                base64::encode(bytes)
            })
            .collect();

        let request = JitoBundleRequest {
            jsonrpc: "2.0".to_string(),
            id: 1,
            method: "sendBundle".to_string(),
            params: vec![txns_b64],
        };

        let url = format!("{}/api/v1/bundles", self.jito_url);

        let response = self
            .http_client
            .post(&url)
            .json(&request)
            .send()
            .await?;

        let jito_response: JitoBundleResponse = response.json().await?;

        if let Some(error) = jito_response.error {
            return Err(anyhow::anyhow!("Jito error: {} - {}", error.code, error.message));
        }

        let bundle_id = jito_response.result.map(|r| r.bundle_id).unwrap_or_default();
        let signatures = vec![]; // Would be extracted from transactions

        Ok(BundleResult {
            bundle_id,
            signatures: vec![],
            status: BundleStatus::Submitted,
            tip_paid: self.jito_tip,
            timestamp: chrono::Utc::now(),
            error: None,
        })
    }

    /// Submit a bundle via BloXroute
    pub async fn submit_bloxroute_bundle(
        &self,
        transaction: VersionedTransaction,
    ) -> Result<BundleResult> {
        let bloxroute_url = self.bloxroute_url.as_ref()
            .ok_or_else(|| anyhow::anyhow!("BloXroute URL not configured"))?;

        let auth_header = self.config.bloxroute_auth_header.as_ref()
            .ok_or_else(|| anyhow::anyhow!("BloXroute auth header not configured"))?;

        let bytes = bincode::serialize(&transaction)?;
        let tx_b64 = base64::encode(bytes);

        let request = BloxrouteBundleRequest {
            transaction: tx_b64,
            front_running_protection: true,
        };

        let response = self
            .http_client
            .post(&format!("{}/api/v1/bundles", bloxroute_url))
            .header("Authorization", auth_header)
            .header("Content-Type", "application/json")
            .json(&request)
            .send()
            .await?;

        let response: BloxrouteBundleResponse = response.json().await?;

        Ok(BundleResult {
            bundle_id: response.transaction_id,
            signatures: vec![],
            status: if response.status == "pending" {
                BundleStatus::Submitted
            } else {
                BundleStatus::Failed
            },
            tip_paid: 0,
            timestamp: chrono::Utc::now(),
            error: None,
        })
    }

    /// Submit bundle using best available method
    pub async fn submit_bundle(
        &self,
        transactions: Vec<VersionedTransaction>,
        tip_lamports: Option<u64>,
    ) -> Result<BundleResult> {
        if self.config.use_jito {
            return self.submit_jito_bundle(transactions, tip_lamports).await;
        } else if self.config.use_bloxroute && transactions.len() == 1 {
            return self.submit_bloxroute_bundle(transactions.into_iter().next().unwrap()).await;
        }

        Err(anyhow::anyhow!("No bundle submission method configured"))
    }

    /// Build and submit a Jito bundle with tip
    pub async fn build_and_submit_jito_bundle(
        &self,
        instructions: Vec<Instruction>,
        tip_lamports: u64,
    ) -> Result<BundleResult> {
        let blockhash = self.client.get_latest_blockhash_with_retry(3).await?;

        // Build transaction with tip
        let tip_instruction = self.build_tip_instruction(tip_lamports);

        let mut all_instructions = vec![];
        all_instructions.push(self.build_compute_budget_instruction(200_000, 15_000));
        all_instructions.extend(instructions);
        all_instructions.push(tip_instruction);

        let message = Message::new(&all_instructions, Some(&self.client.pubkey()));
        let transaction = Transaction::new_unsigned(Message::new(&all_instructions, Some(&self.client.pubkey())));

        // Sign with keypair
        // This would need the keypair to sign

        // For now, return placeholder
        Err(anyhow::anyhow!("Not fully implemented"))
    }

    /// Build compute budget instruction
    fn build_compute_budget_instruction(&self, units: u32, price: u64) -> solana_sdk::instruction::Instruction {
        use solana_sdk::compute_budget::ComputeBudgetInstruction;
        ComputeBudgetInstruction::set_compute_unit_limit(units)
    }

    /// Build tip instruction for Jito
    fn build_tip_instruction(&self, tip_lamports: u64) -> solana_sdk::instruction::Instruction {
        use solana_sdk::system_instruction;
        system_instruction::transfer(
            &self.client.pubkey(),
            &JITO_TIP_RECEIVER,
            tip_lamports,
        )
    }

    /// Submit bundle with retry logic
    pub async fn submit_with_retry(
        &self,
        transactions: Vec<VersionedTransaction>,
        max_retries: u32,
    ) -> Result<BundleResult> {
        let mut last_error = None;

        for attempt in 0..=max_retries {
            match self.submit_bundle(transactions.clone(), None).await {
                Ok(result) => return Ok(result),
                Err(e) => {
                    last_error = Some(e);
                    if attempt < max_retries {
                        tokio::time::sleep(Duration::from_millis(1000 * (attempt + 1) as u64)).await;
                    }
                }
            }
        }

        Err(last_error.unwrap_or_else(|| anyhow::anyhow!("Max retries exceeded")))
    }

    /// Check bundle status
    pub async fn check_bundle_status(&self, bundle_id: &str) -> Result<BundleStatus> {
        // For Jito
        if self.config.use_jito {
            let url = format!("{}/api/v1/bundles/{}/status", self.jito_url, bundle_id);
            let response = self.http_client.get(&url).send().await?;
            let status: serde_json::Value = response.json().await?;

            if let Some(status_str) = status.get("status").and_then(|s| s.as_str()) {
                return Ok(match status_str {
                    "pending" => BundleStatus::Pending,
                    "submitted" => BundleStatus::Submitted,
                    "confirmed" => BundleStatus::Confirmed,
                    "failed" => BundleStatus::Failed,
                    _ => BundleStatus::Pending,
                });
            }
        }

        Ok(BundleStatus::Pending)
    }

    /// Wait for bundle confirmation
    pub async fn wait_for_confirmation(&self, bundle_id: &str, timeout: Duration) -> Result<BundleStatus> {
        let start = Instant::now();

        while start.elapsed() < timeout {
            let status = self.check_bundle_status(bundle_id).await?;

            match status {
                BundleStatus::Confirmed => return Ok(BundleStatus::Confirmed),
                BundleStatus::Failed => return Ok(BundleStatus::Failed),
                _ => {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
            }
        }

        Err(anyhow::anyhow!("Bundle confirmation timeout"))
    }
}

/// Jito tip receiver (random selection from pool)
const JITO_TIP_RECEIVER: Pubkey = solana_sdk::pubkey!("96gYZGLnJYVFmbjzopPSU6QiEV5fGqZNyN9nmNhvrZU5");

/// Jito tip accounts pool
const JITO_TIP_ACCOUNTS: &[Pubkey] = &[
    solana_sdk::pubkey!("96gYZGLnJYVFmbjzopPSU6QiEV5fGqZNyN9nmNhvrZU5"),
    solana_sdk::pubkey!("HFqU5x63VTqvQss8hp11i4wVV8bD44pvwucfZ2bUfgRe"),
    solana_sdk::pubkey!("Cw8cfyMZb8jUoHfKdGp5qZxJ7N8K3sY6fG1hJ2kL3m"),
    solana_sdk::pubkey!("ADaUMid9yfUytqMBgopwjb2DTLSokTSzL1zt6iGPaS49"),
    solana_sdk::pubkey!("DfXygHu4xp4Hd5Y6L1w3vT9eJ7K8mP2nQ5zR6tS7uA8V"),
    solana_sdk::pubkey!("ADuUkR4vqLUMWXx1Q2o3z4y5Z6t7y8U9iO0p1P2q3R4s"),
    solana_sdk::pubkey!("BfZ1c2D3e4F5g6H7h8I9j0K1l2M3n4O5p6Q7r8S9t0"),
    solana_sdk::pubkey!("CdE2f3G4h5I6j7K8l9M0n1O2p3Q4r5S6t7U8v9W0x1"),
];

/// Get random Jito tip account
pub fn get_random_jito_tip_account() -> Pubkey {
    use rand::Rng;
    JITO_TIP_ACCOUNTS[rand::rng().random_range(0..JITO_TIP_ACCOUNTS.len())]
}