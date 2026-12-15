use pinocchio::{
    error::ProgramError,
    sysvars::{clock::Clock, rent::Rent, Sysvar},
    AccountView, Address, ProgramResult,
};

use crate::{error::RateLimitError, state::Vault};

pub fn withdraw(program_id: &Address, accounts: &mut [AccountView], amount: u64) -> ProgramResult {
    let [admin, vault_account, destination] = accounts else {
        return Err(if accounts.len() < 3 {
            ProgramError::NotEnoughAccountKeys
        } else {
            ProgramError::InvalidArgument
        });
    };

    if !admin.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }
    if amount == 0 {
        return Err(RateLimitError::InvalidAmount.into());
    }
    if destination.address() == vault_account.address() {
        return Err(RateLimitError::InvalidDestination.into());
    }

    {
        let mut vault = Vault::load_mut(program_id, vault_account)?;
        if vault.admin() != admin.address().as_array() {
            return Err(ProgramError::IncorrectAuthority);
        }
        vault.consume(Clock::get()?.unix_timestamp, amount)?;
    }

    let rent_exempt_minimum = Rent::get()?.try_minimum_balance(Vault::LEN)?;
    let vault_lamports_after = vault_account
        .lamports()
        .checked_sub(amount)
        .filter(|remaining| *remaining >= rent_exempt_minimum)
        .ok_or(RateLimitError::BelowRentExemption)?;
    let destination_lamports_after =
        destination.lamports().checked_add(amount).ok_or(ProgramError::ArithmeticOverflow)?;
    vault_account.set_lamports(vault_lamports_after);
    destination.set_lamports(destination_lamports_after);
    Ok(())
}
