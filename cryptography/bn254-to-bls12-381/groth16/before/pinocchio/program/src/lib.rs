#![no_std]

use pinocchio::{error::ProgramError, nostd_panic_handler, AccountView, Address, ProgramResult};

pinocchio::address::declare_id!("7Q3kQsMtWQttfh4HxdUZN17QaejirLNKpxJJkYa3nAMj");

#[cfg(not(feature = "no-entrypoint"))]
pinocchio::entrypoint!(process_instruction);

nostd_panic_handler!();

pub const G1_POINT: usize = 64;
pub const G2_POINT: usize = 128;
pub const SCALAR: usize = 32;
pub const PROOF: usize = G1_POINT + G2_POINT + G1_POINT;

const ALT_BN128_G1_ADD_BE: u64 = 0;
const ALT_BN128_G1_MUL_BE: u64 = 2;
const ALT_BN128_PAIRING_BE: u64 = 3;
const PAIRING_RESULT: usize = 32;
const PAIRING_TRUE: [u8; PAIRING_RESULT] = {
    let mut one = [0u8; PAIRING_RESULT];
    one[PAIRING_RESULT - 1] = 1;
    one
};
const SCALAR_FIELD_MODULUS: [u8; SCALAR] = [
    0x30, 0x64, 0x4e, 0x72, 0xe1, 0x31, 0xa0, 0x29, 0xb8, 0x50, 0x45, 0xb6, 0x81, 0x81, 0x58, 0x5d, 0x28, 0x33, 0xe8,
    0x48, 0x79, 0xb9, 0x70, 0x91, 0x43, 0xe1, 0xf5, 0x93, 0xf0, 0x00, 0x00, 0x01,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Error {
    InvalidInputLength,
    SyscallFailed,
    SyscallUnavailable,
    ProofVerificationFailed,
    PublicInputNotCanonical,
    InvalidVerifyingKeyAccount,
    IdentityInVerifyingKey,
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
    let verifying_key = accounts.first().ok_or(ProgramError::NotEnoughAccountKeys)?;
    if !verifying_key.owned_by(program_id) {
        return Err(Error::InvalidVerifyingKeyAccount.into());
    }

    match discriminator {
        0 => verify(verifying_key, input),
        _ => Err(ProgramError::InvalidInstructionData),
    }
}

/// Checks a proof against the stored verifying key.
/// Account: `alpha (G1) ‖ beta (G2) ‖ gamma (G2) ‖ delta (G2) ‖ ic[0..=n] (G1)`.
/// Input: `-A (G1) ‖ B (G2) ‖ C (G1) ‖ public_inputs[n] (32-byte big-endian scalars)`.
fn verify(verifying_key: &AccountView, input: &[u8]) -> ProgramResult {
    let (proof, public_inputs) = input.split_at_checked(PROOF).ok_or(Error::InvalidInputLength)?;
    if !public_inputs.len().is_multiple_of(SCALAR) {
        return Err(Error::InvalidInputLength.into());
    }

    let data = verifying_key.try_borrow()?;
    let (alpha, rest) = data.split_at_checked(G1_POINT).ok_or(Error::InvalidVerifyingKeyAccount)?;
    let (g2_points, ic) = rest.split_at_checked(G2_POINT * 3).ok_or(Error::InvalidVerifyingKeyAccount)?;
    if ic.len() != G1_POINT * (public_inputs.len() / SCALAR + 1) {
        return Err(Error::InvalidInputLength.into());
    }
    let (beta, rest) = g2_points.split_at(G2_POINT);
    let (gamma, delta) = rest.split_at(G2_POINT);
    if [alpha, beta, gamma, delta].into_iter().any(is_identity) {
        return Err(Error::IdentityInVerifyingKey.into());
    }

    let prepared = prepare_inputs(public_inputs, ic)?;
    let (negated_a, rest) = proof.split_at(G1_POINT);
    let (b, c) = rest.split_at(G2_POINT);
    if !pairing_check([negated_a, alpha, &prepared, c], [b, beta, gamma, delta])? {
        return Err(Error::ProofVerificationFailed.into());
    }
    Ok(())
}

/// Computes `L = ic[0] + Σ public_inputs[i] · ic[i + 1]`.
fn prepare_inputs(public_inputs: &[u8], ic: &[u8]) -> Result<[u8; G1_POINT], ProgramError> {
    let (first, rest) = ic.split_first_chunk::<G1_POINT>().ok_or(Error::InvalidInputLength)?;
    let mut prepared = *first;
    let mut mul_input = [0u8; G1_POINT + SCALAR];
    let mut add_input = [0u8; G1_POINT * 2];
    for (scalar, point) in public_inputs.chunks_exact(SCALAR).zip(rest.chunks_exact(G1_POINT)) {
        if scalar >= &SCALAR_FIELD_MODULUS[..] {
            return Err(Error::PublicInputNotCanonical.into());
        }
        mul_input[..G1_POINT].copy_from_slice(point);
        mul_input[G1_POINT..].copy_from_slice(scalar);
        alt_bn128_group_op(ALT_BN128_G1_MUL_BE, &mul_input, &mut add_input[G1_POINT..])?;
        add_input[..G1_POINT].copy_from_slice(&prepared);
        alt_bn128_group_op(ALT_BN128_G1_ADD_BE, &add_input, &mut prepared)?;
    }
    Ok(prepared)
}

/// Checks `e(-A, B) · e(alpha, beta) · e(L, gamma) · e(C, delta) == 1`.
fn pairing_check(g1: [&[u8]; 4], g2: [&[u8]; 4]) -> Result<bool, ProgramError> {
    let mut input = [0u8; (G1_POINT + G2_POINT) * 4];
    for ((pair, g1_point), g2_point) in input.chunks_exact_mut(G1_POINT + G2_POINT).zip(g1).zip(g2) {
        pair[..G1_POINT].copy_from_slice(g1_point);
        pair[G1_POINT..].copy_from_slice(g2_point);
    }

    let mut result = [0u8; PAIRING_RESULT];
    alt_bn128_group_op(ALT_BN128_PAIRING_BE, &input, &mut result)?;
    Ok(result == PAIRING_TRUE)
}

fn is_identity(point: &[u8]) -> bool {
    point.iter().all(|&byte| byte == 0)
}

#[inline(always)]
fn alt_bn128_group_op(group_op: u64, input: &[u8], output: &mut [u8]) -> Result<(), ProgramError> {
    #[cfg(target_os = "solana")]
    {
        let code = unsafe {
            solana_define_syscall::definitions::sol_alt_bn128_group_op(
                group_op,
                input.as_ptr(),
                input.len() as u64,
                output.as_mut_ptr(),
            )
        };
        match code {
            0 => Ok(()),
            _ => Err(Error::SyscallFailed.into()),
        }
    }
    #[cfg(not(target_os = "solana"))]
    {
        let _ = (group_op, input, output);
        Err(Error::SyscallUnavailable.into())
    }
}
