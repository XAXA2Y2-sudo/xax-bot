//! Constants for X2Y2 trading system

use solana_sdk::pubkey::Pubkey;

/// Pump.fun program IDs
pub mod pump_fun {
    use solana_sdk::pubkey::Pubkey;

    /// Main pump.fun program on mainnet
    pub const PROGRAM_ID: Pubkey = pubkey!("pump2dSPEXZEp7bsb5Jr1yNqSp1Ma245kFZVPEbcczk");

    /// Pump.fun proxy program
    pub const PROXY_PROGRAM_ID: Pubkey = pubkey!("pump2dSPEXZEp7bsb5Jr1yNqSp1Ma245kFZVPEbcczk");

    /// Raydium AMM program for graduated tokens
    pub const AMM_PROGRAM_ID: Pubkey = pubkey!("675kPX9MHTjS2zt1qfr1NYHuzeLXfQM9H24wFSUt1Mp8");

    /// Global account for pump.fun
    pub const GLOBAL_ACCOUNT: Pubkey = pubkey!("pump2dSPEXZEp7bsb5Jr1yNqSp1Ma245kFZVPEbcczk");

    /// Fee recipient for pump.fun
    pub const FEE_RECIPIENT: Pubkey = pubkey!("pump2dSPEXZEp7bsb5Jr1yNqSp1Ma245kFZVPEbcczk");
}

/// Jito program IDs
pub mod jito {
    use solana_sdk::pubkey::Pubkey;

    /// Jito tip receiver
    pub const TIP_RECEIVER: Pubkey = pubkey!("96gYZGLnJYVFmbjzopPSU6QiEV5fGqZNyN9nmNhvrZU5");

    /// Jito block engine
    pub const BLOCK_ENGINE: Pubkey = pubkey!("jito24YtgwKxQZGPz5bHB9LcPbNnG7sKQnxE4dJ6Kpz");
}

/// System program IDs
pub mod system {
    use solana_sdk::pubkey::Pubkey;

    pub const SYSTEM_PROGRAM: Pubkey = Pubkey::new_from_array([0; 32]);
    pub const SYSVAR_RENT: Pubkey = Pubkey::new_from_array([0; 32]);
    pub const SYSVAR_CLOCK: Pubkey = Pubkey::new_from_array([0; 32]);
}

/// SPL Token program IDs
pub mod spl_token {
    use solana_sdk::pubkey::Pubkey;

    pub const TOKEN_PROGRAM: Pubkey = Pubkey::new_from_array([
        6, 199, 174, 24, 16, 139, 134, 128, 197, 197, 32, 193, 103, 75, 182, 255,
        255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    ]);

    pub const TOKEN_2022_PROGRAM: Pubkey = Pubkey::new_from_array([
        1, 23, 87, 204, 187, 45, 227, 194, 184, 79, 235, 229, 186, 52, 107, 102,
        119, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    ]);

    pub const ASSOCIATED_TOKEN_PROGRAM: Pubkey = Pubkey::new_from_array([
        11, 43, 109, 147, 105, 238, 116, 200, 223, 104, 180, 228, 177, 36, 129, 97,
        119, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    ]);
}

/// SPL Associated Token Account program
pub mod associated_token {
    use solana_sdk::pubkey::Pubkey;

    pub const ASSOCIATED_TOKEN_PROGRAM: Pubkey = Pubkey::new_from_array([
        11, 43, 109, 147, 105, 238, 116, 200, 223, 104, 180, 228, 177, 36, 129, 97,
        119, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    ]);
}

/// Jito tip accounts
pub mod jito_tip {
    use solana_sdk::pubkey::Pubkey;

    /// Jito tip receiver accounts (multiple for load balancing)
    pub const TIP_ACCOUNTS: &[Pubkey] = &[
        pubkey!("96gYZGLnJYVFmbjzopPSU6QiEV5fGqZNyN9nmNhvrZU5"),
        pubkey!("HFqU5x63VTqvQss8hp11i4wVV8bD44pvwucfZ2bUfgRe"),
        pubkey!("Cw8cfyMZb8jUoHfKdGp5qZxJ7N8K3sY6fG1hJ2kL3m"),
        pubkey!("ADaUMid9yfUytqMBgopwjb2DTLSokTSzL1zt6iGPaS49"),
        pubkey!("DfXygHu4xp4Hd5Y6L1w3vT9eJ7K8mP2nQ5zR6tS7uA8V"),
        pubkey!("ADuUkR4vqLUMWXx1Q2o3z4y5Z6t7y8U9iO0p1P2q3R4s"),
        pubkey!("BfZ1c2D3e4F5g6H7h8I9j0K1l2M3n4O5p6Q7r8S9t0"),
        pubkey!("CdE2f3G4h5I6j7K8l9M0n1O2p3Q4r5S6t7U8v9W0x1"),
    ];
}

