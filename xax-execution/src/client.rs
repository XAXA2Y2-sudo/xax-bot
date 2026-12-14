//! Solana RPC client wrapper with connection pooling and retry logic

use anyhow::Result;
use solana_client::{
    rpc_client::RpcClient,
    rpc_config::{RpcSendTransactionConfig, RpcTransactionConfig},
    rpc_request::TokenAccountsFilter,
};
use solana_sdk::{
    commitment_config::CommitmentConfig,
    hash::Hash,
    instruction::Instruction,
    message::Message,
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    transaction::{Transaction, VersionedTransaction},
};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tracing::{debug, error, info, warn};

/// Solana RPC client wrapper with connection pooling
pub struct SolanaClient {
    client: Arc<RpcClient>,
    ws_client: Option<Arc<solana_client::pubsub_client::PubsubClient>>,
    keypair: Arc<Keypair>,
    commitment: solana_sdk::commitment_config::CommitmentConfig,
    semaphore: Arc<tokio::sync::Semaphore>,
    max_retries: u32,
    retry_delay: std::time::Duration,
    timeout: Duration,
}

impl SolanaClient {
    /// Create a new Solana client
    pub fn new(
        rpc_url: &str,
        ws_url: Option<&str>,
        keypair: Keypair,
        commitment: solana_sdk::commitment_config::CommitmentConfig,
    ) -> Result<Self> {
        let client = Arc::new(RpcClient::new_with_commitment(
            rpc_url.to_string(),
            CommitmentConfig::confirmed(),
        ));

        let ws_client = if let Some(ws_url) = ws_url {
            Some(Arc::new(solana_client::pubsub_client::PubsubClient::new(ws_url)?))
        } else {
            None
        };

        Ok(Self {
            client,
            ws_client,
            keypair: Arc::new(keypair),
            commitment: solana_sdk::commitment_config::CommitmentConfig::confirmed(),
            semaphore: Arc::new(tokio::sync::Semaphore::new(10)),
            max_retries: 3,
            retry_delay: std::time::Duration::from_millis(1000),
            timeout: Duration::from_secs(30),
        })
    }

    /// Get the keypair
    pub fn keypair(&self) -> &Keypair {
        &self.keypair
    }

    /// Get the pubkey
    pub fn pubkey(&self) -> Pubkey {
        self.keypair.pubkey()
    }

    /// Get the RPC client
    pub fn rpc_client(&self) -> &RpcClient {
        &self.client
    }

    /// Get recent blockhash
    pub async fn get_recent_blockhash(&self) -> Result<Hash> {
        let blockhash = self.client.get_latest_blockhash()?;
        Ok(blockhash)
    }

    /// Get account info
    pub async fn get_account(&self, pubkey: &Pubkey) -> Result<Option<solana_sdk::account::Account>> {
        let account = self.client.get_account(pubkey)?;
        Ok(account)
    }

    /// Get multiple accounts
    pub async fn get_multiple_accounts(&self, pubkeys: &[Pubkey]) -> Result<Vec<Option<solana_sdk::account::Account>>> {
        let accounts = self.client.get_multiple_accounts(pubkeys)?;
        Ok(accounts)
    }

    /// Get token accounts by owner
    pub async fn get_token_accounts_by_owner(
        &self,
        owner: &Pubkey,
        program_id: Option<Pubkey>,
    ) -> Result<Vec<(Pubkey, solana_sdk::account::Account)>> {
        let filter = if let Some(pid) = program_id {
            TokenAccountsFilter::ProgramId(pid)
        } else {
            TokenAccountsFilter::Mint(spl_token::ID)
        };

        let accounts = self.client.get_token_accounts_by_owner(&self.keypair.pubkey(), filter)?;
        let result = accounts.into_iter()
            .map(|a| (a.pubkey, a.account))
            .collect();
        Ok(result)
    }

    /// Get token balance
    pub async fn get_token_balance(&self, mint: &Pubkey) -> Result<u64> {
        let accounts = self.get_token_accounts_by_owner(&self.keypair.pubkey(), Some(*mint)).await?;
        let mut total = 0u64;
        for (_, account) in accounts {
            if account.data.len() >= 165 {
                let amount_bytes = &account.data[64..72];
                let amount = u64::from_le_bytes(amount_bytes.try_into().unwrap_or([0; 8]));
                total += amount;
            }
        }
        Ok(total)
    }

    /// Get SOL balance
    pub async fn get_sol_balance(&self) -> Result<u64> {
        let balance = self.client.get_balance(&self.keypair.pubkey())?;
        Ok(balance)
    }

