use crate::instructions::CreateMint;
use anchor_lang::prelude::*;
use anchor_spl::{
    token_2022::spl_token_2022::{
        extension::{
            interest_bearing_mint::InterestBearingConfig, BaseStateWithExtensions, ExtensionType, StateWithExtensions,
        },
        state::Mint as MintState,
    },
    token_interface::{
        interest_bearing_mint_initialize, interest_bearing_mint_update_rate,
        spl_pod::optional_keys::OptionalNonZeroPubkey, InterestBearingMintInitialize, InterestBearingMintUpdateRate,
        Mint, Token2022,
    },
};

pub fn process_initialize_interest_bearing(ctx: Context<CreateMint>, rate: i16) -> Result<()> {
    ctx.accounts.allocate(ExtensionType::InterestBearingConfig)?;

    // Initialize the InterestBearingConfig extension
    interest_bearing_mint_initialize(
        CpiContext::new(
            ctx.accounts.token_program.key(),
            InterestBearingMintInitialize {
                token_program_id: ctx.accounts.token_program.to_account_info(),
                mint: ctx.accounts.mint_account.to_account_info(),
            },
        ),
        Some(ctx.accounts.payer.key()),
        rate,
    )?;

    ctx.accounts.initialize_mint()?;

    check_mint_data(&ctx.accounts.mint_account.to_account_info(), &ctx.accounts.payer.key())?;
    Ok(())
}

pub fn process_update_rate(ctx: Context<UpdateRate>, rate: i16) -> Result<()> {
    interest_bearing_mint_update_rate(
        CpiContext::new(
            ctx.accounts.token_program.key(),
            InterestBearingMintUpdateRate {
                token_program_id: ctx.accounts.token_program.to_account_info(),
                mint: ctx.accounts.mint_account.to_account_info(),
                rate_authority: ctx.accounts.authority.to_account_info(),
            },
        ),
        rate,
    )?;

    check_mint_data(&ctx.accounts.mint_account.to_account_info(), &ctx.accounts.authority.key())?;
    Ok(())
}

#[derive(Accounts)]
pub struct UpdateRate<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,
    #[account(mut)]
    pub mint_account: InterfaceAccount<'info, Mint>,

    pub token_program: Program<'info, Token2022>,
    pub system_program: Program<'info, System>,
}

fn check_mint_data(mint_account_info: &AccountInfo, authority_key: &Pubkey) -> Result<()> {
    let mint_data = mint_account_info.data.borrow();
    let mint_with_extension = StateWithExtensions::<MintState>::unpack(&mint_data)?;
    let extension_data = mint_with_extension.get_extension::<InterestBearingConfig>()?;

    assert_eq!(extension_data.rate_authority, OptionalNonZeroPubkey::try_from(Some(*authority_key))?);

    msg!("{:?}", extension_data);
    Ok(())
}
