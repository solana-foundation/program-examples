use pinocchio::{error::ProgramError, AccountView, ProgramResult};
use pinocchio_token_2022::{
    instructions::{InitializeAccount3, InitializeImmutableOwner},
    state::{try_calculate_account_len, Account, ExtensionType},
};

use crate::utils::create_account;

/// Lock the owner before initializing the token account with that owner's key.
pub fn process(accounts: &[AccountView]) -> ProgramResult {
    let [account, mint, owner, payer, _system, _token] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let space = try_calculate_account_len::<Account>(&[ExtensionType::ImmutableOwner])?;
    create_account(payer, account, space)?;
    InitializeImmutableOwner::new(account).invoke()?;
    InitializeAccount3::new(account, mint, owner.address()).invoke()
}
