use pinocchio::{
    error::ProgramError,
    sysvars::{clock::Clock, rent::Rent, Sysvar},
    AccountView, Address, ProgramResult,
};

use crate::{
    error::TimelockError,
    state::{Action, Timelock},
};

pub fn execute(program_id: &Address, accounts: &mut [AccountView]) -> ProgramResult {
    let [timelock_account, rest @ ..] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let mut timelock = Timelock::load(program_id, timelock_account)?;
    let pending = timelock.pending.take().ok_or(TimelockError::NoPending)?;
    if Clock::get()?.unix_timestamp < pending.eta {
        return Err(TimelockError::NotReady.into());
    }

    match pending.action {
        Action::SetDelay { delay } => {
            timelock.delay = delay;
            timelock.serialize(&mut timelock_account.try_borrow_mut()?)
        }
        Action::Withdraw { amount, destination: expected_destination } => {
            let [destination, ..] = rest else {
                return Err(ProgramError::NotEnoughAccountKeys);
            };
            if destination.address().as_array() != &expected_destination {
                return Err(TimelockError::WrongDestination.into());
            }

            let rent_exempt_minimum = Rent::get()?.try_minimum_balance(Timelock::LEN)?;
            let timelock_lamports_after = timelock_account
                .lamports()
                .checked_sub(amount)
                .filter(|remaining| *remaining >= rent_exempt_minimum)
                .ok_or(TimelockError::BelowRentExemption)?;

            timelock.serialize(&mut timelock_account.try_borrow_mut()?)?;

            timelock_account.set_lamports(timelock_lamports_after);
            let destination_lamports_after =
                destination.lamports().checked_add(amount).ok_or(ProgramError::ArithmeticOverflow)?;
            destination.set_lamports(destination_lamports_after);
            Ok(())
        }
    }
}
