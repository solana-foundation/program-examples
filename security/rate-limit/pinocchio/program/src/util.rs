use pinocchio::error::ProgramError;

pub fn read_u64(bytes: &[u8]) -> Result<u64, ProgramError> {
    bytes.try_into().map(u64::from_le_bytes).map_err(|_| ProgramError::InvalidInstructionData)
}