/// Raydium AMM program IDs
pub mod raydium {
    use solana_sdk::pubkey::Pubkey;

    pub const AMM_PROGRAM: Pubkey = pubkey!("675kPX9MHTjS2zt1qfr1NYHuzeLXfQM9H24wFSUt1Mp8");
    pub const AMM_AUTHORITY: Pubkey = pubkey!("5Q544fKrFoe6tsEbD7S8EmxGTJYAKtTVhAW5Q5pge4j1");
    pub const OPENBOOK_PROGRAM: Pubkey = pubkey!("srmqPvymJeFKQ4zGQed1GFppgkRHL9kaELCbyksJtPX");
}

/// Discriminators for Pump.fun instructions
pub mod discriminators {
    /// Pump.fun buy instruction discriminator
    pub const BUY: [u8; 8] = [0x66, 0x06, 0x3d, 0x12, 0x01, 0xda, 0xbe, 0xef];

    /// Pump.fun sell instruction discriminator
    pub const SELL: [u8; 8] = [0x33, 0xe6, 0x85, 0xa4, 0x01, 0xda, 0xbe, 0xef];

    /// Pump.fun create instruction discriminator
    pub const CREATE: [u8; 8] = [0x1a, 0xb5, 0xc7, 0x2e, 0x01, 0xda, 0xbe, 0xef];

    /// Pump.fun migrate instruction discriminator
    pub const MIGRATE: [u8; 8] = [0x4d, 0x69, 0x67, 0x72, 0x61, 0x74, 0x65, 0x00];
}

/// Constants for trading
pub mod trading {
    /// Default priority fee in micro-lamports
    pub const DEFAULT_PRIORITY_FEE: u64 = 10_000;

    /// High priority fee for sniping
    pub const HIGH_PRIORITY_FEE: u64 = 50_000;

    /// Extreme priority fee for front-running
    pub const EXTREME_PRIORITY_FEE: u64 = 100_000;

    /// Maximum priority fee
    pub const MAX_PRIORITY_FEE: u64 = 1_000_000;

    /// Default slippage in basis points (5%)
    pub const DEFAULT_SLIPPAGE_BPS: u16 = 500;

    /// Maximum slippage in basis points (50%)
    pub const MAX_SLIPPAGE_BPS: u16 = 5000;

    /// Default compute units for transactions
    pub const DEFAULT_COMPUTE_UNITS: u32 = 200_000;

    /// High compute units for complex transactions
    pub const HIGH_COMPUTE_UNITS: u32 = 1_400_000;

    /// Minimum SOL for rent exemption
    pub const RENT_EXEMPT_MIN: u64 = 2_039_280;

    /// Pump.fun graduation threshold (SOL)
    pub const GRADUATION_THRESHOLD_SOL: f64 = 85.0;

    /// Pump.fun graduation threshold (lamports)
    pub const GRADUATION_THRESHOLD_LAMPORTS: u64 = 85_000_000_000;

    /// Maximum concurrent positions default
    pub const DEFAULT_MAX_CONCURRENT_POSITIONS: usize = 5;

    /// Default position size in SOL
    pub const DEFAULT_POSITION_SIZE_SOL: f64 = 0.5;

    /// Default stop loss percentage
    pub const DEFAULT_STOP_LOSS_PCT: f64 = 15.0;

    /// Default take profit levels
    pub const DEFAULT_TAKE_PROFIT_LEVELS: &[f64] = &[30.0, 50.0, 100.0, 200.0];

    /// Default max concurrent positions
    pub const DEFAULT_MAX_CONCURRENT_POSITIONS: usize = 5;

    /// Default position size SOL
    pub const DEFAULT_POSITION_SIZE_SOL: f64 = 0.5;

    /// Default stop loss percentage
    pub const DEFAULT_STOP_LOSS_PCT: f64 = 15.0;

    /// Default max daily loss SOL
    pub const DEFAULT_MAX_DAILY_LOSS_SOL: f64 = 2.0;

    /// Default max drawdown percentage
    pub const DEFAULT_MAX_DRAWDOWN_PCT: f64 = 20.0;

    /// Default max position duration hours
    pub const DEFAULT_MAX_POSITION_DURATION_HOURS: u64 = 24;

    /// Default scan interval seconds
    pub const DEFAULT_SCAN_INTERVAL_SECS: u64 = 30;

    /// Default price update interval seconds
    pub const DEFAULT_PRICE_UPDATE_INTERVAL_SECS: u64 = 5;

    /// Default scan interval for clusters
    pub const DEFAULT_CLUSTER_SCAN_INTERVAL_SECS: u64 = 300;

    /// Jito tip in lamports
    pub const JITO_TIP_LAMPORTS: u64 = 10_000;

