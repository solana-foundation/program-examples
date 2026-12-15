use anchor_lang::prelude::*;
pub mod instructions;
pub use instructions::*;

declare_id!("2azoL1eEGd2yRM2Dxa6Rmt3JcHn4bDVokeRNFiHEGYEZ");

#[program]
pub mod token_extensions {
    use super::*;

    pub fn initialize_default_account_state(ctx: Context<CreateMint>) -> Result<()> {
        process_initialize_default_account_state(ctx)
    }

    pub fn update_default_state(ctx: Context<UpdateDefaultState>, account_state: AnchorAccountState) -> Result<()> {
        process_update_default_state(ctx, account_state)
    }

    pub fn initialize_group(ctx: Context<InitializeGroup>) -> Result<()> {
        process_initialize_group(ctx)
    }

    pub fn initialize_immutable_owner(ctx: Context<CreateTokenAccount>) -> Result<()> {
        process_initialize_immutable_owner(ctx)
    }

    pub fn initialize_interest_bearing(ctx: Context<CreateMint>, rate: i16) -> Result<()> {
        process_initialize_interest_bearing(ctx, rate)
    }

    pub fn update_rate(ctx: Context<UpdateRate>, rate: i16) -> Result<()> {
        process_update_rate(ctx, rate)
    }

    pub fn initialize_memo_transfer(ctx: Context<CreateTokenAccount>) -> Result<()> {
        process_initialize_memo_transfer(ctx)
    }

    pub fn disable(ctx: Context<Disable>) -> Result<()> {
        process_disable(ctx)
    }

    pub fn initialize_metadata(ctx: Context<InitializeMetadata>, args: TokenMetadataArgs) -> Result<()> {
        process_initialize_metadata(ctx, args)
    }

    pub fn update_field(ctx: Context<UpdateField>, args: UpdateFieldArgs) -> Result<()> {
        process_update_field(ctx, args)
    }

    pub fn remove_key(ctx: Context<RemoveKey>, key: String) -> Result<()> {
        process_remove_key(ctx, key)
    }

    pub fn emit(ctx: Context<Emit>) -> Result<()> {
        process_emit(ctx)
    }

    pub fn update_authority(ctx: Context<UpdateAuthority>) -> Result<()> {
        process_update_authority(ctx)
    }

    pub fn initialize_mint_close_authority(ctx: Context<InitializeMintCloseAuthority>) -> Result<()> {
        process_initialize_mint_close_authority(ctx)
    }

    pub fn close(ctx: Context<Close>) -> Result<()> {
        process_close(ctx)
    }

    pub fn initialize_non_transferable(ctx: Context<CreateMint>) -> Result<()> {
        process_initialize_non_transferable(ctx)
    }

    pub fn initialize_permanent_delegate(ctx: Context<InitializePermanentDelegate>) -> Result<()> {
        process_initialize_permanent_delegate(ctx)
    }

    pub fn initialize_transfer_fee(
        ctx: Context<CreateMint>,
        transfer_fee_basis_points: u16,
        maximum_fee: u64,
    ) -> Result<()> {
        process_initialize_transfer_fee(ctx, transfer_fee_basis_points, maximum_fee)
    }

    pub fn transfer(ctx: Context<Transfer>, amount: u64) -> Result<()> {
        process_transfer(ctx, amount)
    }

    pub fn harvest<'info>(ctx: Context<'info, Harvest<'info>>) -> Result<()> {
        process_harvest(ctx)
    }

    pub fn withdraw(ctx: Context<Withdraw>) -> Result<()> {
        process_withdraw(ctx)
    }

    pub fn update_fee(ctx: Context<UpdateFee>, transfer_fee_basis_points: u16, maximum_fee: u64) -> Result<()> {
        process_update_fee(ctx, transfer_fee_basis_points, maximum_fee)
    }
}
