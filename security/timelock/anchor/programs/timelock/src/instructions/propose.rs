use anchor_lang::prelude::*;

use crate::{
    error::TimelockError,
    state::{Action, Proposal, Vault},
};

#[derive(Accounts)]
pub struct ProposeWithdraw<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(mut, has_one = admin @ TimelockError::Unauthorized)]
    pub vault: Account<'info, Vault>,
    #[account(
        init,
        payer = admin,
        space = Proposal::DISCRIMINATOR.len() + Proposal::INIT_SPACE,
        seeds = [Proposal::SEED_PREFIX, vault.key().as_ref(), &vault.next_proposal.to_le_bytes()],
        bump,
    )]
    pub proposal: Account<'info, Proposal>,
    /// CHECK: Stored as the withdrawal destination; validated against vault and proposal addresses.
    pub destination: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct ProposeSetDelay<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(mut, has_one = admin @ TimelockError::Unauthorized)]
    pub vault: Account<'info, Vault>,
    #[account(
        init,
        payer = admin,
        space = Proposal::DISCRIMINATOR.len() + Proposal::INIT_SPACE,
        seeds = [Proposal::SEED_PREFIX, vault.key().as_ref(), &vault.next_proposal.to_le_bytes()],
        bump,
    )]
    pub proposal: Account<'info, Proposal>,
    pub system_program: Program<'info, System>,
}

pub fn propose_withdraw(ctx: Context<ProposeWithdraw>, amount: u64) -> Result<()> {
    require!(amount > 0, TimelockError::InvalidAmount);
    let destination = ctx.accounts.destination.key();
    require!(
        destination != ctx.accounts.vault.key() && destination != ctx.accounts.proposal.key(),
        TimelockError::InvalidDestination,
    );

    record_proposal(&mut ctx.accounts.vault, &mut ctx.accounts.proposal, Action::Withdraw { amount, destination })
}

pub fn propose_set_delay(ctx: Context<ProposeSetDelay>, delay: i64) -> Result<()> {
    require!(Vault::is_valid_delay(delay), TimelockError::InvalidDelay);

    record_proposal(&mut ctx.accounts.vault, &mut ctx.accounts.proposal, Action::SetDelay { delay })
}

fn record_proposal(vault: &mut Account<Vault>, proposal: &mut Account<Proposal>, action: Action) -> Result<()> {
    let eta = Clock::get()?.unix_timestamp.checked_add(vault.delay).ok_or(TimelockError::ArithmeticOverflow)?;
    vault.next_proposal = vault.next_proposal.checked_add(1).ok_or(TimelockError::ArithmeticOverflow)?;

    proposal.set_inner(Proposal { vault: vault.key(), eta, action });
    Ok(())
}
