use anchor_lang::prelude::*;

use crate::{
    error::TimelockError,
    state::{Proposal, Vault},
};

#[derive(Accounts)]
pub struct Cancel<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(has_one = admin @ TimelockError::Unauthorized)]
    pub vault: Account<'info, Vault>,
    #[account(mut, has_one = vault @ TimelockError::WrongVault, close = admin)]
    pub proposal: Account<'info, Proposal>,
}

pub fn cancel(_ctx: Context<Cancel>) -> Result<()> {
    Ok(())
}
