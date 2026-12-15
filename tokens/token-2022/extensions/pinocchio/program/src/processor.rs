use pinocchio::{error::ProgramError, AccountView, Address, ProgramResult};

use crate::instructions::*;

/// The first byte selects an example. Only mint instructions take a decimals byte.
pub fn process_instruction(_program_id: &Address, accounts: &mut [AccountView], data: &[u8]) -> ProgramResult {
    match *data {
        [0, decimals] => default_account_state::process(accounts, decimals),
        [1, decimals] => interest_bearing::process(accounts, decimals),
        [2, decimals] => mint_close_authority::process(accounts, decimals),
        [3, decimals] => multiple_extensions::process(accounts, decimals),
        [4, decimals] => non_transferable::process(accounts, decimals),
        [5, decimals] => permanent_delegate::process(accounts, decimals),
        [6, decimals] => transfer_fee::process(accounts, decimals),
        [7] => immutable_owner::process(accounts),
        [8] => memo_transfer::process(accounts),
        _ => Err(ProgramError::InvalidInstructionData),
    }
}
