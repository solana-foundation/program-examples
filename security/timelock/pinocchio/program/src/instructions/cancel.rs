use pinocchio::{error::ProgramError, AccountView, Address, ProgramResult};

use crate::{error::TimelockError, state::Timelock};

pub fn cancel(program_id: &Address, accounts: &mut [AccountView]) -> ProgramResult {
    let [admin, timelock_account] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    if !admin.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    let mut timelock = Timelock::load_mut(program_id, timelock_account)?;
    if timelock.admin() != admin.address().as_array() {
        return Err(ProgramError::IncorrectAuthority);
    }
    timelock.pending()?.ok_or(TimelockError::NoPending)?;
    timelock.set_pending(None);
    Ok(())
}
