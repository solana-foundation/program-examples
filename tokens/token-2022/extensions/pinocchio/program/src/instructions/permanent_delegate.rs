use pinocchio::{error::ProgramError, AccountView, ProgramResult};
use pinocchio_token_2022::{
    instructions::permanent_delegate::InitializePermanentDelegate,
    state::{try_calculate_account_len, ExtensionType, Mint},
    ID,
};

use crate::utils::{create_account, initialize_mint};

/// The delegate can transfer or burn tokens from any account for this mint.
pub fn process(accounts: &[AccountView], decimals: u8) -> ProgramResult {
    let [mint, authority, delegate, payer, rent, _system, _token] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let space = try_calculate_account_len::<Mint>(&[ExtensionType::PermanentDelegate])?;
    create_account(payer, mint, space)?;
    InitializePermanentDelegate { mint, delegate: delegate.address(), token_program: &ID }.invoke()?;
    initialize_mint(mint, rent, authority, decimals)
}
