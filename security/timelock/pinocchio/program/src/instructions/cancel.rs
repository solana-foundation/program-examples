use pinocchio::{error::ProgramError, AccountView, Address, ProgramResult};

use crate::{
    error::TimelockError,
    state::{Proposal, Vault},
};

pub fn cancel(program_id: &Address, accounts: &mut [AccountView]) -> ProgramResult {
    let [admin, vault_account, proposal_account] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    if !admin.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    if Vault::load_mut(program_id, vault_account)?.admin() != admin.address().as_array() {
        return Err(ProgramError::IncorrectAuthority);
    }
    if Proposal::load_mut(program_id, proposal_account)?.vault() != vault_account.address().as_array() {
        return Err(TimelockError::WrongVault.into());
    }

    Proposal::close(proposal_account, admin)
}
