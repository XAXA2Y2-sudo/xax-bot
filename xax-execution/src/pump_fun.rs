//! Pump.fun bonding curve client for trading

use anyhow::{anyhow, Result};
use solana_sdk::{
    instruction::{AccountMeta, Instruction},
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    system_instruction,
    transaction::{Transaction, VersionedTransaction},
};
use solana_sdk::compute_budget::ComputeBudgetInstruction;
use spl_associated_token_account::get_associated_token_address;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{debug, error, info, warn};

use xax_core::types::*;
use xax_core::constants::*;
use xax_core::constants::pump_fun::*;
use xax_core::constants::discriminators::*;
use xax_core::constants::trading::*;
use xax_execution::client::SolanaClient;
use xax_core::traits::*;

/// Pump.fun bonding curve client
pub struct PumpFunClient {
    client: Arc<SolanaClient>,
    program_id: Pubkey,
    config: PumpFunConfig,
}

/// Pump.fun configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PumpFunConfig {
    pub program_id: Pubkey,
    pub priority_fee_lamports: u64,
    pub slippage_bps: u16,
    pub compute_units: u32,
    pub use_jito_bundles: bool,
    pub jito_tip_lamports: u64,
    pub max_slippage_bps: u16,
    pub min_liquidity_sol: f64,
    pub min_holder_count: u32,
}

impl Default for PumpFunConfig {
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
        }
    }
}

/// Bonding curve state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BondingCurveState {
    pub discriminator: [u8; 8],
    pub virtual_sol_reserves: u64,
    pub virtual_token_reserves: u64,
    pub real_sol_reserves: u64,
    pub real_token_reserves: u64,
    pub token_total_supply: u64,
    pub complete: bool,
    pub creator: Pubkey,
    pub created_at: i64,
}

/// Pump.fun token metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PumpFunTokenMetadata {
    pub mint: Pubkey,
    pub name: String,
    pub symbol: String,
    pub uri: String,
    pub decimals: u8,
    pub supply: u64,
    pub creator: Pubkey,
    pub created_at: i64,
    pub is_mutable: bool,
}

/// Trade result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PumpFunTradeResult {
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

impl PumpFunClient {
    /// Create a new Pump.fun client
    pub fn new(client: Arc<SolanaClient>, config: PumpFunConfig) -> Self {
        Self {
            client,
            program_id: config.program_id,
            config,
        }
    }

    /// Get bonding curve state
    pub async fn get_bonding_curve(&self, token_mint: &Pubkey) -> Result<BondingCurveState> {
        let bonding_curve_pda = Self::get_bonding_curve_pda(token_mint);
        let account = self.client.get_account(&bonding_curve_pda).await?;

        if let Some(account) = account {
            Self::parse_bonding_curve(&account.data)
        } else {
            Err(anyhow::anyhow!("Bonding curve not found for token: {}", token_mint))
        }
    }

    /// Get bonding curve PDA
    pub fn get_bonding_curve_pda(token_mint: &Pubkey) -> Pubkey {
        let (pda, _) = Pubkey::find_program_address(
            &[b"bonding-curve", token_mint.as_ref()],
            &PUMP_FUN_PROGRAM_ID,
        );
        pda
    }

    /// Parse bonding curve state from account data
    fn parse_bonding_curve(data: &[u8]) -> Result<BondingCurveState> {
        if data.len() < 8 + 8 * 6 + 1 + 32 + 8 {
            return Err(anyhow::anyhow!("Invalid bonding curve data length: {}", data.len()));
        }

        let discriminator: [u8; 8] = data[0..8].try_into().unwrap();

        let virtual_sol_reserves = u64::from_le_bytes(data[8..16].try_into().unwrap());
        let virtual_token_reserves = u64::from_le_bytes(data[16..24].try_into().unwrap());
        let real_sol_reserves = u64::from_le_bytes(data[24..32].try_into().unwrap());
        let real_token_reserves = u64::from_le_bytes(data[32..40].try_into().unwrap());
        let token_total_supply = u64::from_le_bytes(data[40..48].try_into().unwrap());
        let complete = data[48] != 0;
        let creator = Pubkey::new_from_array(data[49..81].try_into().unwrap());
        let created_at = i64::from_le_bytes(data[81..89].try_into().unwrap());

        Ok(BondingCurveState {
            discriminator,
            virtual_sol_reserves,
            virtual_token_reserves,
            real_sol_reserves,
            real_token_reserves,
            token_total_supply,
            complete,
            creator,
            created_at,
        })
    }

