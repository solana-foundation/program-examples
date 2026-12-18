use core::mem::{align_of, size_of};

use pinocchio::{account::RefMut, error::ProgramError, AccountView, Address, ProgramResult};

use crate::error::RateLimitError;

pub const BUCKET_COUNT: usize = 2;

#[derive(Clone, Copy)]
pub struct BucketLimit {
    pub capacity: u64,
    pub window_secs: u64,
}

/// Zero-copy token bucket stored inline in `Vault`.
///
/// Layout (32 bytes, align 1):
///   0..8   capacity:    u64 (LE) — maximum token base units withdrawable per window
///   8..16  window_secs: u64 (LE) — seconds to refill a full bucket from empty
///  16..24  available:   u64 (LE) — token base units currently available to withdraw
///  24..32  carry:       u64 (LE) — refill remainder (capacity * elapsed % window_secs)
#[repr(C)]
pub struct Bucket {
    capacity: [u8; 8],
    window_secs: [u8; 8],
    available: [u8; 8],
    carry: [u8; 8],
}

const _: () = {
    assert!(align_of::<Bucket>() == 1);
    assert!(size_of::<Bucket>() == 32);
};

impl Bucket {
    pub fn check_limit(limit: BucketLimit) -> ProgramResult {
        if limit.capacity == 0 || limit.window_secs == 0 {
            return Err(RateLimitError::InvalidLimits.into());
        }
        Ok(())
    }

    pub fn init(&mut self, limit: BucketLimit) {
        self.capacity = limit.capacity.to_le_bytes();
        self.window_secs = limit.window_secs.to_le_bytes();
        self.available = limit.capacity.to_le_bytes();
        self.carry = 0u64.to_le_bytes();
    }

    pub fn capacity(&self) -> u64 {
        u64::from_le_bytes(self.capacity)
    }

    pub fn window_secs(&self) -> u64 {
        u64::from_le_bytes(self.window_secs)
    }

    pub fn available(&self) -> u64 {
        u64::from_le_bytes(self.available)
    }

    pub fn carry(&self) -> u64 {
        u64::from_le_bytes(self.carry)
    }

    /// Refills this bucket by `elapsed` seconds in `u128` so
    /// `capacity * elapsed + carry` never overflows, preserving the fractional
    /// remainder in `carry` unless the bucket hits `capacity`.
    fn refill(&mut self, elapsed: u64) {
        let capacity = self.capacity();
        let window_secs = self.window_secs() as u128;
        let accrued = (capacity as u128) * (elapsed as u128) + (self.carry() as u128);
        let added = accrued / window_secs;
        let new_available = (self.available() as u128) + added;

        if new_available >= capacity as u128 {
            self.available = capacity.to_le_bytes();
            self.carry = 0u64.to_le_bytes();
        } else {
            self.available = (new_available as u64).to_le_bytes();
            self.carry = ((accrued % window_secs) as u64).to_le_bytes();
        }
    }

    fn apply_limit(&mut self, limit: BucketLimit) {
        self.capacity = limit.capacity.to_le_bytes();
        self.window_secs = limit.window_secs.to_le_bytes();
        self.available = self.available().min(limit.capacity).to_le_bytes();
        self.carry = 0u64.to_le_bytes();
    }
}

/// Zero-copy SPL Token rate-limited vault with two inline token buckets.
///
/// Layout (179 bytes, align 1):
///    0..1    discriminator: u8
///    1..2    version:       u8
///    2..3    bump:          u8
///    3..11   id:            u64 (LE)
///   11..43   admin:         [u8; 32]
///   43..75   mint:          [u8; 32]
///   75..107  token_account: [u8; 32]
///  107..115  last_ts:       i64 (LE)
///  115..179  buckets:       [Bucket; 2]
#[repr(C)]
pub struct Vault {
    discriminator: u8,
    version: u8,
    bump: u8,
    id: [u8; 8],
    admin: [u8; 32],
    mint: [u8; 32],
    token_account: [u8; 32],
    last_ts: [u8; 8],
    buckets: [Bucket; BUCKET_COUNT],
}

const _: () = {
    assert!(align_of::<Vault>() == 1);
    assert!(size_of::<Vault>() == Vault::LEN);
};

