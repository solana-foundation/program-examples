use pinocchio::{AccountView, ProgramResult};

use super::refund;

pub fn close(profile: &mut AccountView, user: &mut AccountView) -> ProgramResult {
    refund(profile, user, 0)?;
    profile.close()
}
