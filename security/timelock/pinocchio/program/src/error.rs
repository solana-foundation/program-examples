use pinocchio::error::ProgramError;

pub enum TimelockError {
    InvalidDelay,
    NotReady,
    WrongDestination,
    BelowRentExemption,
    InvalidAmount,
    InvalidDestination,
    WrongVault,
}

impl From<TimelockError> for ProgramError {
    fn from(error: TimelockError) -> Self {
        ProgramError::Custom(error as u32)
    }
}
