use super::{create_metadata, TokenInfo};
use anchor_lang::prelude::*;
use anchor_spl::{
    metadata::{CreateMetadataAccountsV3, Metadata},
    token::{Mint, Token},
};

#[derive(Accounts)]
#[instruction(_decimals: u8)]
pub struct CreateWalletMint<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,

    /// CHECK: Seeds enforce the Metaplex metadata PDA for this mint.
    #[account(
        mut,
        seeds = [b"metadata", token_metadata_program.key().as_ref(), mint_account.key().as_ref()],
        bump,
        seeds::program = token_metadata_program.key(),
    )]
    pub metadata_account: UncheckedAccount<'info>,
    // Create new mint account
    #[account(
        init,
        payer = payer,
        mint::decimals = _decimals,
        mint::authority = payer.key(),
    )]
    pub mint_account: Account<'info, Mint>,

    pub token_metadata_program: Program<'info, Metadata>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

pub(crate) fn create_wallet(ctx: Context<CreateWalletMint>, info: TokenInfo) -> Result<()> {
    create_metadata(
        CpiContext::new(
            ctx.accounts.token_metadata_program.key(),
            CreateMetadataAccountsV3 {
                metadata: ctx.accounts.metadata_account.to_account_info(),
                mint: ctx.accounts.mint_account.to_account_info(),
                mint_authority: ctx.accounts.payer.to_account_info(),
                update_authority: ctx.accounts.payer.to_account_info(),
                payer: ctx.accounts.payer.to_account_info(),
                system_program: ctx.accounts.system_program.to_account_info(),
                rent: ctx.accounts.rent.to_account_info(),
            },
        ),
        info,
    )
}
