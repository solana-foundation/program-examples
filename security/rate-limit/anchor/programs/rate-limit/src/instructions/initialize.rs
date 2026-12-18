use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::AssociatedToken,
    token::{Mint, Token, TokenAccount},
};

use crate::state::{Bucket, BucketLimit, Vault, BUCKET_COUNT};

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
    pub mint: Account<'info, Mint>,
    #[account(
        init_if_needed,
        payer = admin,
        associated_token::mint = mint,
        associated_token::authority = vault,
    )]
    pub vault_token_account: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

pub fn initialize(ctx: Context<Initialize>, id: u64, limits: [BucketLimit; BUCKET_COUNT]) -> Result<()> {
    Vault::check_limits(&limits)?;

    let now = Clock::get()?.unix_timestamp;
    let buckets = [Bucket::from_limit(limits[0]), Bucket::from_limit(limits[1])];
    ctx.accounts.vault.set_inner(Vault {
        bump: ctx.bumps.vault,
        id,
        admin: ctx.accounts.admin.key(),
        mint: ctx.accounts.mint.key(),
        last_update: now,
        buckets,
    });
    Ok(())
}
