use pinocchio::{error::ProgramError, AccountView, Address, ProgramResult};

use crate::instructions::{initialize, set_limits, withdraw};

pub fn process_instruction(
    program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    let (discriminator, args) = instruction_data.split_first().ok_or(ProgramError::InvalidInstructionData)?;

    match *discriminator {
        0 => {
            let (id, rest) = args.split_first_chunk::<8>().ok_or(ProgramError::InvalidInstructionData)?;
            let (capacity, rest) = rest.split_first_chunk::<8>().ok_or(ProgramError::InvalidInstructionData)?;
            let window_secs: [u8; 8] = rest.try_into().map_err(|_| ProgramError::InvalidInstructionData)?;
            initialize(
                program_id,
                accounts,
                u64::from_le_bytes(*id),
                u64::from_le_bytes(*capacity),
                u64::from_le_bytes(window_secs),
            )
        }
        1 => {
            let amount: [u8; 8] = args.try_into().map_err(|_| ProgramError::InvalidInstructionData)?;
            withdraw(program_id, accounts, u64::from_le_bytes(amount))
        }
        2 => {
            let (capacity, rest) = args.split_first_chunk::<8>().ok_or(ProgramError::InvalidInstructionData)?;
            let window_secs: [u8; 8] = rest.try_into().map_err(|_| ProgramError::InvalidInstructionData)?;
            set_limits(program_id, accounts, u64::from_le_bytes(*capacity), u64::from_le_bytes(window_secs))
        }
        _ => Err(ProgramError::InvalidInstructionData),
    }
}