    /// Send transaction with retry logic
    pub async fn send_transaction(
        &self,
        transaction: &VersionedTransaction,
    ) -> Result<String> {
        let _permit = self.acquire_permit().await?;

        let config = RpcSendTransactionConfig {
            skip_preflight: false,
            preflight_commitment: Some(self.commitment.commitment),
            encoding: Some(solana_transaction_status::UiTransactionEncoding::Base64),
            max_retries: Some(self.max_retries),
            min_context_slot: None,
        };

        let signature = self.client.send_transaction_with_config(transaction, config)?;
        Ok(signature.to_string())
    }

    /// Send transaction with custom config
    pub async fn send_transaction_with_config(
        &self,
        transaction: &VersionedTransaction,
        config: RpcSendTransactionConfig,
    ) -> Result<String> {
        let _permit = self.acquire_permit().await?;
        let signature = self.client.send_transaction_with_config(transaction, config)?;
        Ok(signature.to_string())
    }

    /// Send and confirm transaction
    pub async fn send_and_confirm(
        &self,
        transaction: &VersionedTransaction,
    ) -> Result<String> {
        let signature = self.send_transaction(transaction).await?;

        // Wait for confirmation
        let config = RpcTransactionConfig {
            encoding: Some(solana_transaction_status::UiTransactionEncoding::Base64),
            commitment: Some(self.commitment.commitment),
            max_supported_transaction_version: Some(0),
        };

        let mut retries = 0;
        let max_retries = 30;

        while retries < max_retries {
            let status = self.client.get_signature_statuses(&[signature.parse()?])?;

            if let Some(Some(status)) = status.value.first() {
                if status.confirmation_status == Some(solana_transaction_status::TransactionConfirmationStatus::Confirmed)
                    || status.confirmation_status == Some(solana_transaction_status::TransactionConfirmationStatus::Finalized)
                {
                    return Ok(signature);
                }

                if status.err.is_some() {
                    return Err(anyhow::anyhow!("Transaction failed: {:?}", status.err));
                }
            }

            tokio::time::sleep(Duration::from_secs(1)).await;
            retries += 1;
        }

        Err(anyhow::anyhow!("Transaction confirmation timeout"))
    }

    /// Simulate transaction
    pub async fn simulate_transaction(
        &self,
        transaction: &VersionedTransaction,
    ) -> Result<solana_client::rpc_response::RpcSimulateTransactionResult> {
        let result = self.client.simulate_transaction(transaction)?;
        Ok(result)
    }

    /// Get transaction status
    pub async fn get_transaction_status(&self, signature: &str) -> Result<Option<solana_transaction_status::TransactionStatus>> {
        let sig = signature.parse()?;
        let statuses = self.client.get_signature_statuses(&[sig])?;

        if let Some(Some(status)) = statuses.value.first() {
            Ok(Some(status.clone()))
        } else {
            Ok(None)
        }
    }

    /// Get recent blockhash with retry
    pub async fn get_latest_blockhash_with_retry(&self, max_retries: u32) -> Result<Hash> {
        let mut retries = 0;

        loop {
            match self.client.get_latest_blockhash() {
                Ok(hash) => return Ok(hash),
                Err(e) => {
                    if retries >= 3 {
                        return Err(anyhow::anyhow!("Failed to get blockhash after {} retries: {}", retries, e));
                    }
                    retries += 1;
                    tokio::time::sleep(Duration::from_millis(500 * retries as u64)).await;
                }
            }
        }
    }

    /// Get token accounts for owner
    pub async fn get_token_accounts(&self, owner: &Pubkey) -> Result<Vec<spl_token::state::Account>> {
        let accounts = self.get_token_accounts_by_owner(owner, None).await?;
        let mut token_accounts = Vec::new();

        for (_, account) in accounts {
            if let Ok(token_account) = spl_token::state::Account::unpack(&account.data) {
                token_accounts.push(token_account);
            }
        }

        Ok(token_accounts)
    }

    /// Get program accounts
    pub async fn get_program_accounts(
        &self,
        program_id: &Pubkey,
        filters: Option<Vec<solana_client::rpc_filter::RpcFilterType>>,
    ) -> Result<Vec<(Pubkey, solana_sdk::account::Account)>> {
        let accounts = self.client.get_program_accounts_with_config(
            program_id,
            solana_client::rpc_config::RpcProgramAccountsConfig {
                filters,
                account_config: solana_client::rpc_config::RpcAccountInfoConfig {
                    encoding: Some(solana_account_decoder::UiAccountEncoding::Base64),
                    commitment: Some(self.commitment.commitment),
                    data_slice: None,
                    min_context_slot: None,
                },
                with_context: None,
                sort_results: None,
            },
        )?;

        Ok(accounts)
    }

