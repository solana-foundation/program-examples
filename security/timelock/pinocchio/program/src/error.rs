use pinocchio::error::ProgramError;

pub enum TimelockError {
    InvalidDelay,
    AlreadyPending,
    NoPending,
    NotReady,
    WrongDestination,
    BelowRentExemption,
    InvalidAmount,
    InvalidDestination,
}

impl From<TimelockError> for ProgramError {
    fn from(error: TimelockError) -> Self {
        ProgramError::Custom(error as u32)
    }
}
