use anchor_lang::prelude::*;

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug, PartialEq, Eq, InitSpace)]
pub enum Action {
    Withdraw { amount: u64, destination: Pubkey },
    SetDelay { delay: i64 },
}

#[account]
#[derive(InitSpace)]
pub struct Proposal {
    pub vault: Pubkey,
    pub eta: i64,
    pub action: Action,
}

impl Proposal {
    pub const SEED_PREFIX: &'static [u8] = b"proposal";
}
