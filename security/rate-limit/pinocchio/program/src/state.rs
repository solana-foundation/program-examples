use core::mem::{align_of, size_of};

use pinocchio::{account::RefMut, error::ProgramError, AccountView, Address, ProgramResult};

use crate::error::RateLimitError;

#[repr(C)]
pub struct Vault {
    discriminator: u8,
    version: u8,
    admin: [u8; 32],
    capacity: [u8; 8],
    window_secs: [u8; 8],
    tokens: [u8; 8],
    // Refill remainder (capacity * elapsed, below window_secs) so frequent refills do not drop partial tokens.
    carry: [u8; 8],
    last_ts: [u8; 8],
}

const _: () = assert!(align_of::<Vault>() == 1);
const _: () = assert!(size_of::<Vault>() == 74);

impl Vault {
    pub const DISCRIMINATOR: u8 = 1;

    pub const VERSION: u8 = 1;

    pub const SEED_PREFIX: &'static [u8] = b"vault";

    pub const LEN: usize = size_of::<Self>();

    pub fn check_limits(capacity: u64, window_secs: u64) -> ProgramResult {
        if capacity == 0 || window_secs == 0 {
            return Err(RateLimitError::InvalidLimits.into());
        }
        Ok(())
    }

    pub fn initialize(
        account: &mut AccountView,
        admin: [u8; 32],
        capacity: u64,
        window_secs: u64,
        now: i64,
    ) -> ProgramResult {
        let mut data = account.try_borrow_mut()?;
        let capacity_bytes = capacity.to_le_bytes();
        *Self::from_bytes_mut(&mut data)? = Self {
            discriminator: Self::DISCRIMINATOR,
            version: Self::VERSION,
            admin,
            capacity: capacity_bytes,
            window_secs: window_secs.to_le_bytes(),
            tokens: capacity_bytes,
            carry: [0; 8],
            last_ts: now.to_le_bytes(),
        };
        Ok(())
    }

    pub fn load_mut<'a>(program_id: &Address, account: &'a mut AccountView) -> Result<RefMut<'a, Self>, ProgramError> {
        if !account.owned_by(program_id) {
            return Err(ProgramError::InvalidAccountOwner);
        }
        let vault = RefMut::try_map(account.try_borrow_mut()?, Self::from_bytes_mut).map_err(|(_, error)| error)?;
        if vault.discriminator != Self::DISCRIMINATOR || vault.version != Self::VERSION {
            return Err(ProgramError::InvalidAccountData);
        }
        Ok(vault)
    }

    fn from_bytes_mut(bytes: &mut [u8]) -> Result<&mut Self, ProgramError> {
        if bytes.len() != Self::LEN {
            return Err(ProgramError::InvalidAccountData);
        }
        // SAFETY: the length matches and every field is a u8 or a byte array, so any bytes form a valid
        // Vault and its alignment of 1 holds at any address.
        Ok(unsafe { &mut *bytes.as_mut_ptr().cast::<Self>() })
    }

    pub fn admin(&self) -> &[u8; 32] {
        &self.admin
    }

    pub fn capacity(&self) -> u64 {
        u64::from_le_bytes(self.capacity)
    }

    pub fn window_secs(&self) -> u64 {
        u64::from_le_bytes(self.window_secs)
    }

    pub fn tokens(&self) -> u64 {
        u64::from_le_bytes(self.tokens)
    }

    pub fn carry(&self) -> u64 {
        u64::from_le_bytes(self.carry)
    }

    pub fn last_ts(&self) -> i64 {
        i64::from_le_bytes(self.last_ts)
    }

    pub fn refill(&mut self, now: i64) {
        let last_ts = self.last_ts();
        if now <= last_ts {
            return;
        }
        let elapsed = now.abs_diff(last_ts) as u128;
        let capacity = self.capacity() as u128;
        let window = self.window_secs() as u128;
        // Max accrued is (u64::MAX)^2 + (u64::MAX - 1) = 2^128 - 2^64 - 1, which never overflows u128.
        let accrued = capacity * elapsed + self.carry() as u128;
        let tokens = self.tokens() as u128 + accrued / window;

        if tokens >= capacity {
            self.tokens = self.capacity;
            self.carry = [0; 8];
        } else {
            self.tokens = (tokens as u64).to_le_bytes();
            self.carry = ((accrued % window) as u64).to_le_bytes();
        }
        self.last_ts = now.to_le_bytes();
    }

    pub fn consume(&mut self, now: i64, amount: u64) -> ProgramResult {
        self.refill(now);
        let available = self.tokens();
        if amount > available {
            return Err(RateLimitError::RateLimited.into());
        }
        self.tokens = (available - amount).to_le_bytes();
        Ok(())
    }

    pub fn set_limits(&mut self, now: i64, capacity: u64, window_secs: u64) {
        self.refill(now);
        self.capacity = capacity.to_le_bytes();
        self.window_secs = window_secs.to_le_bytes();
        if self.tokens() > capacity {
            self.tokens = capacity.to_le_bytes();
        }
        self.carry = [0; 8];
    }
}
