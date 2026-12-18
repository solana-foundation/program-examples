use core::mem::{align_of, size_of};

use pinocchio::{account::RefMut, error::ProgramError, AccountView, Address, ProgramResult};

use crate::{error::RateLimitError, util::read_u64};

pub const BUCKET_COUNT: usize = 2;

#[repr(u8)]
#[derive(Clone, Copy)]
pub enum BucketKind {
    /// Debits the withdrawn token amount from the bucket.
    Amount = 0,
    /// Debits 1 per withdrawal (with `capacity = 1`, acts as a cooldown).
    Count = 1,
}

impl BucketKind {
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Amount),
            1 => Some(Self::Count),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub struct BucketLimit {
    pub kind: BucketKind,
    pub capacity: u64,
    pub window_secs: u64,
}

impl BucketLimit {
    pub const LEN: usize = 17;

    pub fn parse(data: &[u8]) -> Result<Self, ProgramError> {
        if data.len() != Self::LEN {
            return Err(ProgramError::InvalidInstructionData);
        }
        let kind = BucketKind::from_u8(data[0]).ok_or(ProgramError::InvalidInstructionData)?;
        Ok(Self { kind, capacity: read_u64(&data[1..9])?, window_secs: read_u64(&data[9..17])? })
    }
}

/// Zero-copy token bucket stored inline in `Vault`.
///
/// Layout (33 bytes, align 1):
///    0..1   kind:        u8       — 0 = Amount (token base units), 1 = Count (withdrawals)
///    1..9   capacity:    u64 (LE) — maximum units withdrawable per window
///    9..17  window_secs: u64 (LE) — seconds to refill a full bucket from empty
///   17..25  available:   u64 (LE) — units currently available
///   25..33  carry:       u64 (LE) — refill remainder (capacity * elapsed % window_secs)
#[repr(C)]
pub struct Bucket {
    kind: u8,
    capacity: [u8; 8],
    window_secs: [u8; 8],
    available: [u8; 8],
    carry: [u8; 8],
}

const _: () = {
    assert!(align_of::<Bucket>() == 1);
    assert!(size_of::<Bucket>() == 33);
};

impl Bucket {
    pub fn check_limit(limit: BucketLimit) -> ProgramResult {
        if limit.capacity == 0 || limit.window_secs == 0 {
            return Err(RateLimitError::InvalidLimits.into());
        }
        Ok(())
    }

    pub fn init(&mut self, limit: BucketLimit) {
        self.kind = limit.kind as u8;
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

    fn cost(&self, amount: u64) -> Result<u64, ProgramError> {
        match BucketKind::from_u8(self.kind) {
            Some(BucketKind::Amount) => Ok(amount),
            Some(BucketKind::Count) => Ok(1),
            None => Err(ProgramError::InvalidAccountData),
        }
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
}

/// Zero-copy SPL Token rate-limited vault with two inline token buckets.
///
/// Layout (149 bytes, align 1):
///    0..1   discriminator: u8
///    1..2   version:       u8
///    2..3   bump:          u8
///    3..11  id:            u64 (LE)
///   11..43  admin:         [u8; 32]
///   43..75  mint:          [u8; 32]
///   75..83  last_update:   i64 (LE)
///   83..149 buckets:       [Bucket; 2]
#[repr(C)]
pub struct Vault {
    discriminator: u8,
    version: u8,
    bump: u8,
    id: [u8; 8],
    admin: [u8; 32],
    mint: [u8; 32],
    last_update: [u8; 8],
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
    pub const LEN: usize = 149;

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

    pub fn init(
        &mut self,
        bump: u8,
        id: u64,
        admin: [u8; 32],
        mint: [u8; 32],
        limits: &[BucketLimit; BUCKET_COUNT],
        now: i64,
    ) {
        self.discriminator = Self::DISCRIMINATOR;
        self.version = Self::VERSION;
        self.bump = bump;
        self.id = id.to_le_bytes();
        self.admin = admin;
        self.mint = mint;
        self.last_update = now.to_le_bytes();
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

    pub fn mint(&self) -> &[u8; 32] {
        &self.mint
    }

    pub fn last_update(&self) -> i64 {
        i64::from_le_bytes(self.last_update)
    }

    fn refill_all(&mut self, now: i64) {
        let last_update = self.last_update();
        if now <= last_update {
            return;
        }
        let elapsed = now.abs_diff(last_update);
        for bucket in &mut self.buckets {
            bucket.refill(elapsed);
        }
        self.last_update = now.to_le_bytes();
    }

    /// Refills every bucket to `now`, verifies every bucket can cover its cost
    /// (`amount` for `Amount`, `1` for `Count`), then debits every bucket.
    pub fn consume(&mut self, now: i64, amount: u64) -> ProgramResult {
        self.refill_all(now);
        let mut costs = [0u64; BUCKET_COUNT];
        for (cost, bucket) in costs.iter_mut().zip(self.buckets.iter()) {
            *cost = bucket.cost(amount)?;
            if *cost > bucket.available() {
                return Err(RateLimitError::RateLimited.into());
            }
        }
        for (cost, bucket) in costs.into_iter().zip(self.buckets.iter_mut()) {
            bucket.available = (bucket.available() - cost).to_le_bytes();
        }
        Ok(())
    }
}
