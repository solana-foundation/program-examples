use anchor_lang::prelude::*;

#[error_code]
pub enum TimelockError {
    #[msg("Delay must be between 1 second and 30 days")]
    InvalidDelay,
    #[msg("Proposal has not reached its ETA yet")]
    NotReady,
    #[msg("Destination does not match the proposed destination")]
    WrongDestination,
    #[msg("Withdrawal would leave the vault below rent exemption")]
    BelowRentExemption,
    #[msg("Withdrawal amount must be greater than zero")]
    InvalidAmount,
    #[msg("Destination cannot be the vault or the proposal")]
    InvalidDestination,
    #[msg("Proposal does not belong to this vault")]
    WrongVault,
    #[msg("Signer or rent recipient is not the vault admin")]
    Unauthorized,
    #[msg("Unexpected account passed to execute")]
    UnexpectedAccount,
    #[msg("Arithmetic overflow")]
    ArithmeticOverflow,
}