    /// Get recent performance samples
    pub async fn get_recent_performance(&self, limit: usize) -> Result<Vec<solana_client::rpc_response::RpcPerfSample>> {
        let samples = self.client.get_recent_performance_samples(limit)?;
        Ok(samples)
    }

    /// Get epoch info
    pub async fn get_epoch_info(&self) -> Result<solana_client::rpc_response::RpcEpochInfo> {
        let info = self.client.get_epoch_info()?;
        Ok(info)
    }

    /// Get fee calculator
    pub async fn get_fee_calculator(&self, blockhash: &Hash) -> Result<solana_sdk::fee_calculator::FeeCalculator> {
        let calculator = self.client.get_fee_calculator(blockhash)?;
        Ok(calculator)
    }

    /// Get fee rate governor
    pub async fn get_fee_rate_governor(&self) -> Result<solana_sdk::fee_calculator::FeeRateGovernor> {
        let governor = self.client.get_fee_rate_governor()?;
        Ok(governor)
    }

    /// Get minimum balance for rent exemption
    pub async fn get_minimum_balance_for_rent_exemption(&self, data_len: usize) -> Result<u64> {
        let balance = self.client.get_minimum_balance_for_rent_exemption(data_len)?;
        Ok(balance)
    }

    /// Acquire semaphore permit
    async fn acquire_permit(&self) -> Result<tokio::sync::SemaphorePermit<'_>> {
        Ok(self.semaphore.acquire().await?)
    }

    /// Get cluster nodes
    pub async fn get_cluster_nodes(&self) -> Result<Vec<solana_client::rpc_response::RpcContactInfo>> {
        let nodes = self.client.get_cluster_nodes()?;
        Ok(nodes)
    }

    /// Get genesis hash
    pub async fn get_genesis_hash(&self) -> Result<Hash> {
        let hash = self.client.get_genesis_hash()?;
        Ok(hash)
    }

    /// Get inflation governor
    pub async fn get_inflation_governor(&self) -> Result<solana_client::rpc_response::RpcInflationGovernor> {
        let governor = self.client.get_inflation_governor()?;
        Ok(governor)
    }

    /// Get inflation rate
    pub async fn get_inflation_rate(&self) -> Result<solana_client::rpc_response::RpcInflationRate> {
        let rate = self.client.get_inflation_rate()?;
        Ok(rate)
    }

    /// Get inflation reward
    pub async fn get_inflation_reward(
        &self,
        addresses: &[Pubkey],
        epoch: Option<u64>,
    ) -> Result<Vec<Option<solana_client::rpc_response::RpcInflationReward>>> {
        let rewards = self.client.get_inflation_reward(addresses, epoch)?;
        Ok(rewards)
    }

    /// Get largest accounts
    pub async fn get_largest_accounts(
        &self,
        filter: Option<solana_client::rpc_config::RpcLargestAccountsFilter>,
    ) -> Result<Vec<solana_client::rpc_response::RpcAccountBalance>> {
        let accounts = self.client.get_largest_accounts(filter)?;
        Ok(accounts)
    }

    /// Get supply
    pub async fn get_supply(&self) -> Result<solana_client::rpc_response::RpcSupply> {
        let supply = self.client.get_supply()?;
        Ok(supply)
    }

    /// Get token supply
    pub async fn get_token_supply(&self, mint: &Pubkey) -> Result<solana_client::rpc_response::RpcTokenSupply> {
        let supply = self.client.get_token_supply(mint)?;
        Ok(supply)
    }

    /// Get token largest accounts
    pub async fn get_token_largest_accounts(
        &self,
        mint: &Pubkey,
    ) -> Result<Vec<solana_client::rpc_response::RpcTokenAccountBalance>> {
        let accounts = self.client.get_token_largest_accounts(mint)?;
        Ok(accounts)
    }

    /// Get vote accounts
    pub async fn get_vote_accounts(&self) -> Result<solana_client::rpc_response::RpcVoteAccountStatus> {
        let accounts = self.client.get_vote_accounts()?;
        Ok(accounts)
    }

    /// Get minimum balance for rent exemption
    pub async fn get_minimum_balance(&self, data_len: usize) -> Result<u64> {
        let balance = self.client.get_minimum_balance_for_rent_exemption(data_len)?;
        Ok(balance)
    }

    /// Request airdrop (devnet/testnet only)
    pub async fn request_airdrop(&self, pubkey: &Pubkey, lamports: u64) -> Result<Signature> {
        let sig = self.client.request_airdrop(pubkey, lamports)?;
        Ok(sig)
    }

    /// Send raw transaction
    pub async fn send_raw_transaction(&self, transaction: &VersionedTransaction) -> Result<Signature> {
        let signature = self.client.send_transaction(transaction)?;
        Ok(signature)
    }

    /// Get transaction count
    pub async fn get_transaction_count(&self) -> Result<u64> {
        let count = self.client.get_transaction_count()?;
        Ok(count)
    }

    /// Get signature statuses
    pub async fn get_signature_statuses(
        &self,
        signatures: &[Signature],
    ) -> Result<Vec<Option<solana_transaction_status::TransactionStatus>>> {
        let sigs: Vec<Signature> = signatures.iter().map(|s| s.clone()).collect();
        let statuses = self.client.get_signature_statuses(&sigs)?;
        Ok(statuses.value)
    }

    /// Get token account balance
    pub async fn get_token_account_balance(
        &self,
        token_account: &Pubkey,
    ) -> Result<solana_client::rpc_response::RpcTokenAccountBalance> {
        let balance = self.client.get_token_account_balance(token_account)?;
        Ok(balance)
    }

    /// Get token accounts by delegate
    pub async fn get_token_accounts_by_delegate(
        &self,
        delegate: &Pubkey,
        program_id: Option<Pubkey>,
    ) -> Result<Vec<(Pubkey, solana_sdk::account::Account)>> {
        let filter = if let Some(pid) = program_id {
            TokenAccountsFilter::ProgramId(pid)
        } else {
            TokenAccountsFilter::Mint(spl_token::ID)
        };

        let accounts = self.client.get_token_accounts_by_owner(delegate, filter)?;
        let result = accounts.into_iter()
            .map(|a| (a.pubkey, a.account))
            .collect();
        Ok(result)
    }
}