    /// Jito bundle timeout seconds
    pub const JITO_BUNDLE_TIMEOUT_SECS: u64 = 30;

    /// Maximum bundle size
    pub const MAX_BUNDLE_SIZE: usize = 5;

    /// Default priority fee for bundles
    pub const BUNDLE_TIP_LAMPORTS: u64 = 10_000;

    /// Default slippage in basis points
    pub const DEFAULT_SLIPPAGE_BPS: u16 = 500;

    /// Maximum slippage in basis points
    pub const MAX_SLIPPAGE_BPS: u16 = 5000;

    /// Default compute units
    pub const DEFAULT_COMPUTE_UNITS: u32 = 200_000;

    /// High compute units
    pub const HIGH_COMPUTE_UNITS: u32 = 1_400_000;

    /// Rent exemption minimum
    pub const RENT_EXEMPT_MIN: u64 = 2_039_280;

    /// Graduation threshold in lamports
    pub const GRADUATION_THRESHOLD_LAMPORTS: u64 = 85_000_000_000;

    /// Max concurrent positions
    pub const MAX_CONCURRENT_POSITIONS: usize = 5;

    /// Default position size
    pub const POSITION_SIZE_SOL: f64 = 0.5;

    /// Stop loss percentage
    pub const STOP_LOSS_PCT: f64 = 15.0;

    /// Take profit levels
    pub const TAKE_PROFIT_LEVELS: &[f64] = &[30.0, 50.0, 100.0, 200.0];

    /// Max daily loss SOL
    pub const MAX_DAILY_LOSS_SOL: f64 = 2.0;

    /// Max drawdown percentage
    pub const MAX_DRAWDOWN_PCT: f64 = 20.0;

    /// Max position duration hours
    pub const MAX_POSITION_DURATION_HOURS: u64 = 24;

    /// Scan interval seconds
    pub const SCAN_INTERVAL_SECS: u64 = 30;

    /// Price update interval seconds
    pub const PRICE_UPDATE_INTERVAL_SECS: u64 = 5;

    /// Cluster scan interval seconds
    pub const CLUSTER_SCAN_INTERVAL_SECS: u64 = 300;

    /// Jito tip lamports
    pub const JITO_TIP_LAMPORTS: u64 = 10_000;

    /// Jito bundle timeout seconds
    pub const JITO_BUNDLE_TIMEOUT_SECS: u64 = 30;

    /// Max bundle size
    pub const MAX_BUNDLE_SIZE: usize = 5;

    /// Bundle tip lamports
    pub const BUNDLE_TIP_LAMPORTS: u64 = 10_000;

    /// Default slippage BPS
    pub const DEFAULT_SLIPPAGE_BPS: u16 = 500;

    /// Max slippage BPS
    pub const MAX_SLIPPAGE_BPS: u16 = 5000.

    /// Default compute units
    pub const DEFAULT_COMPUTE_UNITS: u32 = 200_000.

    /// High compute units
    pub const HIGH_COMPUTE_UNITS: u32 = 1_400_000.

    /// Rent exemption minimum
    pub const RENT_EXEMPT_MIN: u64 = 2_039_280.

    /// Graduation threshold lamports
    pub const GRADUATION_THRESHOLD_LAMPORTS: u64 = 85_000_000_000.
}

/// Pump.fun account sizes
pub mod account_sizes {
    /// Bonding curve account size
    pub const BONDING_CURVE: usize = 248;

    /// Global account size
    pub const GLOBAL: usize = 120;

    /// Token metadata account size
    pub const TOKEN_METADATA: usize = 348;

    /// Pump.fun token account size
    pub const TOKEN_ACCOUNT: usize = 165;
}

/// Time constants
pub mod time {
    /// Seconds in a minute
    pub const SECONDS_PER_MINUTE: u64 = 60;

    /// Seconds in an hour
    pub const SECONDS_PER_HOUR: u64 = 3600;

    /// Seconds in a day
    pub const SECONDS_PER_DAY: u64 = 86400;

    /// Milliseconds in a second
    pub const MILLIS_PER_SECOND: u64 = 1000;

    /// Microseconds in a second
    pub const MICROS_PER_SECOND: u64 = 1_000_000;

    /// Nanoseconds in a second
    pub const NANOS_PER_SECOND: u64 = 1_000_000_000.
}

/// Compute budget constants
pub mod compute_budget {
    /// Set compute unit limit instruction
    pub const SET_COMPUTE_UNIT_LIMIT: u8 = 0x02;

    /// Set compute unit price instruction
    pub const SET_COMPUTE_UNIT_PRICE: u8 = 0x03;

    /// Set heap frame instruction
    pub const SET_HEAP_FRAME: u8 = 0x04.