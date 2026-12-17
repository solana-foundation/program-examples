use anchor_lang::prelude::*;

use crate::{
    error::TimelockError,
    state::{Action, Proposal, Vault},
};

#[derive(Accounts)]
pub struct Execute<'info> {
    #[account(mut, has_one = admin @ TimelockError::Unauthorized)]
    pub vault: Account<'info, Vault>,
    #[account(mut, has_one = vault @ TimelockError::WrongVault, close = admin)]
    pub proposal: Account<'info, Proposal>,
    /// CHECK: Verified by vault.has_one = admin; receives the closed proposal rent.
    #[account(mut)]
    pub admin: UncheckedAccount<'info>,
    /// CHECK: Verified against Action::Withdraw::destination when executing a withdrawal.
    #[account(mut)]
    pub destination: Option<UncheckedAccount<'info>>,
}

pub fn execute(ctx: Context<Execute>) -> Result<()> {
    require!(ctx.remaining_accounts.is_empty(), TimelockError::UnexpectedAccount);

    let proposal = &ctx.accounts.proposal;
    require!(Clock::get()?.unix_timestamp >= proposal.eta, TimelockError::NotReady);

    match proposal.action {
        Action::Withdraw { amount, destination: expected_destination } => {
            let destination = ctx.accounts.destination.as_ref().ok_or(TimelockError::WrongDestination)?;
            require_keys_eq!(destination.key(), expected_destination, TimelockError::WrongDestination);

            let vault_info = ctx.accounts.vault.to_account_info();
            let rent_min = Rent::get()?.minimum_balance(vault_info.data_len());
            let remaining = vault_info.lamports().checked_sub(amount).ok_or(TimelockError::BelowRentExemption)?;
            require!(remaining >= rent_min, TimelockError::BelowRentExemption);

            ctx.accounts.vault.sub_lamports(amount)?;
            destination.add_lamports(amount)?;
        }
        Action::SetDelay { delay } => {
            require!(ctx.accounts.destination.is_none(), TimelockError::UnexpectedAccount);
            ctx.accounts.vault.delay = delay;
        }
    }

    Ok(())
}