    /// Calculate price in SOL per token
    pub fn calculate_price(&self, state: &BondingCurveState) -> f64 {
        if state.virtual_token_reserves == 0 {
            return 0.0;
        }
        (state.virtual_sol_reserves as f64 / 1e9) / (state.virtual_token_reserves as f64)
    }

    /// Calculate tokens received for SOL amount
    pub fn calculate_tokens_for_sol(&self, state: &BondingCurveState, sol_amount: f64) -> u64 {
        let sol_lamports = (sol_amount * 1e9) as u128;
        let sol_reserves = state.virtual_sol_reserves as u128;
        let token_reserves = state.virtual_token_reserves as u128;

        if sol_reserves + sol_lamports == 0 {
            return 0;
        }

        // x * y = k formula
        let tokens_out = token_reserves.saturating_sub(
            (sol_reserves * token_reserves) / (sol_reserves + sol_lamports)
        );

        tokens_out as u64
    }

    /// Calculate SOL received for token amount
    pub fn calculate_sol_for_tokens(&self, state: &BondingCurveState, token_amount: u64) -> u64 {
        let token_amount = token_amount as u128;
        let sol_reserves = state.virtual_sol_reserves as u128;
        let token_reserves = state.virtual_token_reserves as u128;

        if token_reserves <= token_amount {
            return state.virtual_sol_reserves;
        }

        let sol_out = sol_reserves - (sol_reserves * token_reserves) / (token_reserves + token_amount);
        sol_out as u64
    }

    /// Buy tokens on bonding curve
    pub async fn buy(
        &self,
        token_mint: &Pubkey,
        sol_amount: f64,
        slippage_bps: u16,
    ) -> Result<PumpFunTradeResult> {
        let start = Instant::now();

        // Get bonding curve state
        let bonding_curve = self.get_bonding_curve(token_mint).await?;

        // Check if graduated
        if bonding_curve.complete {
            return Err(anyhow::anyhow!("Token already graduated"));
        }

        // Check liquidity
        let liquidity_sol = bonding_curve.real_sol_reserves as f64 / 1e9;
        if liquidity_sol < 1.0 {
            return Err(anyhow::anyhow!("Insufficient liquidity: {} SOL", liquidity_sol));
        }

        // Calculate expected tokens
        let expected_tokens = self.calculate_tokens_for_sol(&bonding_curve, sol_amount);
        let min_tokens = (expected_tokens as f64 * (1.0 - slippage_bps as f64 / 10000.0)) as u64;

        // Build buy instruction
        let instruction = self.build_buy_instruction(token_mint, sol_amount, min_tokens)?;

        // Build transaction
        let signature = self.send_instruction(instruction).await?;

        let price = self.calculate_price(&bonding_curve);
        let actual_tokens = self.calculate_tokens_for_sol(&bonding_curve, sol_amount);

        Ok(PumpFunTradeResult {
            signature,
            token_mint: *token_mint,
            amount_sol: sol_amount,
            amount_tokens: actual_tokens,
            price_sol_per_token: price,
            fees_paid: 0, // Would be calculated from transaction
            slippage_bps,
            is_bundle: false,
            bundle_id: None,
            timestamp: chrono::Utc::now(),
        })
    }

