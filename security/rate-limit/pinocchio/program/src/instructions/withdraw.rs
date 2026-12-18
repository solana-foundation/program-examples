use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    sysvars::{clock::Clock, Sysvar},
    AccountView, Address, ProgramResult,
};
use pinocchio_token::instructions::Transfer;

use crate::{error::RateLimitError, state::Vault, util::read_u64};

pub fn withdraw(program_id: &Address, accounts: &mut [AccountView], data: &[u8]) -> ProgramResult {
    let amount = read_u64(data)?;
    let [admin, vault_account, vault_token_account, destination_token_account, token_program] = accounts else {
        return Err(if accounts.len() < 5 {
            ProgramError::NotEnoughAccountKeys
        } else {
            ProgramError::InvalidArgument
        });
    };

    if !admin.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }
    if token_program.address() != &pinocchio_token::ID {
        return Err(ProgramError::IncorrectProgramId);
    }
    if amount == 0 {
        return Err(RateLimitError::InvalidAmount.into());
    }
    if destination_token_account.address() == vault_token_account.address() {
        return Err(RateLimitError::InvalidDestination.into());
    }

    let vault_address = *vault_account.address();
    let (id_bytes, bump_bytes) = {
        let mut vault = Vault::load_mut(program_id, vault_account)?;
        if vault.admin() != admin.address().as_array() {
            return Err(ProgramError::IncorrectAuthority);
        }
        let (expected_ata, _) = Address::find_program_address(
            &[vault_address.as_ref(), pinocchio_token::ID.as_ref(), vault.mint()],
            &pinocchio_associated_token_account::ID,
        );
        if vault_token_account.address() != &expected_ata {
            return Err(ProgramError::InvalidAccountData);
        }

        vault.consume(Clock::get()?.unix_timestamp, amount)?;
        (vault.id_bytes(), [vault.bump()])
    };

    let seeds = [
        Seed::from(Vault::SEED_PREFIX),
        Seed::from(admin.address().as_ref()),
        Seed::from(&id_bytes),
        Seed::from(&bump_bytes),
    ];
    Transfer::new(vault_token_account, destination_token_account, vault_account, amount)
        .invoke_signed(&[Signer::from(&seeds)])
}
