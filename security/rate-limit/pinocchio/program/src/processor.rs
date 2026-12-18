use pinocchio::{error::ProgramError, AccountView, Address, ProgramResult};

use crate::{
    instructions,
    state::{BucketLimit, BUCKET_COUNT},
};

const INITIALIZE: u8 = 0;
const WITHDRAW: u8 = 1;
const SET_LIMITS: u8 = 2;

const LIMITS_DATA_LEN: usize = BUCKET_COUNT * 16;

fn read_u64(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes.try_into().unwrap())
}

fn parse_limits(data: &[u8]) -> Result<[BucketLimit; BUCKET_COUNT], ProgramError> {
    if data.len() != LIMITS_DATA_LEN {
        return Err(ProgramError::InvalidInstructionData);
    }
    Ok([
        BucketLimit { capacity: read_u64(&data[0..8]), window_secs: read_u64(&data[8..16]) },
        BucketLimit { capacity: read_u64(&data[16..24]), window_secs: read_u64(&data[24..32]) },
    ])
}

pub fn process_instruction(
    program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    let (&discriminator, rest) = instruction_data.split_first().ok_or(ProgramError::InvalidInstructionData)?;

    match discriminator {
        INITIALIZE => {
            if rest.len() != 8 + LIMITS_DATA_LEN {
                return Err(ProgramError::InvalidInstructionData);
            }
            let id = read_u64(&rest[0..8]);
            let limits = parse_limits(&rest[8..])?;
            instructions::initialize(program_id, accounts, id, limits)
        }
        WITHDRAW => {
            if rest.len() != 8 {
                return Err(ProgramError::InvalidInstructionData);
            }
            let amount = read_u64(rest);
            instructions::withdraw(program_id, accounts, amount)
        }
        SET_LIMITS => {
            let limits = parse_limits(rest)?;
            instructions::set_limits(program_id, accounts, limits)
        }
        _ => Err(ProgramError::InvalidInstructionData),
    }
}
