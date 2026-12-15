use solana_account_info::AccountInfo;
use solana_cpi::invoke_signed;
use solana_program_error::{ProgramError, ProgramResult};
use solana_pubkey::Pubkey;
use solana_system_interface::{instruction as system, program::ID as SYSTEM_ID};
use solana_sysvar::{rent::Rent, Sysvar};

pub const PREFIX: &[u8] = b"mint_authority";

fn canonical_bump(program_id: &Pubkey, authority: &AccountInfo, payer: &AccountInfo) -> Result<u8, ProgramError> {
    if !payer.is_signer {
        return Err(ProgramError::MissingRequiredSignature);
    }
    let (expected, bump) = Pubkey::find_program_address(&[PREFIX, payer.key.as_ref()], program_id);
    if authority.key != &expected {
        return Err(ProgramError::InvalidSeeds);
    }
    Ok(bump)
}

pub fn init(program_id: &Pubkey, accounts: &[AccountInfo]) -> ProgramResult {
    let [authority, payer, system_program] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    if system_program.key != &SYSTEM_ID {
        return Err(ProgramError::IncorrectProgramId);
    }
    let bump = canonical_bump(program_id, authority, payer)?;
    let needed = Rent::get()?.minimum_balance(1).saturating_sub(authority.lamports());
    invoke_signed(
        &system::create_account_allow_prefund(authority.key, Some((payer.key, needed)), 1, program_id),
        accounts,
        &[&[PREFIX, payer.key.as_ref(), &[bump]]],
    )?;
    authority.try_borrow_mut_data()?[0] = bump;
    Ok(())
}

// Check the same signer on both sides of the gap between creating and issuing the NFT.
pub fn checked_bump(program_id: &Pubkey, authority: &AccountInfo, payer: &AccountInfo) -> Result<u8, ProgramError> {
    let bump = canonical_bump(program_id, authority, payer)?;
    if authority.owner != program_id || *authority.try_borrow_data()? != [bump] {
        return Err(ProgramError::InvalidAccountData);
    }
    Ok(bump)
}
