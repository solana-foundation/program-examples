use pinocchio::{error::ProgramError, AccountView, ProgramResult};

use super::{ADDRESS_LEN, EXTENDED_LEN};

pub fn update(profile: &mut AccountView, address: &[u8]) -> ProgramResult {
    if !matches!(profile.data_len(), ADDRESS_LEN | EXTENDED_LEN) {
        return Err(ProgramError::InvalidAccountData);
    }

    // Updating the address leaves any appended state and ZIP code intact.
    profile.try_borrow_mut()?[..ADDRESS_LEN].copy_from_slice(address);
    Ok(())
}
