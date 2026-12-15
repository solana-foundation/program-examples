use crate::instructions::CreateMint;
use anchor_lang::prelude::*;
use anchor_spl::{
    token_2022::spl_token_2022::extension::ExtensionType,
    token_interface::{non_transferable_mint_initialize, NonTransferableMintInitialize},
};

pub fn process_initialize_non_transferable(ctx: Context<CreateMint>) -> Result<()> {
    ctx.accounts.allocate(ExtensionType::NonTransferable)?;

    non_transferable_mint_initialize(CpiContext::new(
        ctx.accounts.token_program.key(),
        NonTransferableMintInitialize {
            token_program_id: ctx.accounts.token_program.to_account_info(),
            mint: ctx.accounts.mint_account.to_account_info(),
        },
    ))?;

    ctx.accounts.initialize_mint()?;
    Ok(())
}
