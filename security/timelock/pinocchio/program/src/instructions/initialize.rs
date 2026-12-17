use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    AccountView, Address, ProgramResult,
};
use pinocchio_system::instructions::CreateAccountAllowPrefund;

use crate::{error::TimelockError, state::Timelock};

pub fn initialize(program_id: &Address, accounts: &mut [AccountView], id: u64, delay: i64) -> ProgramResult {
    let [admin, timelock_account, _system_program] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    if !admin.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    if !(1..=Timelock::MAX_DELAY).contains(&delay) {
        return Err(TimelockError::InvalidDelay.into());
    }

    let id_bytes = id.to_le_bytes();
    let (expected_address, bump) =
        Address::find_program_address(&[Timelock::SEED_PREFIX, admin.address().as_ref(), &id_bytes], program_id);
    if timelock_account.address() != &expected_address {
        return Err(ProgramError::InvalidSeeds);
    }

    if timelock_account.data_len() != 0 {
        return Err(ProgramError::AccountAlreadyInitialized);
    }

    let bump_bytes = [bump];
    let seeds = [
        Seed::from(Timelock::SEED_PREFIX),
        Seed::from(admin.address().as_ref()),
        Seed::from(&id_bytes),
        Seed::from(&bump_bytes),
    ];
    CreateAccountAllowPrefund::with_minimum_balance(admin, timelock_account, Timelock::LEN as u64, program_id, None)?
        .invoke_signed(&[Signer::from(&seeds)])?;

    let timelock = Timelock { admin: *admin.address().as_array(), id, delay, pending: None, bump };
    timelock.serialize(&mut timelock_account.try_borrow_mut()?)
}