impl Vault {
    pub const SEED_PREFIX: &'static [u8] = b"vault";
    pub const DISCRIMINATOR: u8 = 1;
    pub const VERSION: u8 = 1;
    pub const LEN: usize = 179;

    pub fn check_limits(limits: &[BucketLimit; BUCKET_COUNT]) -> ProgramResult {
        for &limit in limits {
            Bucket::check_limit(limit)?;
        }
        Ok(())
    }

    /// Casts a freshly created vault account to `&mut Vault` without checking
    /// header fields. Callers must only use this right after creating the PDA.
    pub fn init_mut(account: &mut AccountView) -> Result<RefMut<'_, Self>, ProgramError> {
        RefMut::try_map(account.try_borrow_mut()?, |data| {
            if data.len() != Self::LEN {
                return Err(ProgramError::InvalidAccountData);
            }
            // SAFETY: Vault is #[repr(C)] with align 1 and size_of == Self::LEN.
            Ok(unsafe { &mut *(data.as_mut_ptr() as *mut Self) })
        })
        .map_err(|(_, e)| e)
    }

    /// Validates owner, length, discriminator, and version, then returns a
    /// zero-copy mutable reference to the vault.
    pub fn load_mut<'a>(program_id: &Address, account: &'a mut AccountView) -> Result<RefMut<'a, Self>, ProgramError> {
        if !account.owned_by(program_id) {
            return Err(ProgramError::InvalidAccountOwner);
        }
        RefMut::try_map(account.try_borrow_mut()?, |data| {
            if data.len() != Self::LEN {
                return Err(ProgramError::InvalidAccountData);
            }
            // SAFETY: Vault is #[repr(C)] with align 1 and size_of == Self::LEN.
            let vault = unsafe { &mut *(data.as_mut_ptr() as *mut Self) };
            if vault.discriminator != Self::DISCRIMINATOR || vault.version != Self::VERSION {
                return Err(ProgramError::InvalidAccountData);
            }
            Ok(vault)
        })
        .map_err(|(_, e)| e)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn init(
        &mut self,
        bump: u8,
        id: u64,
        admin: [u8; 32],
        mint: [u8; 32],
        token_account: [u8; 32],
        limits: &[BucketLimit; BUCKET_COUNT],
        now: i64,
    ) {
        self.discriminator = Self::DISCRIMINATOR;
        self.version = Self::VERSION;
        self.bump = bump;
        self.id = id.to_le_bytes();
        self.admin = admin;
        self.mint = mint;
        self.token_account = token_account;
        self.last_ts = now.to_le_bytes();
        for (bucket, &limit) in self.buckets.iter_mut().zip(limits.iter()) {
            bucket.init(limit);
        }
    }

    pub fn bump(&self) -> u8 {
        self.bump
    }

    pub fn id_bytes(&self) -> [u8; 8] {
        self.id
    }

    pub fn admin(&self) -> &[u8; 32] {
        &self.admin
    }

    pub fn token_account(&self) -> &[u8; 32] {
        &self.token_account
    }

    pub fn last_ts(&self) -> i64 {
        i64::from_le_bytes(self.last_ts)
    }

    fn refill_all(&mut self, now: i64) {
        let last_ts = self.last_ts();
        if now <= last_ts {
            return;
        }
        let elapsed = now.abs_diff(last_ts);
        for bucket in &mut self.buckets {
            bucket.refill(elapsed);
        }
        self.last_ts = now.to_le_bytes();
    }

    /// Refills every bucket to `now`, verifies every bucket can cover `amount`,
    /// then debits `amount` from every bucket.
    pub fn consume(&mut self, now: i64, amount: u64) -> ProgramResult {
        self.refill_all(now);
        for bucket in &self.buckets {
            if amount > bucket.available() {
                return Err(RateLimitError::RateLimited.into());
            }
        }
        for bucket in &mut self.buckets {
            bucket.available = (bucket.available() - amount).to_le_bytes();
        }
        Ok(())
    }

    /// Refills every bucket under the previous limits, then applies the new
    /// limits, clamping each bucket's `available` to its new `capacity` and
    /// clearing `carry`.
    pub fn set_limits(&mut self, now: i64, limits: &[BucketLimit; BUCKET_COUNT]) {
        self.refill_all(now);
        for (bucket, &limit) in self.buckets.iter_mut().zip(limits.iter()) {
            bucket.apply_limit(limit);
        }
    }
}
