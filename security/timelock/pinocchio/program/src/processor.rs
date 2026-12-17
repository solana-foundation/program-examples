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
            let (id, delay) = args.split_first_chunk::<8>().ok_or(ProgramError::InvalidInstructionData)?;
            initialize(program_id, accounts, u64::from_le_bytes(*id), i64::from_le_bytes(eight_bytes(delay)?))
        }
        1 => propose_withdraw(program_id, accounts, u64::from_le_bytes(eight_bytes(args)?)),
        2 if args.is_empty() => execute(program_id, accounts),
        3 if args.is_empty() => cancel(program_id, accounts),
        4 => propose_set_delay(program_id, accounts, i64::from_le_bytes(eight_bytes(args)?)),
        _ => Err(ProgramError::InvalidInstructionData),
    }
}

fn eight_bytes(args: &[u8]) -> Result<[u8; 8], ProgramError> {
    args.try_into().map_err(|_| ProgramError::InvalidInstructionData)
}
