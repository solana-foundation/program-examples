use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    sysvars::{clock::Clock, Sysvar},
    AccountView, Address, ProgramResult,
};
use pinocchio_token::{instructions::Transfer, state::Account as TokenAccount};

use crate::{error::RateLimitError, state::Vault};

pub fn withdraw(program_id: &Address, accounts: &mut [AccountView], data: &[u8]) -> ProgramResult {
    let amount = u64::from_le_bytes(data.try_into().map_err(|_| ProgramError::InvalidInstructionData)?);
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
        {
            let token = TokenAccount::from_account_view(vault_token_account)?;
            if token.mint().as_array() != vault.mint() || token.owner() != &vault_address {
                return Err(ProgramError::InvalidAccountData);
            }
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
