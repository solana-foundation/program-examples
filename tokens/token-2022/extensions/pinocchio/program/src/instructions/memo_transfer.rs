use pinocchio::{error::ProgramError, AccountView, ProgramResult};
use pinocchio_token_2022::{
    instructions::{memo_transfer::Enable, InitializeAccount3},
    state::{try_calculate_account_len, Account, ExtensionType},
    ID,
};

use crate::utils::create_account;

/// The owner enables required incoming memos after the account is initialized.
pub fn process(accounts: &[AccountView]) -> ProgramResult {
    let [account, mint, payer, _system, _token] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let space = try_calculate_account_len::<Account>(&[ExtensionType::MemoTransfer])?;
    create_account(payer, account, space)?;
    InitializeAccount3::new(account, mint, payer.address()).invoke()?;
    Enable::<AccountView>::new(&ID, account, payer).invoke()
}
