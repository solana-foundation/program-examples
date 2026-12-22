use anchor_lang::prelude::*;

#[error_code]
pub enum RateLimitError {
    #[msg("Withdrawal exceeds at least one bucket's available allowance")]
    RateLimited,
    #[msg("Bucket capacity and window_secs must both be greater than zero")]
    InvalidLimits,
    #[msg("Withdrawal amount must be greater than zero")]
    InvalidAmount,
    #[msg("Signer is not the vault admin")]
    Unauthorized,
    #[msg("Arithmetic overflow")]
    ArithmeticOverflow,
}
