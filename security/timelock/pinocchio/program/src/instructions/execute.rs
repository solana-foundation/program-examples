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

    let (amount, expected_destination) = {
        let mut timelock = Timelock::load_mut(program_id, timelock_account)?;
        let pending = timelock.pending()?.ok_or(TimelockError::NoPending)?;
        if Clock::get()?.unix_timestamp < pending.eta {
            return Err(TimelockError::NotReady.into());
        }
        timelock.set_pending(None);
        match pending.action {
            Action::SetDelay { delay } => {
                timelock.set_delay(delay);
                return Ok(());
            }
            Action::Withdraw { amount, destination } => (amount, destination),
        }
    };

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

    timelock_account.set_lamports(timelock_lamports_after);
    let destination_lamports_after =
        destination.lamports().checked_add(amount).ok_or(ProgramError::ArithmeticOverflow)?;
    destination.set_lamports(destination_lamports_after);
    Ok(())
}
