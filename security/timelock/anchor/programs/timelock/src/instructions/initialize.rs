use anchor_lang::prelude::*;

use crate::{error::TimelockError, state::Vault};

#[derive(Accounts)]
#[instruction(id: u64)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(
        init,
        payer = admin,
        space = Vault::DISCRIMINATOR.len() + Vault::INIT_SPACE,
        seeds = [Vault::SEED_PREFIX, admin.key().as_ref(), &id.to_le_bytes()],
        bump,
    )]
    pub vault: Account<'info, Vault>,
    pub system_program: Program<'info, System>,
}

pub fn initialize(ctx: Context<Initialize>, _id: u64, delay: i64) -> Result<()> {
    require!(Vault::is_valid_delay(delay), TimelockError::InvalidDelay);

    ctx.accounts.vault.set_inner(Vault { admin: ctx.accounts.admin.key(), delay, next_proposal: 0 });
    Ok(())
}
