use pinocchio::{
    error::ProgramError,
    sysvars::{clock::Clock, rent::Rent, Sysvar},
    AccountView, Address, ProgramResult,
};

use crate::{
    error::TimelockError,
    state::{Action, Proposal, Vault},
};

pub fn execute(program_id: &Address, accounts: &mut [AccountView]) -> ProgramResult {
    let [vault_account, proposal_account, admin, rest @ ..] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let (eta, action) = {
        let proposal = Proposal::load_mut(program_id, proposal_account)?;
        if proposal.vault() != vault_account.address().as_array() {
            return Err(TimelockError::WrongVault.into());
        }
        (proposal.eta(), proposal.action()?)
    };
    if Clock::get()?.unix_timestamp < eta {
        return Err(TimelockError::NotReady.into());
    }

    {
        let mut vault = Vault::load_mut(program_id, vault_account)?;
        if vault.admin() != admin.address().as_array() {
            return Err(ProgramError::IncorrectAuthority);
        }
        if let Action::SetDelay { delay } = action {
            vault.set_delay(delay);
        }
    }

    if let Action::Withdraw { amount, destination: expected_destination } = action {
        let [destination, ..] = rest else {
            return Err(ProgramError::NotEnoughAccountKeys);
        };
        if destination.address().as_array() != &expected_destination {
            return Err(TimelockError::WrongDestination.into());
        }

        let rent_exempt_minimum = Rent::get()?.try_minimum_balance(Vault::LEN)?;
        let vault_lamports_after = vault_account
            .lamports()
            .checked_sub(amount)
            .filter(|remaining| *remaining >= rent_exempt_minimum)
            .ok_or(TimelockError::BelowRentExemption)?;
        vault_account.set_lamports(vault_lamports_after);
        let destination_lamports_after =
            destination.lamports().checked_add(amount).ok_or(ProgramError::ArithmeticOverflow)?;
        destination.set_lamports(destination_lamports_after);
    }

    Proposal::close(proposal_account, admin)
}
