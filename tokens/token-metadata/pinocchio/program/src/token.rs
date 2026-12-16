use pinocchio::{cpi::Signer, error::ProgramError, AccountView, ProgramResult};
use pinocchio_associated_token_account::instructions::CreateIdempotent;
use pinocchio_system::instructions::CreateAccountAllowPrefund;
use pinocchio_token::{
    instructions::{InitializeMint2, MintTo},
    state::Mint,
};

pub fn create_mint(
    mint: &mut AccountView,
    payer: &AccountView,
    authority: &AccountView,
    decimals: u8,
) -> ProgramResult {
    CreateAccountAllowPrefund::with_minimum_balance(payer, mint, Mint::LEN as u64, &pinocchio_token::ID, None)?
        .invoke()?;
    InitializeMint2::new(mint, decimals, authority.address(), Some(authority.address())).invoke()
}

/// Create the payer's associated token account and mint one indivisible token.
pub fn mint_one(
    mint: &AccountView,
    payer: &AccountView,
    authority: &AccountView,
    destination: &AccountView,
    system_program: &AccountView,
    token_program: &AccountView,
    signers: &[Signer],
) -> ProgramResult {
    if !pinocchio_system::check_id(system_program.address()) || !pinocchio_token::check_id(token_program.address()) {
        return Err(ProgramError::IncorrectProgramId);
    }
    CreateIdempotent {
        funding_account: payer,
        account: destination,
        wallet: payer,
        mint,
        system_program,
        token_program,
    }
    .invoke()?;
    MintTo::new(mint, destination, authority, 1).invoke_signed(signers)
}
