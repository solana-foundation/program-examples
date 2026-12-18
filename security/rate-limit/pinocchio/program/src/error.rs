use pinocchio::error::ProgramError;

#[repr(u32)]
pub enum RateLimitError {
    RateLimited = 0,
    InvalidLimits = 1,
    InvalidAmount = 2,
    InvalidDestination = 3,
}

impl From<RateLimitError> for ProgramError {
    fn from(e: RateLimitError) -> Self {
        ProgramError::Custom(e as u32)
    }
}
