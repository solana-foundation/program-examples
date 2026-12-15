use crate::instructions::CreateTokenAccount;
use anchor_lang::prelude::*;
use anchor_spl::{
    token_2022::spl_token_2022::extension::ExtensionType,
    token_interface::{immutable_owner_initialize, ImmutableOwnerInitialize},
};

pub fn process_initialize_immutable_owner(ctx: Context<CreateTokenAccount>) -> Result<()> {
    ctx.accounts.allocate(ExtensionType::ImmutableOwner)?;

    // Initialize the token account with the immutable owner extension
    immutable_owner_initialize(CpiContext::new(
        ctx.accounts.token_program.key(),
        ImmutableOwnerInitialize {
            token_program_id: ctx.accounts.token_program.to_account_info(),
            token_account: ctx.accounts.token_account.to_account_info(),
        },
    ))?;

    ctx.accounts.initialize_token_account()?;
    Ok(())
}
