//! Pump.fun account parsing and deserialization

use anyhow::{anyhow, Result};
use solana_sdk::pubkey::Pubkey;
use std::convert::TryFrom;

use xax_core::constants::*;
use xax_core::constants::pump_fun::*;
use xax_core::constants::discriminators::*;

/// Parse pump.fun account data
pub mod parser {
    use super::*;

    /// Parse bonding curve account
    pub fn parse_bonding_curve(data: &[u8]) -> Result<BondingCurveState> {
        if data.len() < 8 + 8 * 6 + 1 + 32 + 8 {
            return Err(anyhow::anyhow!(
                "Invalid bonding curve data length: {}",
                data.len()
            ));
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

    /// Parse token metadata account
    pub fn parse_token_metadata(data: &[u8]) -> Result<TokenMetadata> {
        // Metaplex token metadata format
        if data.len() < 1 + 32 + 4 {
            return Err(anyhow::anyhow!("Invalid metadata length"));
        }

        let key = data[0];
        let update_authority = Pubkey::new_from_array(data[1..33].try_into().unwrap());
        let mint = Pubkey::new_from_array(data[33..65].try_into().unwrap());

        // Parse name (string)
        let name_len = u32::from_le_bytes(data[65..69].try_into().unwrap()) as usize;
        let name_start = 69;
        let name_end = name_start + name_len;
        let name = String::from_utf8(data[name_start..name_end].to_vec())?;

        // Parse symbol
        let symbol_start = name_end;
        let symbol_len = u32::from_le_bytes(data[symbol_start..symbol_start+4].try_into().unwrap()) as usize;
        let symbol_end = symbol_start + 4 + symbol_len;
        let symbol = String::from_utf8(data[symbol_start+4..symbol_end].to_vec())?;

        // Parse URI
        let uri_start = symbol_end;
        let uri_len = u32::from_le_bytes(data[uri_start..uri_start+4].try_into().unwrap()) as usize;
        let uri_end = uri_start + 4 + uri_len;
        let uri = String::from_utf8(data[uri_start+4..uri_end].to_vec())?;

        // Parse remaining fields
        let fee_basis_points = u16::from_le_bytes(data[uri_end..uri_end+2].try_into().unwrap());
        let creators_verified = data[uri_end+2] != 0;
        let creators_share = data[uri_end+3];

        Ok(TokenMetadata {
            mint: Pubkey::default(), // Would be set from context
            name,
            symbol,
            uri,
            decimals: 6, // Default
            supply: 1_000_000_000,
            creator: Pubkey::default(),
            created_at: chrono::Utc::now().timestamp(),
            is_mutable: true,
        })
    }

    /// Parse global account
    pub fn parse_global(data: &[u8]) -> Result<GlobalAccount> {
        if data.len() < 8 + 32 + 8 + 8 + 8 + 1 {
            return Err(anyhow::anyhow!("Invalid global account length"));
        }

        let discriminator: [u8; 8] = data[0..8].try_into().unwrap();
        let authority = Pubkey::new_from_array(data[8..40].try_into().unwrap());
        let fee_recipient = Pubkey::new_from_array(data[40..72].try_into().unwrap());
        let initial_virtual_token_reserves = u64::from_le_bytes(data[72..80].try_into().unwrap());
        let initial_virtual_sol_reserves = u64::from_le_bytes(data[80..88].try_into().unwrap());
        let initial_real_token_reserves = u64::from_le_bytes(data[88..96].try_into().unwrap());
        let initial_real_sol_reserves = u64::from_le_bytes(data[96..104].try_into().unwrap());
        let fee_basis_points = u16::from_le_bytes(data[104..106].try_into().unwrap());
        let withdrawal_authority = Pubkey::new_from_array(data[106..138].try_into().unwrap());

        Ok(GlobalAccount {
            discriminator,
            authority,
            fee_recipient,
            initial_virtual_token_reserves,
            initial_virtual_sol_reserves,
            initial_real_token_reserves,
            initial_real_sol_reserves,
            fee_basis_points,
            withdrawal_authority,
        })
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

/// Token metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenMetadata {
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

/// Global account
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalAccount {
    pub discriminator: [u8; 8],
    pub authority: Pubkey,
    pub fee_recipient: Pubkey,
    pub initial_virtual_token_reserves: u64,
    pub initial_virtual_sol_reserves: u64,
    pub initial_real_token_reserves: u64,
    pub initial_real_sol_reserves: u64,
    pub fee_basis_points: u16,
    pub withdrawal_authority: Pubkey,
}

/// Calculate price from bonding curve
pub fn calculate_price(state: &BondingCurveState) -> f64 {
    if state.virtual_token_reserves == 0 {
        return 0.0;
    }
    (state.virtual_sol_reserves as f64 / 1e9) / (state.virtual_token_reserves as f64)
}

/// Calculate tokens for SOL
pub fn tokens_for_sol(state: &BondingCurveState, sol_amount: f64) -> u64 {
    let sol_lamports = (sol_amount * 1e9) as u128;
    let sol_reserves = state.virtual_sol_reserves as u128;
    let token_reserves = state.virtual_token_reserves as u128;

    if sol_reserves + sol_lamports == 0 {
        return 0;
    }

    let sol_lamports = (sol_amount * 1e9) as u128;
    let tokens_out = state.virtual_token_reserves as u128 -
        (state.virtual_sol_reserves as u128 * state.virtual_token_reserves as u128) /
        (state.virtual_sol_reserves as u128 + sol_lamports);

    tokens_out as u64
}

/// Calculate SOL for tokens
pub fn sol_for_tokens(state: &BondingCurveState, token_amount: u64) -> u64 {
    let token_amount = token_amount as u128;
    let sol_reserves = state.virtual_sol_reserves as u128;
    let token_reserves = state.virtual_token_reserves as u128;

    if token_reserves <= token_amount {
        return state.virtual_sol_reserves;
    }

    let sol_out = sol_reserves - (sol_reserves * token_reserves) / (token_reserves + token_amount);
    sol_out as u64
}

/// Check if token is graduated
pub fn is_graduated(state: &BondingCurveState) -> bool {
    state.complete
}

/// Get graduation progress (0.0 to 1.0)
pub fn graduation_progress(state: &BondingCurveState) -> f64 {
    if state.complete {
        return 1.0;
    }
    let current = state.real_sol_reserves as f64;
    let target = 85_000_000_000.0; // 85 SOL in lamports
    (current / target).min(1.0).max(0.0)
}

/// Calculate price impact for a buy
pub fn price_impact_buy(state: &BondingCurveState, sol_amount: f64) -> f64 {
    let current_price = calculate_price(state);
    let new_state = simulate_buy(state, sol_amount);
    let new_price = calculate_price(&new_state);

    if current_price == 0.0 {
        return 0.0;
    }
    (new_price - current_price) / current_price * 100.0
}

/// Calculate price impact for a sell
pub fn price_impact_sell(state: &BondingCurveState, token_amount: u64) -> f64 {
    let current_price = calculate_price(state);
    let new_state = simulate_sell(state, token_amount);
    let new_price = calculate_price(&new_state);

    if current_price == 0.0 {
        return 0.0;
    }
    (new_price - current_price) / current_price * 100.0
}

/// Simulate a buy on bonding curve
pub fn simulate_buy(state: &BondingCurveState, sol_amount: f64) -> BondingCurveState {
    let sol_lamports = (sol_amount * 1e9) as u128;
    let sol_reserves = state.virtual_sol_reserves as u128;
    let token_reserves = state.virtual_token_reserves as u128;

    let new_sol = sol_reserves + sol_lamports;
    let tokens_out = token_reserves - (sol_reserves * token_reserves) / new_sol;
    let new_token = token_reserves - tokens_out;

    BondingCurveState {
        discriminator: state.discriminator,
        virtual_sol_reserves: new_sol as u64,
        virtual_token_reserves: new_token as u64,
        real_sol_reserves: state.real_sol_reserves + (sol_lamports as u64),
        real_token_reserves: state.real_token_reserves + tokens_out as u64,
        token_total_supply: state.token_total_supply,
        complete: state.complete,
        creator: state.creator,
        created_at: state.created_at,
    }
}

/// Simulate a sell on bonding curve
pub fn simulate_sell(state: &BondingCurveState, token_amount: u64) -> BondingCurveState {
    let token_amount = token_amount as u128;
    let sol_reserves = state.virtual_sol_reserves as u128;
    let token_reserves = state.virtual_token_reserves as u128;

    let new_token = token_reserves + token_amount;
    let sol_out = sol_reserves - (sol_reserves * token_reserves) / new_token;

    BondingCurveState {
        discriminator: state.discriminator,
        virtual_sol_reserves: new_token as u64,
        virtual_token_reserves: new_token as u64,
        real_sol_reserves: state.real_sol_reserves - sol_out as u64,
        real_token_reserves: state.real_token_reserves + token_amount,
        token_total_supply: state.token_total_supply,
        complete: state.complete,
        creator: state.creator,
        created_at: state.created_at,
    }
}

/// Calculate slippage for a trade
pub fn calculate_slippage(
    state: &BondingCurveState,
    is_buy: bool,
    amount: f64,
) -> f64 {
    let current_price = calculate_price(state);
    let impacted_price = if is_buy {
        let new_state = simulate_buy(state, amount);
        calculate_price(&new_state)
    } else {
        let new_state = simulate_sell(state, amount as u64);
        calculate_price(&new_state)
    };

    if current_price == 0.0 {
        return 0.0;
    }

    (current_price - impacted_price) / current_price * 100.0
}