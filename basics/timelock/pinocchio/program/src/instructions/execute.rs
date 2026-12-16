use pinocchio::{
    error::ProgramError,
    sysvars::{clock::Clock, rent::Rent, Sysvar},
    AccountView, Address, ProgramResult,
};

use crate::{error::TimelockError, state::Timelock};

pub fn execute(program_id: &Address, accounts: &mut [AccountView]) -> ProgramResult {
    let [timelock_account, destination] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let mut timelock = Timelock::load(program_id, timelock_account)?;
    let pending = timelock.pending.ok_or(TimelockError::NoPending)?;
    if Clock::get()?.unix_timestamp < pending.eta {
        return Err(TimelockError::NotReady.into());
    }
    if destination.address().as_array() != &pending.destination {
        return Err(TimelockError::WrongDestination.into());
    }

    let rent_exempt_minimum = Rent::get()?.try_minimum_balance(Timelock::LEN)?;
    let timelock_lamports_after = timelock_account
        .lamports()
        .checked_sub(pending.amount)
        .filter(|remaining| *remaining >= rent_exempt_minimum)
        .ok_or(TimelockError::BelowRentExemption)?;

    timelock.pending = None;
    timelock.serialize(&mut timelock_account.try_borrow_mut()?)?;

    timelock_account.set_lamports(timelock_lamports_after);
    let destination_lamports_after =
        destination.lamports().checked_add(pending.amount).ok_or(ProgramError::ArithmeticOverflow)?;
    destination.set_lamports(destination_lamports_after);
    Ok(())
}
