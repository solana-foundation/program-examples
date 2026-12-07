#![no_std]

use pinocchio::{error::ProgramError, nostd_panic_handler, AccountView, Address, ProgramResult};

pub mod poseidon;

pinocchio::address::declare_id!("27mnTVmT7q1ncZ2mMd1oPRYXkVcFkBkkXquauaUAckuT");

#[cfg(not(feature = "no-entrypoint"))]
pinocchio::entrypoint!(process_instruction);

nostd_panic_handler!();

pub const ADDRESS: usize = 32;
pub const SCALAR: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Error {
    InvalidInputLength,
    InvalidCommitmentAccount,
    AlreadyCommitted,
    InputNotCanonical,
    CommitmentMismatch,
    WrongCommitter,
    SyscallFailed,
    SyscallUnavailable,
}

impl From<Error> for ProgramError {
    fn from(e: Error) -> Self {
        ProgramError::Custom(e as u32)
    }
}

pub fn process_instruction(
    program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    let (discriminator, input) = instruction_data.split_first().ok_or(ProgramError::InvalidInstructionData)?;
    let [commitment, committer, ..] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    // Only this program can write accounts it owns, so the stored committer and commitment came
    // from `commit`.
    if !commitment.owned_by(program_id) || commitment.data_len() != ADDRESS + SCALAR {
        return Err(Error::InvalidCommitmentAccount.into());
    }
    // Both instructions act for the committer, so the committer must sign.
    if !committer.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    match discriminator {
        0 => commit(commitment, committer.address(), input),
        1 => reveal(commitment, committer.address(), input),
        _ => Err(ProgramError::InvalidInstructionData),
    }
}

/// Stores a commitment and its committer in an empty commitment account.
/// Accounts: `[commitment (signer), committer (signer)]`.
/// Commitment account: `committer (32 bytes) ‖ poseidon::hash([value, salt]) (32 bytes)`, all
/// zeros until committed.
/// Input: `commitment (32 bytes)`.
fn commit(account: &mut AccountView, committer: &Address, input: &[u8]) -> ProgramResult {
    // Without the commitment account's own signature, anyone who sees it created could commit into it
    // first and lock its holder out.
    if !account.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }
    let commitment: &[u8; SCALAR] = input.try_into().map_err(|_| Error::InvalidInputLength)?;
    let mut data = account.try_borrow_mut()?;
    // A commitment is set once; overwriting it would let the committer change the value after seeing
    // others' moves.
    if data.iter().any(|&byte| byte != 0) {
        return Err(Error::AlreadyCommitted.into());
    }
    data[..ADDRESS].copy_from_slice(committer.as_array());
    data[ADDRESS..].copy_from_slice(commitment);
    Ok(())
}

/// Checks a revealed value and salt against the stored commitment, signed by its committer.
/// Accounts: `[commitment, committer (signer)]`.
/// Input: `value ‖ salt`, 32-byte big-endian scalars below `poseidon::MODULUS`.
fn reveal(account: &AccountView, committer: &Address, input: &[u8]) -> ProgramResult {
    let (value, salt) = input.split_at_checked(SCALAR).ok_or(Error::InvalidInputLength)?;
    let inputs: [[u8; SCALAR]; 2] = [
        value.try_into().map_err(|_| Error::InvalidInputLength)?,
        salt.try_into().map_err(|_| Error::InvalidInputLength)?,
    ];
    // `x` and `x + MODULUS` hash to the same value, so accepting both would give two openings of one
    // commitment.
    if inputs.iter().any(|scalar| scalar >= &poseidon::MODULUS) {
        return Err(Error::InputNotCanonical.into());
    }
    let data = account.try_borrow()?;
    let (stored_committer, commitment) = data.split_at(ADDRESS);
    // Only the committer can open the commitment, so a copied reveal from another account fails.
    if stored_committer != committer.as_array() {
        return Err(Error::WrongCommitter.into());
    }
    if poseidon::hash(&inputs)? != *commitment {
        return Err(Error::CommitmentMismatch.into());
    }
    Ok(())
}
