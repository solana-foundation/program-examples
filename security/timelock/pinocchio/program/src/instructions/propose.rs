use pinocchio::{
    error::ProgramError,
    sysvars::{clock::Clock, Sysvar},
    AccountView, Address, ProgramResult,
};

use crate::{
    error::TimelockError,
    state::{Action, Pending, Timelock},
};

pub fn propose_withdraw(program_id: &Address, accounts: &mut [AccountView], amount: u64) -> ProgramResult {
    let [admin, timelock_account, destination] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    if amount == 0 {
        return Err(TimelockError::InvalidAmount.into());
    }
    if destination.address() == timelock_account.address() {
        return Err(TimelockError::InvalidDestination.into());
    }

    let action = Action::Withdraw { amount, destination: *destination.address().as_array() };
    propose(program_id, admin, timelock_account, action)
}

pub fn propose_set_delay(program_id: &Address, accounts: &mut [AccountView], delay: i64) -> ProgramResult {
    let [admin, timelock_account] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    Timelock::check_delay(delay)?;
    propose(program_id, admin, timelock_account, Action::SetDelay { delay })
}

fn propose(
    program_id: &Address,
    admin: &AccountView,
    timelock_account: &mut AccountView,
    action: Action,
) -> ProgramResult {
    if !admin.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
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
    timelock.pending = Some(Pending { eta, action });
    timelock.serialize(&mut timelock_account.try_borrow_mut()?)
}
