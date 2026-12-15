use pinocchio::{error::ProgramError, AccountView, ProgramResult};
use pinocchio_token_2022::{
    instructions::transfer_fee::{InitializeTransferFeeConfig, SetTransferFee},
    ID,
};

use crate::utils::{create_account, initialize_mint};

/// The payer sets the fee and can withdraw the fees withheld on transfers.
pub fn process(accounts: &[AccountView], decimals: u8) -> ProgramResult {
    let [mint, authority, payer, rent, _system, _token] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    // Cap the fee at five whole tokens, expressed in base units.
    let maximum_fee = 10u64
        .checked_pow(u32::from(decimals))
        .and_then(|scale| scale.checked_mul(5))
        .ok_or(ProgramError::InvalidInstructionData)?;

    // pinocchio-token-2022 0.4 lacks this size. Add the padded base, account type,
    // TLV header and 108-byte value (two authorities, withheld amount and two fee schedules).
    let space = 165 + 1 + 4 + 108;
    create_account(payer, mint, space)?;
    InitializeTransferFeeConfig {
        mint,
        transfer_fee_config_authority: Some(payer.address()),
        withdraw_withheld_authority: Some(payer.address()),
        transfer_fee_basis_points: 100,
        maximum_fee,
        token_program: &ID,
    }
    .invoke()?;
    initialize_mint(mint, rent, authority, decimals)?;

    // Schedule a change from 1% to 10% using the config authority's signature.
    SetTransferFee::<AccountView>::new(&ID, mint, payer, 1000, maximum_fee).invoke()
}
