use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    AccountView, Address, ProgramResult,
};
use pinocchio_system::instructions::CreateAccountAllowPrefund;

use crate::state::Vault;

pub fn initialize(program_id: &Address, accounts: &mut [AccountView], id: u64, delay: i64) -> ProgramResult {
    let [admin, vault_account, _system_program] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    if !admin.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    Vault::check_delay(delay)?;

    let id_bytes = id.to_le_bytes();
    let (expected_address, bump) =
        Address::find_program_address(&[Vault::SEED_PREFIX, admin.address().as_ref(), &id_bytes], program_id);
    if vault_account.address() != &expected_address {
        return Err(ProgramError::InvalidSeeds);
    }

    if vault_account.data_len() != 0 {
        return Err(ProgramError::AccountAlreadyInitialized);
    }

    let bump_bytes = [bump];
    let seeds = [
        Seed::from(Vault::SEED_PREFIX),
        Seed::from(admin.address().as_ref()),
        Seed::from(&id_bytes),
        Seed::from(&bump_bytes),
    ];
    CreateAccountAllowPrefund::with_minimum_balance(admin, vault_account, Vault::LEN as u64, program_id, None)?
        .invoke_signed(&[Signer::from(&seeds)])?;

    Vault::initialize(vault_account, *admin.address().as_array(), id, delay, bump)
}
