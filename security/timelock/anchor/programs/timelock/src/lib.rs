use anchor_lang::prelude::*;

pub mod error;
pub mod instructions;
pub mod state;

pub use error::TimelockError;
use instructions::*;
pub use state::{Action, Proposal, Vault};

declare_id!("21ocGLz9gwTrRDFHpYrBJQiEnCGsGtCHcUUPVnjPvLn8");

#[program]
pub mod timelock {
    use super::*;

    pub fn initialize(ctx: Context<Initialize>, id: u64, delay: i64) -> Result<()> {
        instructions::initialize(ctx, id, delay)
    }

    pub fn propose_withdraw(ctx: Context<ProposeWithdraw>, amount: u64) -> Result<()> {
        instructions::propose_withdraw(ctx, amount)
    }

    pub fn propose_set_delay(ctx: Context<ProposeSetDelay>, delay: i64) -> Result<()> {
        instructions::propose_set_delay(ctx, delay)
    }

    pub fn execute(ctx: Context<Execute>) -> Result<()> {
        instructions::execute(ctx)
    }

    pub fn cancel(ctx: Context<Cancel>) -> Result<()> {
        instructions::cancel(ctx)
    }
}
