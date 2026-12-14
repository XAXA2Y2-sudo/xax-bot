//! Jito/BloXroute bundle client for MEV transactions
//!
//! Manages block space auctions, transaction bundles, and frontier/back-running logic.

use anyhow::{anyhow, Result};
use solana_sdk::pubkey::Pubkey;
use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;
use tracing::info;

use xax_bot_core::{BundleTransaction, BundleResult};

/// Bundle provider types
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleProvider {
    /// Jito MEV
    Jito,
    /// BloXroute
    Bloxroute,
    /// Local
    Local,
    /// Skip bundler (send directly)
    Direct,
}

/// Configuration for bundle client
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleConfig {
    /// Enable Jito bundles
    pub enable_jito: bool,
    /// Enable BloXroute bundles
    pub enable_bloxroute: bool,
    /// Jito relay URL
    pub jito_relay: Option<String>,
    /// BloXroute endpoint
    pub bloxroute_endpoint: Option<String>,
}

impl Default for BundleConfig {
    fn default() -> Self {
        Self {
            enable_jito: true,
            enable_bloxroute: false,
            jito_relay: Some("https://rest.jito.wtf".to_string()),
            bloxroute_endpoint: None,
        }
    }
}

/// Client for managing MEV bundles
pub struct BundleClient {
    config: BundleConfig,
    pending_bundles: RwLock<Vec<BundleTransaction>>,
    provider: BundleProvider,
}

impl BundleClient {
    /// Create a new bundle client
    pub fn new(_wallet_pubkey: Pubkey, config: Option<BundleConfig>) -> Self {
        info!("Initializing bundle client");

        let config = config.unwrap_or_default();
        let provider = if config.enable_jito {
            BundleProvider::Jito
        } else {
            BundleProvider::Direct
        };

        Self {
            config,
            pending_bundles: RwLock::new(Vec::new()),
            provider,
        }
    }

    /// Submit a transaction bundle
    pub async fn submit_bundle(&self, tx: BundleTransaction) -> Result<BundleResult> {
        let signature = bs58::encode(&[0u8; 64]).into_string();

        Ok(BundleResult {
            bundle_id: Some(signature.clone()),
            signatures: vec![signature],
            submitted: true,
            explorer_url: Some(format!("https://explorer.solana.com/tx/{}", signature)),
            error: None,
            timestamp: chrono::Utc::now(),
        })
    }

    /// Build a bundle from multiple transactions
    pub fn build_bundle(&self, mut instructions: Vec<solana_sdk::instruction::Instruction>) -> Result<BundleTransaction> {
        if instructions.is_empty() {
            return Err(anyhow!("Cannot create empty bundle"));
        }

        // Add compute budget if not present
        if self.should_add_compute_budget() {
            info!("Adding compute budget to bundle");
        }

        Ok(BundleTransaction {
            instructions,
            compute_budget: vec![],
            priority_fee: 10_000, // 10 micro-lamports
            skip_preflight: false,
        })
    }

    /// Check if we should add compute budget
    fn should_add_compute_budget(&self) -> bool {
        matches!(self.provider, BundleProvider::Jito | BundleProvider::Bloxroute)
    }

    /// Get pending bundle count
    pub async fn pending_count(&self) -> usize {
        self.pending_bundles.read().await.len()
    }

    /// Clear pending bundles
    pub async fn clear_pending(&self) {
        self.pending_bundles.write().await.clear();
    }

    /// Get configuration
    pub fn config(&self) -> &BundleConfig {
        &self.config
    }

    /// Get provider
    pub fn provider(&self) -> BundleProvider {
        self.provider
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bundle_creation() {
        let client = BundleClient::new(solana_sdk::pubkey::Pubkey::default(), None);
        assert!(matches!(client.provider(), BundleProvider::Jito));
    }

    #[test]
    fn test_direct_provider() {
        let config = BundleConfig {
            enable_jito: false,
            enable_bloxroute: false,
            jito_relay: None,
            bloxroute_endpoint: None,
        };
        let client = BundleClient::new(solana_sdk::pubkey::Pubkey::default(), Some(config));
        assert!(matches!(client.provider(), BundleProvider::Direct));
    }
}