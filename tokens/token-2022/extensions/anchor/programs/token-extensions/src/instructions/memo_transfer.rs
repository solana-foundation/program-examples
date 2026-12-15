use crate::instructions::CreateTokenAccount;
use anchor_lang::prelude::*;
use anchor_spl::{
    token_2022::spl_token_2022::extension::ExtensionType,
    token_interface::{memo_transfer_disable, memo_transfer_initialize, MemoTransfer, Token2022, TokenAccount},
};

pub fn process_initialize_memo_transfer(ctx: Context<CreateTokenAccount>) -> Result<()> {
    ctx.accounts.allocate(ExtensionType::MemoTransfer)?;

    ctx.accounts.initialize_token_account()?;

    // Initialize the memo transfer extension
    memo_transfer_initialize(CpiContext::new(
        ctx.accounts.token_program.key(),
        MemoTransfer {
            token_program_id: ctx.accounts.token_program.to_account_info(),
            account: ctx.accounts.token_account.to_account_info(),
            owner: ctx.accounts.payer.to_account_info(),
        },
    ))?;
    Ok(())
}

pub fn process_disable(ctx: Context<Disable>) -> Result<()> {
    memo_transfer_disable(CpiContext::new(
        ctx.accounts.token_program.key(),
        MemoTransfer {
            token_program_id: ctx.accounts.token_program.to_account_info(),
            account: ctx.accounts.token_account.to_account_info(),
            owner: ctx.accounts.owner.to_account_info(),
        },
    ))?;
    Ok(())
}

#[derive(Accounts)]
pub struct Disable<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(
        mut,
        token::authority = owner,
    )]
    pub token_account: InterfaceAccount<'info, TokenAccount>,
    pub token_program: Program<'info, Token2022>,
}
