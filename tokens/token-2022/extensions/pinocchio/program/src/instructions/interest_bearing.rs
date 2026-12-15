use pinocchio::{error::ProgramError, AccountView, ProgramResult};
use pinocchio_token_2022::{
    instructions::interest_bearing_mint::{Initialize, Update},
    ID,
};

use crate::utils::{create_account, initialize_mint};

/// Interest changes the displayed amount while the raw token balance stays the same.
pub fn process(accounts: &[AccountView], decimals: u8) -> ProgramResult {
    let [mint, authority, payer, rent, _system, _token] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    // pinocchio-token-2022 0.4 lacks this size. Add the padded base, account type,
    // TLV header and 52-byte value (rate authority, two timestamps and two rates).
    let space = 165 + 1 + 4 + 52;
    create_account(payer, mint, space)?;
    Initialize { mint, rate_authority: Some(payer.address()), rate: 0, token_program: &ID }.invoke()?;
    initialize_mint(mint, rent, authority, decimals)?;

    // The rate authority signs the change from 0% to 1% (100 basis points).
    Update::<AccountView>::new(&ID, mint, payer, 100).invoke()
}
