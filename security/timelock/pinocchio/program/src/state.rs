use pinocchio::{error::ProgramError, AccountView, Address};

#[derive(Clone, Copy, Default)]
pub struct Pending {
    pub eta: i64,
    pub amount: u64,
    pub destination: [u8; 32],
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

    pub const LEN: usize = 32 + 8 + 8 + 8 + 8 + 32 + 1;

    pub fn serialize(&self, dst: &mut [u8]) -> Result<(), ProgramError> {
        let dst = dst.get_mut(..Self::LEN).ok_or(ProgramError::AccountDataTooSmall)?;
        let Pending { eta, amount, destination } = self.pending.unwrap_or_default();
        dst[0..32].copy_from_slice(&self.admin);
        dst[32..40].copy_from_slice(&self.id.to_le_bytes());
        dst[40..48].copy_from_slice(&self.delay.to_le_bytes());
        dst[48..56].copy_from_slice(&eta.to_le_bytes());
        dst[56..64].copy_from_slice(&amount.to_le_bytes());
        dst[64..96].copy_from_slice(&destination);
        dst[96] = self.bump;
        Ok(())
    }

    pub fn deserialize(src: &[u8]) -> Result<Self, ProgramError> {
        let src: &[u8; Self::LEN] = src.try_into().map_err(|_| ProgramError::InvalidAccountData)?;
        let eta = i64::from_le_bytes(src[48..56].try_into().unwrap());
        let pending = (eta != 0).then(|| Pending {
            eta,
            amount: u64::from_le_bytes(src[56..64].try_into().unwrap()),
            destination: src[64..96].try_into().unwrap(),
        });
        Ok(Self {
            admin: src[0..32].try_into().unwrap(),
            id: u64::from_le_bytes(src[32..40].try_into().unwrap()),
            delay: i64::from_le_bytes(src[40..48].try_into().unwrap()),
            pending,
            bump: src[96],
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
