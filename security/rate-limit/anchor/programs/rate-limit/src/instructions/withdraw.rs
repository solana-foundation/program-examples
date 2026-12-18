use anchor_lang::prelude::*;
use anchor_spl::token::{self, Token, TokenAccount, Transfer};

use crate::{error::RateLimitError, state::Vault};

#[derive(Accounts)]
pub struct Withdraw<'info> {
    pub admin: Signer<'info>,
    #[account(
        mut,
        has_one = admin @ RateLimitError::Unauthorized,
        seeds = [Vault::SEED_PREFIX, vault.admin.as_ref(), &vault.id.to_le_bytes()],
        bump = vault.bump,
    )]
    pub vault: Account<'info, Vault>,
    #[account(
        mut,
        associated_token::mint = vault.mint,
        associated_token::authority = vault,
    )]
    pub vault_token_account: Account<'info, TokenAccount>,
    #[account(mut, token::mint = vault.mint)]
    pub destination_token_account: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
}

pub fn withdraw(ctx: Context<Withdraw>, amount: u64) -> Result<()> {
    require!(amount > 0, RateLimitError::InvalidAmount);

    let vault = &mut ctx.accounts.vault;
    vault.consume(Clock::get()?.unix_timestamp, amount)?;

    let admin_key = vault.admin;
    let id_bytes = vault.id.to_le_bytes();
    let bump = [vault.bump];
    let signer_seeds: &[&[&[u8]]] = &[&[Vault::SEED_PREFIX, admin_key.as_ref(), &id_bytes, &bump]];

    token::transfer(
        CpiContext::new_with_signer(
            ctx.accounts.token_program.key(),
            Transfer {
                from: ctx.accounts.vault_token_account.to_account_info(),
                to: ctx.accounts.destination_token_account.to_account_info(),
                authority: ctx.accounts.vault.to_account_info(),
            },
            signer_seeds,
        ),
        amount,
    )
}
