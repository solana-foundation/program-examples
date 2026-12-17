use pinocchio::{error::ProgramError, AccountView, Address, ProgramResult};

use crate::instructions::{cancel, execute, initialize, propose_set_delay, propose_withdraw};

pub fn process_instruction(
    program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    let (discriminator, args) = instruction_data.split_first().ok_or(ProgramError::InvalidInstructionData)?;

    match *discriminator {
        0 => {
            let (id, rest) = args.split_first_chunk::<8>().ok_or(ProgramError::InvalidInstructionData)?;
            let delay: [u8; 8] = rest.try_into().map_err(|_| ProgramError::InvalidInstructionData)?;
            initialize(program_id, accounts, u64::from_le_bytes(*id), i64::from_le_bytes(delay))
        }
        1 => {
            let amount: [u8; 8] = args.try_into().map_err(|_| ProgramError::InvalidInstructionData)?;
            propose_withdraw(program_id, accounts, u64::from_le_bytes(amount))
        }
        2 if args.is_empty() => execute(program_id, accounts),
        3 if args.is_empty() => cancel(program_id, accounts),
        4 => {
            let delay: [u8; 8] = args.try_into().map_err(|_| ProgramError::InvalidInstructionData)?;
            propose_set_delay(program_id, accounts, i64::from_le_bytes(delay))
        }
        _ => Err(ProgramError::InvalidInstructionData),
    }
}
