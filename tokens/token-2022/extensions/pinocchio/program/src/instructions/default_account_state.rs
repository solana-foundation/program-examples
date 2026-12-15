use pinocchio::{error::ProgramError, AccountView, ProgramResult};
use pinocchio_token_2022::{
    instructions::default_account_state::{Initialize, Update},
    state::{try_calculate_account_len, AccountState, ExtensionType, Mint},
    ID,
};

use crate::utils::{create_account, initialize_mint};

/// Start with new accounts frozen, then change the default for future accounts.
pub fn process(accounts: &[AccountView], decimals: u8) -> ProgramResult {
    let [mint, authority, payer, rent, _system, _token] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let space = try_calculate_account_len::<Mint>(&[ExtensionType::DefaultAccountState])?;
    create_account(payer, mint, space)?;
    Initialize { mint, state: AccountState::Frozen, token_program: &ID }.invoke()?;
    initialize_mint(mint, rent, authority, decimals)?;

    // The payer also signs as the mint's freeze authority in this example.
    Update::<AccountView>::new(&ID, mint, payer, AccountState::Initialized).invoke()
}
