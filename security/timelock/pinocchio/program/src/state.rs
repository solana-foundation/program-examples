use pinocchio::{error::ProgramError, AccountView, Address, ProgramResult};

use crate::error::TimelockError;

#[derive(Clone, Copy)]
pub enum Action {
    Withdraw { amount: u64, destination: [u8; 32] },
    SetDelay { delay: i64 },
}

#[derive(Clone, Copy)]
pub struct Pending {
    pub eta: i64,
    pub action: Action,
}

pub struct Timelock {
    pub admin: [u8; 32],
    pub id: u64,
    pub delay: i64,
    pub pending: Option<Pending>,
    pub bump: u8,
}

impl Timelock {
    pub const SEED_PREFIX: &'static [u8] = b"timelock";

    pub const MAX_DELAY: i64 = 30 * 86_400;

    pub const LEN: usize = 32 + 8 + 8 + 8 + 1 + 40 + 1;

    pub fn check_delay(delay: i64) -> ProgramResult {
        if !(1..=Self::MAX_DELAY).contains(&delay) {
            return Err(TimelockError::InvalidDelay.into());
        }
        Ok(())
    }

    pub fn serialize(&self, dst: &mut [u8]) -> Result<(), ProgramError> {
        let dst = dst.get_mut(..Self::LEN).ok_or(ProgramError::AccountDataTooSmall)?;
        dst[0..32].copy_from_slice(&self.admin);
        dst[32..40].copy_from_slice(&self.id.to_le_bytes());
        dst[40..48].copy_from_slice(&self.delay.to_le_bytes());
        dst[48..97].fill(0);
        if let Some(Pending { eta, action }) = self.pending {
            dst[48..56].copy_from_slice(&eta.to_le_bytes());
            match action {
                Action::Withdraw { amount, destination } => {
                    dst[56] = 0;
                    dst[57..65].copy_from_slice(&amount.to_le_bytes());
                    dst[65..97].copy_from_slice(&destination);
                }
                Action::SetDelay { delay } => {
                    dst[56] = 1;
                    dst[57..65].copy_from_slice(&delay.to_le_bytes());
                }
            }
        }
        dst[97] = self.bump;
        Ok(())
    }

    pub fn deserialize(src: &[u8]) -> Result<Self, ProgramError> {
        let src: &[u8; Self::LEN] = src.try_into().map_err(|_| ProgramError::InvalidAccountData)?;
        let eta = i64::from_le_bytes(src[48..56].try_into().unwrap());
        let pending = match (eta, src[56]) {
            (0, _) => None,
            (_, 0) => Some(Action::Withdraw {
                amount: u64::from_le_bytes(src[57..65].try_into().unwrap()),
                destination: src[65..97].try_into().unwrap(),
            }),
            (_, 1) => Some(Action::SetDelay { delay: i64::from_le_bytes(src[57..65].try_into().unwrap()) }),
            _ => return Err(ProgramError::InvalidAccountData),
        }
        .map(|action| Pending { eta, action });
        Ok(Self {
            admin: src[0..32].try_into().unwrap(),
            id: u64::from_le_bytes(src[32..40].try_into().unwrap()),
            delay: i64::from_le_bytes(src[40..48].try_into().unwrap()),
            pending,
            bump: src[97],
        })
    }

    pub fn load(program_id: &Address, account: &AccountView) -> Result<Self, ProgramError> {
        if !account.owned_by(program_id) {
            return Err(ProgramError::InvalidAccountOwner);
        }
        let timelock = Self::deserialize(&account.try_borrow()?)?;
        let expected_address = Address::create_program_address(
            &[Self::SEED_PREFIX, &timelock.admin, &timelock.id.to_le_bytes(), &[timelock.bump]],
            program_id,
        )
        .map_err(|_| ProgramError::InvalidSeeds)?;
        if account.address() != &expected_address {
            return Err(ProgramError::InvalidSeeds);
        }
        Ok(timelock)
    }
}
