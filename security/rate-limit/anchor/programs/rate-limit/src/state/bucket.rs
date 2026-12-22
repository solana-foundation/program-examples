use anchor_lang::prelude::*;

use crate::error::RateLimitError;

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug, PartialEq, Eq, InitSpace)]
pub enum BucketKind {
    /// Debits the withdrawn token amount from the bucket.
    Amount,
    /// Debits 1 per withdrawal (with `capacity = 1`, acts as a cooldown).
    Count,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug, PartialEq, Eq, InitSpace)]
pub struct BucketLimit {
    pub kind: BucketKind,
    /// Max burst (bucket size); sustained rate is `capacity / window_secs`.
    pub capacity: u64,
    /// Seconds required to refill a full bucket from empty.
    pub window_secs: u64,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug, PartialEq, Eq, InitSpace)]
pub struct Bucket {
    pub kind: BucketKind,
    /// Max burst (bucket size); sustained rate is `capacity / window_secs`.
    pub capacity: u64,
    /// Seconds required to refill a full bucket from empty.
    pub window_secs: u64,
    /// Units currently available.
    pub available: u64,
    /// Refill remainder (`capacity * elapsed % window_secs`).
    pub carry: u64,
}

impl Bucket {
    pub fn check_limit(limit: BucketLimit) -> Result<()> {
        require!(limit.capacity > 0 && limit.window_secs > 0, RateLimitError::InvalidLimits);
        Ok(())
    }

    pub fn from_limit(limit: BucketLimit) -> Self {
        Self {
            kind: limit.kind,
            capacity: limit.capacity,
            window_secs: limit.window_secs,
            available: limit.capacity,
            carry: 0,
        }
    }

    pub(crate) fn cost(&self, amount: u64) -> u64 {
        match self.kind {
            BucketKind::Amount => amount,
            BucketKind::Count => 1,
        }
    }

    /// Refills this bucket by `elapsed` seconds using checked `u128` math,
    /// preserving the fractional remainder in `carry` unless the bucket hits
    /// `capacity`.
    pub(crate) fn refill(&mut self, elapsed: u64) -> Result<()> {
        let window_secs = u128::from(self.window_secs);
        let accrued = u128::from(self.capacity)
            .checked_mul(u128::from(elapsed))
            .and_then(|v| v.checked_add(u128::from(self.carry)))
            .ok_or(RateLimitError::ArithmeticOverflow)?;
        let added = accrued.checked_div(window_secs).ok_or(RateLimitError::ArithmeticOverflow)?;
        let new_available = u128::from(self.available).checked_add(added).ok_or(RateLimitError::ArithmeticOverflow)?;

        if new_available >= u128::from(self.capacity) {
            self.available = self.capacity;
            self.carry = 0;
        } else {
            let remainder = accrued.checked_rem(window_secs).ok_or(RateLimitError::ArithmeticOverflow)?;
            self.available = u64::try_from(new_available).map_err(|_| RateLimitError::ArithmeticOverflow)?;
            self.carry = u64::try_from(remainder).map_err(|_| RateLimitError::ArithmeticOverflow)?;
        }
        Ok(())
    }

    pub(crate) fn debit(&mut self, cost: u64) -> Result<()> {
        self.available = self.available.checked_sub(cost).ok_or(RateLimitError::RateLimited)?;
        Ok(())
    }
}
