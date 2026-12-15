use crate::instructions::CreateMint;
use anchor_lang::prelude::*;
use anchor_spl::{
    token_2022::spl_token_2022::{
        extension::{transfer_fee::TransferFeeConfig, BaseStateWithExtensions, ExtensionType, StateWithExtensions},
        state::Mint as MintState,
    },
    token_interface::{spl_pod::optional_keys::OptionalNonZeroPubkey, transfer_fee_initialize, TransferFeeInitialize},
};

pub fn process_initialize_transfer_fee(
    ctx: Context<CreateMint>,
    transfer_fee_basis_points: u16,
    maximum_fee: u64,
) -> Result<()> {
    ctx.accounts.allocate(ExtensionType::TransferFeeConfig)?;

    // Initialize the transfer fee extension data
    transfer_fee_initialize(
        CpiContext::new(
            ctx.accounts.token_program.key(),
            TransferFeeInitialize {
                token_program_id: ctx.accounts.token_program.to_account_info(),
                mint: ctx.accounts.mint_account.to_account_info(),
            },
        ),
        Some(&ctx.accounts.payer.key()), // transfer fee config authority (update fee)
        Some(&ctx.accounts.payer.key()), // withdraw authority (withdraw fees)
        transfer_fee_basis_points,       // transfer fee basis points (% fee per transfer)
        maximum_fee,                     // maximum fee (maximum units of token per transfer)
    )?;

    ctx.accounts.initialize_mint()?;

    ctx.accounts.check_transfer_fee_config()?;
    Ok(())
}

// helper to demonstrate how to read mint extension data within a program
impl<'info> CreateMint<'info> {
    pub fn check_transfer_fee_config(&self) -> Result<()> {
        let mint = &self.mint_account.to_account_info();
        let mint_data = mint.data.borrow();
        let mint_with_extension = StateWithExtensions::<MintState>::unpack(&mint_data)?;
        let extension_data = mint_with_extension.get_extension::<TransferFeeConfig>()?;

        assert_eq!(
            extension_data.transfer_fee_config_authority,
            OptionalNonZeroPubkey::try_from(Some(self.payer.key()))?
        );

        assert_eq!(
            extension_data.withdraw_withheld_authority,
            OptionalNonZeroPubkey::try_from(Some(self.payer.key()))?
        );

        msg!("{:?}", extension_data);
        Ok(())
    }
}