impl Clone for SolanaClient {
    fn clone(&self) -> Self {
        Self {
            client: self.client.clone(),
            ws_client: self.ws_client.clone(),
            keypair: self.keypair.clone(),
            commitment: self.commitment,
            semaphore: self.semaphore.clone(),
            max_retries: self.max_retries,
            retry_delay: self.retry_delay,
            timeout: self.timeout,
        }
    }
}

/// Client builder for easier configuration
pub struct SolanaClientBuilder {
    rpc_url: String,
    ws_url: Option<String>,
    keypair: Option<Keypair>,
    commitment: CommitmentConfig,
    max_retries: u32,
    retry_delay: Duration,
    timeout: Duration,
    max_concurrent_requests: usize,
}

impl SolanaClientBuilder {
    pub fn new(rpc_url: &str) -> Self {
        Self {
            rpc_url: rpc_url.to_string(),
            ws_url: None,
            keypair: None,
            commitment: CommitmentConfig::confirmed(),
            max_retries: 3,
            retry_delay: Duration::from_millis(1000),
            timeout: Duration::from_secs(30),
            max_concurrent_requests: 10,
        }
    }

    pub fn ws_url(mut self, url: &str) -> Self {
        self.ws_url = Some(url.to_string());
        self
    }

    pub fn keypair(mut self, keypair: Keypair) -> Self {
        self.keypair = Some(keypair);
        self
    }

    pub fn private_key(mut self, private_key: &str) -> Result<Self> {
        let bytes = base64::decode(private_key)?;
        let keypair = Keypair::from_bytes(&bytes)?;
        self.keypair = Some(keypair);
        Ok(self)
    }

    pub fn commitment(mut self, commitment: CommitmentConfig) -> Self {
        self.commitment = commitment;
        self
    }

    pub fn max_retries(mut self, retries: u32) -> Self {
        self.max_retries = retries;
        self
    }

    pub fn retry_delay(mut self, delay: Duration) -> Self {
        self.retry_delay = delay;
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn max_concurrent_requests(mut self, max: usize) -> Self {
        self.max_concurrent_requests = max;
        self
    }

    pub fn build(self) -> Result<SolanaClient> {
        let keypair = self.keypair.ok_or_else(|| anyhow::anyhow!("Keypair is required"))?;

        SolanaClient::new(
            &self.rpc_url,
            self.ws_url.as_deref(),
            keypair,
            self.commitment,
        )
    }
}