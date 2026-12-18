use core::mem::{align_of, size_of};

use pinocchio::{error::ProgramError, ProgramResult};

use crate::{error::RateLimitError, util::read_u64};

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
///    1..9   capacity:    u64 (LE) — max burst (bucket size); sustained rate is capacity / window_secs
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

    pub(crate) fn cost(&self, amount: u64) -> Result<u64, ProgramError> {
        match BucketKind::from_u8(self.kind) {
            Some(BucketKind::Amount) => Ok(amount),
            Some(BucketKind::Count) => Ok(1),
            None => Err(ProgramError::InvalidAccountData),
        }
    }

    /// Refills this bucket by `elapsed` seconds using checked `u128` math,
    /// preserving the fractional remainder in `carry` unless the bucket hits
    /// `capacity`.
    pub(crate) fn refill(&mut self, elapsed: u64) -> ProgramResult {
        let capacity = self.capacity();
        let window_secs = u128::from(self.window_secs());
        let accrued = u128::from(capacity)
            .checked_mul(u128::from(elapsed))
            .and_then(|v| v.checked_add(u128::from(self.carry())))
            .ok_or(ProgramError::ArithmeticOverflow)?;
        let added = accrued.checked_div(window_secs).ok_or(ProgramError::ArithmeticOverflow)?;
        let new_available = u128::from(self.available()).checked_add(added).ok_or(ProgramError::ArithmeticOverflow)?;

        if new_available >= u128::from(capacity) {
            self.available = capacity.to_le_bytes();
            self.carry = 0u64.to_le_bytes();
        } else {
            let remainder = accrued.checked_rem(window_secs).ok_or(ProgramError::ArithmeticOverflow)?;
            self.available = u64::try_from(new_available).map_err(|_| ProgramError::ArithmeticOverflow)?.to_le_bytes();
            self.carry = u64::try_from(remainder).map_err(|_| ProgramError::ArithmeticOverflow)?.to_le_bytes();
        }
        Ok(())
    }

    pub(crate) fn debit(&mut self, cost: u64) -> ProgramResult {
        let remaining = self.available().checked_sub(cost).ok_or(RateLimitError::RateLimited)?;
        self.available = remaining.to_le_bytes();
        Ok(())
    }
}
