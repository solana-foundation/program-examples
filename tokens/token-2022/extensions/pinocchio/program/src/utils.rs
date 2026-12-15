use pinocchio::{
    sysvars::{rent::Rent, Sysvar},
    AccountView, ProgramResult,
};
use pinocchio_system::instructions::CreateAccount;
use pinocchio_token_2022::{instructions::InitializeMint, ID};

/// Allocate a fresh mint or token account. The System Program requires both
/// the payer and the new account to sign. Token-2022 owns the resulting data.
pub fn create_account(payer: &AccountView, account: &AccountView, space: usize) -> ProgramResult {
    let lamports = Rent::get()?.try_minimum_balance(space)?;
    CreateAccount { from: payer, to: account, lamports, space: space as u64, owner: &ID }.invoke()
}

/// Run after initializing the mint extensions. The mint authority also controls freezing.
pub fn initialize_mint(mint: &AccountView, rent: &AccountView, authority: &AccountView, decimals: u8) -> ProgramResult {
    InitializeMint::new(mint, rent, decimals, authority.address(), Some(authority.address())).invoke()
}
