use pinocchio::{error::ProgramError, AccountView, ProgramResult};
use pinocchio_token_2022::{
    instructions::InitializeNonTransferableMint,
    state::{try_calculate_account_len, ExtensionType, Mint},
    ID,
};

use crate::utils::{create_account, initialize_mint};

/// Holders can burn these tokens but cannot transfer them to another account.
pub fn process(accounts: &[AccountView], decimals: u8) -> ProgramResult {
    let [mint, authority, payer, rent, _system, _token] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let space = try_calculate_account_len::<Mint>(&[ExtensionType::NonTransferable])?;
    create_account(payer, mint, space)?;
    InitializeNonTransferableMint { mint, token_program: &ID }.invoke()?;
    initialize_mint(mint, rent, authority, decimals)
}
