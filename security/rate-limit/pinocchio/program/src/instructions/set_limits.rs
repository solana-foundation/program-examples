use pinocchio::{
    error::ProgramError,
    sysvars::{clock::Clock, Sysvar},
    AccountView, Address, ProgramResult,
};

use crate::state::Vault;

pub fn set_limits(
    program_id: &Address,
    accounts: &mut [AccountView],
    capacity: u64,
    window_secs: u64,
) -> ProgramResult {
    let [admin, vault_account] = accounts else {
        return Err(if accounts.len() < 2 {
            ProgramError::NotEnoughAccountKeys
        } else {
            ProgramError::InvalidArgument
        });
    };

    if !admin.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    Vault::check_limits(capacity, window_secs)?;

    let mut vault = Vault::load_mut(program_id, vault_account)?;
    if vault.admin() != admin.address().as_array() {
        return Err(ProgramError::IncorrectAuthority);
    }

    vault.set_limits(Clock::get()?.unix_timestamp, capacity, window_secs);
    Ok(())
}
