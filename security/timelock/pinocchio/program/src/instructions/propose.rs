use pinocchio::{
    error::ProgramError,
    sysvars::{clock::Clock, Sysvar},
    AccountView, Address, ProgramResult,
};

use crate::{
    error::TimelockError,
    state::{Pending, Timelock},
};

pub fn propose(program_id: &Address, accounts: &mut [AccountView], amount: u64) -> ProgramResult {
    let [admin, timelock_account, destination] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    if !admin.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    if amount == 0 {
        return Err(TimelockError::InvalidAmount.into());
    }
    if destination.address() == timelock_account.address() {
        return Err(TimelockError::InvalidDestination.into());
    }

    let mut timelock = Timelock::load(program_id, timelock_account)?;
    if &timelock.admin != admin.address().as_array() {
        return Err(ProgramError::IncorrectAuthority);
    }
    if timelock.pending.is_some() {
        return Err(TimelockError::AlreadyPending.into());
    }

    let eta = Clock::get()?
        .unix_timestamp
        .checked_add(timelock.delay)
        .filter(|eta| *eta > 0)
        .ok_or(ProgramError::ArithmeticOverflow)?;
    timelock.pending = Some(Pending { eta, amount, destination: *destination.address().as_array() });
    timelock.serialize(&mut timelock_account.try_borrow_mut()?)
}
