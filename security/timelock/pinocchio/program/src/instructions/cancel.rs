use pinocchio::{error::ProgramError, AccountView, Address, ProgramResult};

use crate::{error::TimelockError, state::Timelock};

pub fn cancel(program_id: &Address, accounts: &mut [AccountView]) -> ProgramResult {
    let [admin, timelock_account] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    if !admin.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    let mut timelock = Timelock::load(program_id, timelock_account)?;
    if &timelock.admin != admin.address().as_array() {
        return Err(ProgramError::IncorrectAuthority);
    }
    timelock.pending.take().ok_or(TimelockError::NoPending)?;
    timelock.serialize(&mut timelock_account.try_borrow_mut()?)
}
