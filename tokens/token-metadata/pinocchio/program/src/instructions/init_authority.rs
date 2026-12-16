use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    AccountView, Address, ProgramResult,
};
use pinocchio_system::instructions::CreateAccountAllowPrefund;

use super::{authority_bump, MINT_SEED};

/// Store the canonical bump once so later calls can recreate the signer directly.
pub fn init(program_id: &Address, accounts: &mut [AccountView], bump: u8) -> ProgramResult {
    let [authority, payer, system] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    if !pinocchio_system::check_id(system.address()) {
        return Err(ProgramError::IncorrectProgramId);
    }
    if bump != authority_bump(program_id, payer, authority, MINT_SEED)? {
        return Err(ProgramError::InvalidSeeds);
    }
    let bump_seed = [bump];
    let seeds = [Seed::from(MINT_SEED), Seed::from(payer.address().as_ref()), Seed::from(&bump_seed)];
    CreateAccountAllowPrefund::with_minimum_balance(payer, authority, 1, program_id, None)?
        .invoke_signed(&[Signer::from(&seeds)])?;
    authority.try_borrow_mut()?[0] = bump;
    Ok(())
}