    /// Sell tokens on bonding curve
    pub async fn sell(
        &self,
        token_mint: &Pubkey,
        token_amount: u64,
        slippage_bps: u16,
    ) -> Result<PumpFunTradeResult> {
        let start = Instant::now();

        // Get bonding curve state
        let bonding_curve = self.get_bonding_curve(token_mint).await?;

        // Check if graduated
        if bonding_curve.complete {
            return Err(anyhow::anyhow!("Token already graduated - use Raydium"));
        }

        // Calculate expected SOL
        let expected_sol = self.calculate_sol_for_tokens(&bonding_curve, token_amount);
        let min_sol = (expected_sol as f64 * (1.0 - slippage_bps as f64 / 10000.0)) as u64;

        // Build sell instruction
        let instruction = self.build_sell_instruction(token_mint, token_amount, min_sol)?;

        // Build transaction
        let signature = self.send_instruction(instruction).await?;

        let price = self.calculate_price(&bonding_curve);
        let actual_sol = self.calculate_sol_for_tokens(&bonding_curve, token_amount);

        Ok(PumpFunTradeResult {
            signature,
            token_mint: *token_mint,
            amount_sol: actual_sol as f64 / 1e9,
            amount_tokens: token_amount,
            price_sol_per_token: self.calculate_price(&bonding_curve),
            fees_paid: 0,
            slippage_bps,
            is_bundle: false,
            bundle_id: None,
            timestamp: chrono::Utc::now(),
        })
    }

    /// Build buy instruction
    fn build_buy_instruction(
        &self,
        token_mint: &Pubkey,
        sol_amount: f64,
        min_tokens: u64,
    ) -> Result<Instruction> {
        let bonding_curve_pda = Self::get_bonding_curve_pda(token_mint);
        let associated_bonding_curve = Self::get_associated_bonding_curve(token_mint);
        let user_ata = get_associated_token_address(&self.client.pubkey(), token_mint);

        let sol_lamports = (sol_amount * 1e9) as u64;

        let accounts = vec![
            AccountMeta::new(self.program_id, false),  // Program
            AccountMeta::new(bonding_curve_pda, false), // Bonding curve
            AccountMeta::new(associated_bonding_curve, false), // Associated bonding curve
            AccountMeta::new(user_ata, false),          // User ATA
            AccountMeta::new(self.client.pubkey(), true), // User
            AccountMeta::new(solana_sdk::system_program::ID, false), // System program
            AccountMeta::new(spl_token::ID, false),     // Token program
            AccountMeta::new(PUMP_FUN_PROGRAM_ID, false), // Pump.fun program
        ];

        let mut data = Vec::new();
        data.extend_from_slice(&BUY); // Discriminator
        data.extend_from_slice(&sol_amount.to_le_bytes()); // SOL amount
        data.extend_from_slice(&min_tokens.to_le_bytes()); // Min tokens

        Ok(Instruction {
            program_id: PUMP_FUN_PROGRAM_ID,
            accounts,
            data,
        })
    }

    /// Build sell instruction
    fn build_sell_instruction(
        &self,
        token_mint: &Pubkey,
        token_amount: u64,
        min_sol: u64,
    ) -> Result<Instruction> {
        let bonding_curve_pda = Self::get_bonding_curve_pda(token_mint);
        let associated_bonding_curve = Self::get_associated_bonding_curve(token_mint);
        let user_ata = get_associated_token_address(&self.client.pubkey(), token_mint);

        let accounts = vec![
            AccountMeta::new(self.program_id, false),
            AccountMeta::new(bonding_curve_pda, false),
            AccountMeta::new(associated_bonding_curve, false),
            AccountMeta::new(user_ata, false),
            AccountMeta::new(self.client.pubkey(), true),
            AccountMeta::new(solana_sdk::system_program::ID, false),
            AccountMeta::new(spl_token::ID, false),
            AccountMeta::new(PUMP_FUN_PROGRAM_ID, false),
        ];

        let mut data = Vec::new();
        data.extend_from_slice(&SELL);
        data.extend_from_slice(&token_amount.to_le_bytes());
        data.extend_from_slice(&min_sol.to_le_bytes());

        Ok(Instruction {
            program_id: PUMP_FUN_PROGRAM_ID,
            accounts,
            data,
        })
    }

    /// Get associated bonding curve PDA
    fn get_associated_bonding_curve(token_mint: &Pubkey) -> Pubkey {
        let (pda, _) = Pubkey::find_program_address(
            &[b"associated-bonding-curve", token_mint.as_ref()],
            &PUMP_FUN_PROGRAM_ID,
        )
        pda
    }

