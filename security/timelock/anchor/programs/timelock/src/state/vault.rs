use anchor_lang::prelude::*;

#[account]
#[derive(InitSpace)]
pub struct Vault {
    pub admin: Pubkey,
    pub delay: i64,
    pub next_proposal: u64,
}

impl Vault {
    pub const SEED_PREFIX: &'static [u8] = b"vault";

    pub const MIN_DELAY: i64 = 1;

    pub const MAX_DELAY: i64 = 30 * 24 * 60 * 60;

    pub fn is_valid_delay(delay: i64) -> bool {
        (Self::MIN_DELAY..=Self::MAX_DELAY).contains(&delay)
    }
}
