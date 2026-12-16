use pinocchio::{
    cpi::{Seed, Signer},
    AccountView, Address, ProgramResult,
};
use pinocchio_system::instructions::CreateAccountAllowPrefund;

use super::{ADDRESS_LEN, PROFILE_SEED};

pub fn create(
    program_id: &Address,
    profile: &mut AccountView,
    user: &AccountView,
    bump: u8,
    address: &[u8],
) -> ProgramResult {
    let bump_seed = [bump];
    let seeds = [Seed::from(PROFILE_SEED), Seed::from(user.address().as_ref()), Seed::from(&bump_seed)];

    // The program signs for the PDA. The user funds any rent still needed.
    CreateAccountAllowPrefund::with_minimum_balance(user, profile, ADDRESS_LEN as u64, program_id, None)?
        .invoke_signed(&[Signer::from(&seeds)])?;
    profile.try_borrow_mut()?.copy_from_slice(address);
    Ok(())
}