    /// Send instruction via transaction
    async fn send_instruction(&self, instruction: Instruction) -> Result<String> {
        // Build transaction
        let blockhash = self.client.get_latest_blockhash_with_retry(3).await?;

        let message = Message::new(&[instruction], Some(&self.client.pubkey()));
        let mut transaction = Transaction::new_unsigned(message);
        transaction.sign(&[self.client.keypair()], blockhash);

        let versioned = VersionedTransaction::from(transaction);
        let signature = self.client.send_and_confirm(&versioned).await?;

        Ok(signature.to_string())
    }

    /// Get token metadata
    pub async fn get_token_metadata(&self, token_mint: &Pubkey) -> Result<PumpFunTokenMetadata> {
        // Would fetch from Metaplex metadata program
        // This is a placeholder
        Ok(PumpFunTokenMetadata {
            mint: *token_mint,
            name: "Unknown".to_string(),
            symbol: "UNK".to_string(),
            uri: "".to_string(),
            decimals: 6,
            supply: 1_000_000_000,
            creator: Pubkey::default(),
            created_at: chrono::Utc::now().timestamp(),
            is_mutable: false,
        })
    }

    /// Get new token listings
    pub async fn get_new_listings(&self, limit: usize) -> Result<Vec<Pubkey>> {
        // Would query pump.fun API or indexer
        // Placeholder
        Ok(vec![])
    }

    /// Check if token is graduated
    pub async fn is_graduated(&self, token_mint: &Pubkey) -> Result<bool> {
        let bonding_curve = self.get_bonding_curve(token_mint).await?;
        Ok(bonding_curve.complete)
    }

    /// Get token price
    pub async fn get_price(&self, token_mint: &Pubkey) -> Result<f64> {
        let bonding_curve = self.get_bonding_curve(token_mint).await?;
        Ok(self.calculate_price(&bonding_curve))
    }

    /// Estimate buy output
    pub async fn estimate_buy(&self, token_mint: &Pubkey, sol_amount: f64) -> Result<u64> {
        let bonding_curve = self.get_bonding_curve(token_mint).await?;
        Ok(self.calculate_tokens_for_sol(&bonding_curve, sol_amount))
    }

    /// Estimate sell output
    pub async fn estimate_sell(&self, token_mint: &Pubkey, token_amount: u64) -> Result<u64> {
        let bonding_curve = self.get_bonding_curve(token_mint).await?;
        Ok(self.calculate_sol_for_tokens(&bonding_curve, token_amount))
    }

    /// Check if token meets buy criteria
    pub async fn check_buy_criteria(&self, token_mint: &Pubkey, config: &PumpFunConfig) -> Result<bool> {
        let bonding_curve = self.get_bonding_curve(token_mint).await?;

        // Check if graduated
        if bonding_curve.complete {
            return Ok(false);
        }

        // Check liquidity
        let liquidity_sol = bonding_curve.real_sol_reserves as f64 / 1e9;
        if liquidity_sol < config.min_liquidity_sol {
            return Ok(false);
        }

        // Check holder count (would need additional API call)
        // Placeholder

        // Check price threshold
        let price = self.calculate_price(&bonding_curve);
        if price == 0.0 {
            return Ok(false);
        }

        Ok(true)
    }
}

/// Pump.fun instruction discriminators
mod discriminators {
    use solana_sdk::pubkey::Pubkey;

    pub const BUY: [u8; 8] = [0x66, 0x06, 0x3d, 0x12, 0x01, 0xda, 0xbe, 0xef];
    pub const SELL: [u8; 8] = [0x33, 0xe6, 0x85, 0xa4, 0x01, 0xda, 0xbe, 0xef];
    pub const CREATE: [u8; 8] = [0x1a, 0xb5, 0xc7, 0x2e, 0x01, 0xda, 0xbe, 0xef];
    pub const MIGRATE: [u8; 8] = [0x4d, 0x69, 0x67, 0x72, 0x61, 0x74, 0x65, 0x00];
}

/// Associated token account helper
fn get_associated_token_address(owner: &Pubkey, mint: &Pubkey) -> Pubkey {
    spl_associated_token_account::get_associated_token_address(owner, mint)
}