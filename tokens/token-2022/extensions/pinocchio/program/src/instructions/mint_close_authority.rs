use pinocchio::{error::ProgramError, AccountView, ProgramResult};
use pinocchio_token_2022::{
    instructions::mint_close_authority::InitializeMintCloseAuthority,
    state::{try_calculate_account_len, ExtensionType, Mint},
    ID,
};

use crate::utils::{create_account, initialize_mint};

/// The close authority can reclaim the mint's rent once its supply reaches zero.
pub fn process(accounts: &[AccountView], decimals: u8) -> ProgramResult {
    let [mint, authority, close_authority, payer, rent, _system, _token] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let space = try_calculate_account_len::<Mint>(&[ExtensionType::MintCloseAuthority])?;
    create_account(payer, mint, space)?;
    InitializeMintCloseAuthority { mint, close_authority: Some(close_authority.address()), token_program: &ID }
        .invoke()?;
    initialize_mint(mint, rent, authority, decimals)
}
