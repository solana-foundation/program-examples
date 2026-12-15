mod close;
mod create;
mod reallocate;
mod update;

pub use close::close;
pub use create::create;
pub use reallocate::{grow, shrink};
pub use update::update;

use pinocchio::{error::ProgramError, AccountView, ProgramResult};

pub const PROFILE_SEED: &[u8] = b"profile";

// Each layout has a distinct size, so the data length identifies the current state.
pub const ADDRESS_LEN: usize = 16 + 1 + 16 + 16; // name, house number, street, city
pub const REGION_LEN: usize = 8 + 4; // state, ZIP code
pub const EXTENDED_LEN: usize = ADDRESS_LEN + REGION_LEN;
pub const WORK_LEN: usize = 8 + 8 + 8 + 1; // name, position, company, years employed

fn refund(profile: &mut AccountView, user: &mut AccountView, keep: u64) -> ProgramResult {
    let amount = profile.lamports().checked_sub(keep).ok_or(ProgramError::InsufficientFunds)?;
    let balance = user.lamports().checked_add(amount).ok_or(ProgramError::ArithmeticOverflow)?;
    profile.set_lamports(keep);
    user.set_lamports(balance);
    Ok(())
}
