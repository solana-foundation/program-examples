use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    sysvars::{clock::Clock, Sysvar},
    AccountView, Address, ProgramResult,
};
use pinocchio_system::instructions::CreateAccountAllowPrefund;

use crate::{
    error::TimelockError,
    state::{Action, Proposal, Vault},
};

pub fn propose_withdraw(program_id: &Address, accounts: &mut [AccountView], amount: u64) -> ProgramResult {
    let [admin, vault_account, proposal_account, destination, _system_program] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    if amount == 0 {
        return Err(TimelockError::InvalidAmount.into());
    }
    if destination.address() == vault_account.address() || destination.address() == proposal_account.address() {
        return Err(TimelockError::InvalidDestination.into());
    }

    let action = Action::Withdraw { amount, destination: *destination.address().as_array() };
    propose(program_id, admin, vault_account, proposal_account, action)
}

pub fn propose_set_delay(program_id: &Address, accounts: &mut [AccountView], delay: i64) -> ProgramResult {
    let [admin, vault_account, proposal_account, _system_program] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    Vault::check_delay(delay)?;
    propose(program_id, admin, vault_account, proposal_account, Action::SetDelay { delay })
}

fn propose(
    program_id: &Address,
    admin: &AccountView,
    vault_account: &mut AccountView,
    proposal_account: &mut AccountView,
    action: Action,
) -> ProgramResult {
    if !admin.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    let vault_address = *vault_account.address().as_array();
    let (index, eta) = {
        let mut vault = Vault::load_mut(program_id, vault_account)?;
        if vault.admin() != admin.address().as_array() {
            return Err(ProgramError::IncorrectAuthority);
        }
        let eta = Clock::get()?.unix_timestamp.checked_add(vault.delay()).ok_or(ProgramError::ArithmeticOverflow)?;
        (vault.take_proposal_index()?, eta)
    };

    let index_bytes = index.to_le_bytes();
    let (expected_address, bump) =
        Address::find_program_address(&[Proposal::SEED_PREFIX, &vault_address, &index_bytes], program_id);
    if proposal_account.address() != &expected_address {
        return Err(ProgramError::InvalidSeeds);
    }

    let bump_bytes = [bump];
    let seeds = [
        Seed::from(Proposal::SEED_PREFIX),
        Seed::from(&vault_address),
        Seed::from(&index_bytes),
        Seed::from(&bump_bytes),
    ];
    CreateAccountAllowPrefund::with_minimum_balance(admin, proposal_account, Proposal::LEN as u64, program_id, None)?
        .invoke_signed(&[Signer::from(&seeds)])?;

    Proposal::initialize(proposal_account, vault_address, index, bump, eta, action)
}
