use anchor_lang::prelude::*;

pub mod errors;
pub mod instructions;
pub mod state;
pub use instructions::*;

declare_id!("5AiWy7NCz7dVjgsiZpUCYCf2MMh9VQSy5d6xW1ohAUy2");

#[program]
pub mod token_metadata {
    use super::*;

    pub fn create_wallet_mint(ctx: Context<CreateWalletMint>, _decimals: u8, info: TokenInfo) -> Result<()> {
        wallet::create_wallet(ctx, info)
    }

    pub fn create_pda_mint(ctx: Context<CreatePdaMint>, info: TokenInfo) -> Result<()> {
        pda::create_pda(ctx, info)
    }

    pub fn mint_token(ctx: Context<MintToken>, amount: u64) -> Result<()> {
        pda::mint(ctx, amount)
    }

    pub fn create_collection(ctx: Context<CreateNft>) -> Result<()> {
        ctx.accounts.create(ctx.bumps.mint_authority, None)
    }

    pub fn mint_nft(ctx: Context<MintNft>) -> Result<()> {
        ctx.accounts.asset.create(ctx.bumps.asset.mint_authority, Some(ctx.accounts.collection_mint.key()))
    }

    pub fn verify_collection(ctx: Context<VerifyCollectionMint>) -> Result<()> {
        ctx.accounts.verify_collection(&ctx.bumps)
    }
}
