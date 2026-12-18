use pinocchio::{error::ProgramError, AccountView, Address, ProgramResult};

use crate::instructions;

const INITIALIZE: u8 = 0;
const WITHDRAW: u8 = 1;

pub fn process_instruction(
    program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    match instruction_data.split_first() {
        Some((&INITIALIZE, data)) => instructions::initialize(program_id, accounts, data),
        Some((&WITHDRAW, data)) => instructions::withdraw(program_id, accounts, data),
        _ => Err(ProgramError::InvalidInstructionData),
    }
}
