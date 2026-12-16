use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    AccountView, Address, ProgramResult,
};
use pinocchio_system::create_program_account_with_minimum_balance_signed;

use crate::{error::TimelockError, state::Timelock};

pub fn initialize(program_id: &Address, accounts: &mut [AccountView], delay: i64) -> ProgramResult {
    let [admin, timelock_account, _system_program] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    if !admin.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    if !(1..=Timelock::MAX_DELAY).contains(&delay) {
        return Err(TimelockError::InvalidDelay.into());
    }

    let (expected_address, bump) =
        Address::find_program_address(&[Timelock::SEED_PREFIX, admin.address().as_ref()], program_id);
    if timelock_account.address() != &expected_address {
        return Err(ProgramError::InvalidSeeds);
    }

    let bump_bytes = [bump];
    let seeds = [Seed::from(Timelock::SEED_PREFIX), Seed::from(admin.address().as_ref()), Seed::from(&bump_bytes)];
    create_program_account_with_minimum_balance_signed(
        timelock_account,
        Timelock::LEN,
        program_id,
        admin,
        None,
        &[Signer::from(&seeds)],
    )?;

    let timelock = Timelock { admin: *admin.address().as_array(), delay, pending: None, bump };
    timelock.serialize(&mut timelock_account.try_borrow_mut()?)
}
