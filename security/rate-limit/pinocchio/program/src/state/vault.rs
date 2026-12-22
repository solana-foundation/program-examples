use core::mem::{align_of, size_of};

use pinocchio::{account::RefMut, error::ProgramError, AccountView, Address, ProgramResult};

use crate::{
    error::RateLimitError,
    state::{Bucket, BucketLimit},
};

pub const BUCKET_COUNT: usize = 2;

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

    fn refill_all(&mut self, now: i64) -> ProgramResult {
        let last_update = self.last_update();
        if now <= last_update {
            return Ok(());
        }
        let elapsed = now.abs_diff(last_update);
        for bucket in &mut self.buckets {
            bucket.refill(elapsed)?;
        }
        self.last_update = now.to_le_bytes();
        Ok(())
    }

    /// Refills every bucket to `now`, verifies every bucket can cover its cost
    /// (`amount` for `Amount`, `1` for `Count`), then debits every bucket.
    pub fn consume(&mut self, now: i64, amount: u64) -> ProgramResult {
        self.refill_all(now)?;
        let mut costs = [0u64; BUCKET_COUNT];
        for (cost, bucket) in costs.iter_mut().zip(self.buckets.iter()) {
            *cost = bucket.cost(amount)?;
            if *cost > bucket.available() {
                return Err(RateLimitError::RateLimited.into());
            }
        }
        for (cost, bucket) in costs.into_iter().zip(self.buckets.iter_mut()) {
            bucket.debit(cost)?;
        }
        Ok(())
    }
}
