use core::mem::{align_of, size_of};

use pinocchio::{
    account::{Ref, RefMut},
    error::ProgramError,
    AccountView, Address, ProgramResult,
};

use crate::error::TimelockError;

#[repr(C)]
pub struct Vault {
    discriminator: u8,
    version: u8,
    admin: [u8; 32],
    delay: [u8; 8],
    next_proposal: [u8; 8],
}

const _: () = assert!(align_of::<Vault>() == 1);
const _: () = assert!(size_of::<Vault>() == 50);

impl Vault {
    pub const DISCRIMINATOR: u8 = 1;

    pub const VERSION: u8 = 1;

    pub const SEED_PREFIX: &'static [u8] = b"vault";

    pub const MAX_DELAY: i64 = 30 * 86_400;

    pub const LEN: usize = size_of::<Self>();

    pub fn check_delay(delay: i64) -> ProgramResult {
        if !(1..=Self::MAX_DELAY).contains(&delay) {
            return Err(TimelockError::InvalidDelay.into());
        }
        Ok(())
    }

    pub fn initialize(account: &mut AccountView, admin: [u8; 32], delay: i64) -> ProgramResult {
        let mut data = account.try_borrow_mut()?;
        *Self::from_bytes_mut(&mut data)? = Self {
            discriminator: Self::DISCRIMINATOR,
            version: Self::VERSION,
            admin,
            delay: delay.to_le_bytes(),
            next_proposal: [0; 8],
        };
        Ok(())
    }

    pub fn load<'a>(program_id: &Address, account: &'a AccountView) -> Result<Ref<'a, Self>, ProgramError> {
        if !account.owned_by(program_id) {
            return Err(ProgramError::InvalidAccountOwner);
        }
        let vault = Ref::try_map(account.try_borrow()?, Self::from_bytes).map_err(|(_, error)| error)?;
        vault.validate()?;
        Ok(vault)
    }

    pub fn load_mut<'a>(program_id: &Address, account: &'a mut AccountView) -> Result<RefMut<'a, Self>, ProgramError> {
        if !account.owned_by(program_id) {
            return Err(ProgramError::InvalidAccountOwner);
        }
        let vault = RefMut::try_map(account.try_borrow_mut()?, Self::from_bytes_mut).map_err(|(_, error)| error)?;
        vault.validate()?;
        Ok(vault)
    }

    fn validate(&self) -> ProgramResult {
        if self.discriminator != Self::DISCRIMINATOR || self.version != Self::VERSION {
            return Err(ProgramError::InvalidAccountData);
        }
        Ok(())
    }

    fn from_bytes(bytes: &[u8]) -> Result<&Self, ProgramError> {
        if bytes.len() != Self::LEN {
            return Err(ProgramError::InvalidAccountData);
        }
        // SAFETY: the length matches and every field is a u8 or a byte array, so any bytes form a valid
        // Vault and its alignment of 1 holds at any address.
        Ok(unsafe { &*bytes.as_ptr().cast::<Self>() })
    }

    fn from_bytes_mut(bytes: &mut [u8]) -> Result<&mut Self, ProgramError> {
        if bytes.len() != Self::LEN {
            return Err(ProgramError::InvalidAccountData);
        }
        // SAFETY: as in `from_bytes`.
        Ok(unsafe { &mut *bytes.as_mut_ptr().cast::<Self>() })
    }

    pub fn admin(&self) -> &[u8; 32] {
        &self.admin
    }

    pub fn delay(&self) -> i64 {
        i64::from_le_bytes(self.delay)
    }

    pub fn set_delay(&mut self, delay: i64) {
        self.delay = delay.to_le_bytes();
    }

    pub fn take_proposal_index(&mut self) -> Result<u64, ProgramError> {
        let index = u64::from_le_bytes(self.next_proposal);
        self.next_proposal = index.checked_add(1).ok_or(ProgramError::ArithmeticOverflow)?.to_le_bytes();
        Ok(index)
    }
}
