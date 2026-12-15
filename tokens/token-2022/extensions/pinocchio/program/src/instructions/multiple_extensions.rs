use pinocchio::{error::ProgramError, AccountView, ProgramResult};
use pinocchio_token_2022::{
    instructions::{mint_close_authority::InitializeMintCloseAuthority, InitializeNonTransferableMint},
    state::{try_calculate_account_len, ExtensionType, Mint},
    ID,
};

use crate::utils::{create_account, initialize_mint};

/// Allocate space for both extensions up front and initialize both before the mint.
pub fn process(accounts: &[AccountView], decimals: u8) -> ProgramResult {
    let [mint, authority, close_authority, payer, rent, _system, _token] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let space =
        try_calculate_account_len::<Mint>(&[ExtensionType::MintCloseAuthority, ExtensionType::NonTransferable])?;
    create_account(payer, mint, space)?;
    InitializeMintCloseAuthority { mint, close_authority: Some(close_authority.address()), token_program: &ID }
        .invoke()?;
    InitializeNonTransferableMint { mint, token_program: &ID }.invoke()?;
    initialize_mint(mint, rent, authority, decimals)
}
