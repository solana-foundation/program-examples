use anchor_lang::prelude::*;

use crate::{
    error::RateLimitError,
    state::{Bucket, BucketLimit},
};

pub const BUCKET_COUNT: usize = 2;

#[account]
#[derive(InitSpace)]
pub struct Vault {
    pub bump: u8,
    pub id: u64,
    pub admin: Pubkey,
    pub mint: Pubkey,
    pub last_update: i64,
    pub buckets: [Bucket; BUCKET_COUNT],
}

impl Vault {
    pub const SEED_PREFIX: &'static [u8] = b"vault";

    pub fn check_limits(limits: &[BucketLimit; BUCKET_COUNT]) -> Result<()> {
        for &limit in limits {
            Bucket::check_limit(limit)?;
        }
        Ok(())
    }

    fn refill_all(&mut self, now: i64) -> Result<()> {
        if now <= self.last_update {
            return Ok(());
        }
        let elapsed = now.abs_diff(self.last_update);
        for bucket in &mut self.buckets {
            bucket.refill(elapsed)?;
        }
        self.last_update = now;
        Ok(())
    }

    /// Refills every bucket to `now`, verifies every bucket can cover its cost
    /// (`amount` for `Amount`, `1` for `Count`), then debits every bucket.
    pub fn consume(&mut self, now: i64, amount: u64) -> Result<()> {
        self.refill_all(now)?;
        let mut costs = [0u64; BUCKET_COUNT];
        for (cost, bucket) in costs.iter_mut().zip(self.buckets.iter()) {
            *cost = bucket.cost(amount);
            require!(*cost <= bucket.available, RateLimitError::RateLimited);
        }
        for (cost, bucket) in costs.into_iter().zip(self.buckets.iter_mut()) {
            bucket.debit(cost)?;
        }
        Ok(())
    }
}
