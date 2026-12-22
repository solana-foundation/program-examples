use anchor_lang::prelude::*;

pub mod error;
pub mod instructions;
pub mod state;

pub use error::RateLimitError;
use instructions::*;
pub use state::{Bucket, BucketKind, BucketLimit, Vault, BUCKET_COUNT};

declare_id!("8uuAoanxj1GtA2fS1fpkA4qA79w7se4cmuMvGH2zkWKr");

#[program]
pub mod rate_limit {
    use super::*;

    pub fn initialize(ctx: Context<Initialize>, id: u64, limits: [BucketLimit; BUCKET_COUNT]) -> Result<()> {
        instructions::initialize(ctx, id, limits)
    }

    pub fn withdraw(ctx: Context<Withdraw>, amount: u64) -> Result<()> {
        instructions::withdraw(ctx, amount)
    }
}
