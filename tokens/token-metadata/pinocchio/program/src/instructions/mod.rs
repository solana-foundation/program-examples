pub mod collection;
pub mod create_token;
pub mod init_authority;
pub mod mint_nft;
pub mod verify_collection;

use pinocchio::{error::ProgramError, AccountView, Address};

const MINT_SEED: &[u8] = b"mint_authority";
const COLLECTION_SEED: &[u8] = b"authority";

// Each payer controls their own authority in each flow.
fn authority_bump(
    program_id: &Address,
    payer: &AccountView,
    authority: &AccountView,
    prefix: &[u8],
) -> Result<u8, ProgramError> {
    if !payer.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }
    let (expected, bump) = Address::find_program_address(&[prefix, payer.address().as_ref()], program_id);
    if authority.address() != &expected {
        return Err(ProgramError::InvalidSeeds);
    }
    Ok(bump)
}

fn stored_bump(program_id: &Address, payer: &AccountView, authority: &AccountView) -> Result<u8, ProgramError> {
    if !payer.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }
    if !authority.owned_by(program_id) {
        return Err(ProgramError::IllegalOwner);
    }
    let [bump] = *authority.try_borrow()? else {
        return Err(ProgramError::InvalidAccountData);
    };
    let expected = Address::create_program_address(&[MINT_SEED, payer.address().as_ref(), &[bump]], program_id)
        .map_err(|_| ProgramError::InvalidSeeds)?;
    if authority.address() != &expected {
        return Err(ProgramError::InvalidSeeds);
    }
    Ok(bump)
}
