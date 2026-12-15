use pinocchio::error::ProgramError;

pub enum RateLimitError {
    RateLimited,
    InvalidLimits,
    BelowRentExemption,
    InvalidAmount,
    InvalidDestination,
}

impl From<RateLimitError> for ProgramError {
    fn from(error: RateLimitError) -> Self {
        ProgramError::Custom(error as u32)
    }
}
