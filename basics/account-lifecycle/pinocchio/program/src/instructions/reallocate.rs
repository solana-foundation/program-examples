use pinocchio::{
    error::ProgramError,
    sysvars::{rent::Rent, Sysvar},
    AccountView, ProgramResult, Resize,
};
use pinocchio_system::instructions::Transfer;

use super::{refund, ADDRESS_LEN, EXTENDED_LEN, WORK_LEN};

pub fn grow(profile: &mut AccountView, user: &AccountView, region: &[u8]) -> ProgramResult {
    if profile.data_len() != ADDRESS_LEN {
        return Err(ProgramError::InvalidAccountData);
    }

    // Extra lamports sent directly to the PDA count toward the new minimum.
    let minimum = Rent::get()?.try_minimum_balance(EXTENDED_LEN)?;
    let shortfall = minimum.saturating_sub(profile.lamports());
    if shortfall > 0 {
        Transfer { from: user, to: profile, lamports: shortfall }.invoke()?;
    }

    profile.resize(EXTENDED_LEN)?;
    profile.try_borrow_mut()?[ADDRESS_LEN..].copy_from_slice(region);
    Ok(())
}

pub fn shrink(profile: &mut AccountView, user: &mut AccountView, work: &[u8]) -> ProgramResult {
    if profile.data_len() != EXTENDED_LEN {
        return Err(ProgramError::InvalidAccountData);
    }

    // Replace the entire address with a smaller employment record.
    profile.resize(WORK_LEN)?;
    profile.try_borrow_mut()?.copy_from_slice(work);
    refund(profile, user, Rent::get()?.try_minimum_balance(WORK_LEN)?)
}
