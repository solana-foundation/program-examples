#![no_std]

use pinocchio::{error::ProgramError, nostd_panic_handler, AccountView, Address, ProgramResult};
use solana_define_syscall::curve_constants::{BLS12_381_BE, BLS12_381_G1_BE, GROUP_OP_ADD, GROUP_OP_MUL};

pinocchio::address::declare_id!("CJEc9XkCC7PuQVVwpMHDqHpkauNWS4BqMHhYLHM4Kbf7");

#[cfg(not(feature = "no-entrypoint"))]
pinocchio::entrypoint!(process_instruction);

nostd_panic_handler!();

pub const G1_POINT: usize = 96;
pub const G2_POINT: usize = 192;
pub const SCALAR: usize = 32;
pub const PROOF: usize = G1_POINT + G2_POINT + G1_POINT;
pub const DERIVED_INPUTS: usize = 2;

const INFINITY_FLAG: u8 = 0x40;
const PAIRING_RESULT: usize = 576;
const PAIRING_TRUE: [u8; PAIRING_RESULT] = {
    let mut one = [0u8; PAIRING_RESULT];
    one[PAIRING_RESULT - 1] = 1;
    one
};
const SCALAR_FIELD_MODULUS: [u8; SCALAR] = [
    0x73, 0xed, 0xa7, 0x53, 0x29, 0x9d, 0x7d, 0x48, 0x33, 0x39, 0xd8, 0x08, 0x09, 0xa1, 0xd8, 0x05, 0x53, 0xbd, 0xa4,
    0x02, 0xff, 0xfe, 0x5b, 0xfe, 0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x01,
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
    let [verifying_key, signer, ..] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    if !verifying_key.owned_by(program_id) {
        return Err(Error::InvalidVerifyingKeyAccount.into());
    }
    if !signer.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    match discriminator {
        0 => verify(verifying_key, signer.address(), input),
        _ => Err(ProgramError::InvalidInstructionData),
    }
}

/// Checks a proof against the stored verifying key, bound to the signer.
/// Accounts: `[verifying_key, signer]`.
/// Verifying key account: `alpha (G1) ‖ beta (G2) ‖ gamma (G2) ‖ delta (G2) ‖ ic[0..=n + DERIVED_INPUTS] (G1)`.
/// Input: `-A (G1) ‖ B (G2) ‖ C (G1) ‖ public_inputs[n] (32-byte big-endian scalars)`.
/// The program appends two public inputs derived from the signer, never read from `input`.
fn verify(verifying_key: &AccountView, signer: &Address, input: &[u8]) -> ProgramResult {
    let (proof, public_inputs) = input.split_at_checked(PROOF).ok_or(Error::InvalidInputLength)?;
    if !public_inputs.len().is_multiple_of(SCALAR) {
        return Err(Error::InvalidInputLength.into());
    }

    let data = verifying_key.try_borrow()?;
    let (alpha, rest) = data.split_at_checked(G1_POINT).ok_or(Error::InvalidVerifyingKeyAccount)?;
    let (g2_points, ic) = rest.split_at_checked(G2_POINT * 3).ok_or(Error::InvalidVerifyingKeyAccount)?;
    if ic.len() != G1_POINT * (public_inputs.len() / SCALAR + DERIVED_INPUTS + 1) {
        return Err(Error::InvalidInputLength.into());
    }
    let (beta, rest) = g2_points.split_at(G2_POINT);
    let (gamma, delta) = rest.split_at(G2_POINT);
    if [alpha, beta, gamma, delta].into_iter().any(is_identity) {
        return Err(Error::IdentityInVerifyingKey.into());
    }

    let halves = address_halves(signer);
    let derived = [halves[0].as_slice(), halves[1].as_slice()];
    let prepared = prepare_inputs(public_inputs.chunks_exact(SCALAR).chain(derived), ic)?;
    let (negated_a, rest) = proof.split_at(G1_POINT);
    let (b, c) = rest.split_at(G2_POINT);
    if !pairing_check([negated_a, alpha, &prepared, c], [b, beta, gamma, delta])? {
        return Err(Error::ProofVerificationFailed.into());
    }
    Ok(())
}

/// Splits an address into two 32-byte big-endian scalars, each holding 16 of its bytes in order.
fn address_halves(address: &Address) -> [[u8; SCALAR]; 2] {
    let mut halves = [[0u8; SCALAR]; 2];
    for (half, bytes) in halves.iter_mut().zip(address.as_array().chunks_exact(SCALAR / 2)) {
        half[SCALAR / 2..].copy_from_slice(bytes);
    }
    halves
}

/// Computes `L = ic[0] + Σ public_inputs[i] · ic[i + 1]`.
fn prepare_inputs<'a>(
    public_inputs: impl Iterator<Item = &'a [u8]>,
    ic: &[u8],
) -> Result<[u8; G1_POINT], ProgramError> {
    let (first, rest) = ic.split_first_chunk::<G1_POINT>().ok_or(Error::InvalidInputLength)?;
    let mut prepared = *first;
    let mut term = [0u8; G1_POINT];
    let mut sum = [0u8; G1_POINT];
    for (scalar, point) in public_inputs.zip(rest.chunks_exact(G1_POINT)) {
        if scalar >= &SCALAR_FIELD_MODULUS[..] {
            return Err(Error::PublicInputNotCanonical.into());
        }
        curve_group_op(BLS12_381_G1_BE, GROUP_OP_MUL, scalar, point, &mut term)?;
        curve_group_op(BLS12_381_G1_BE, GROUP_OP_ADD, &prepared, &term, &mut sum)?;
        prepared = sum;
    }
    Ok(prepared)
}

/// Checks `e(-A, B) · e(alpha, beta) · e(L, gamma) · e(C, delta) == 1`.
fn pairing_check(g1: [&[u8]; 4], g2: [&[u8]; 4]) -> Result<bool, ProgramError> {
    let mut g1_points = [0u8; G1_POINT * 4];
    let mut g2_points = [0u8; G2_POINT * 4];
    for (slot, g1_point) in g1_points.chunks_exact_mut(G1_POINT).zip(g1) {
        slot.copy_from_slice(g1_point);
    }
    for (slot, g2_point) in g2_points.chunks_exact_mut(G2_POINT).zip(g2) {
        slot.copy_from_slice(g2_point);
    }

    let mut result = [0u8; PAIRING_RESULT];
    curve_pairing_map(BLS12_381_BE, 4, &g1_points, &g2_points, &mut result)?;
    Ok(result == PAIRING_TRUE)
}

fn is_identity(point: &[u8]) -> bool {
    point[0] & INFINITY_FLAG != 0 || point.iter().all(|&byte| byte == 0)
}

#[inline(always)]
fn curve_group_op(
    curve_id: u64,
    group_op: u64,
    left: &[u8],
    right: &[u8],
    output: &mut [u8],
) -> Result<(), ProgramError> {
    #[cfg(target_os = "solana")]
    {
        let code = unsafe {
            solana_define_syscall::definitions::sol_curve_group_op(
                curve_id,
                group_op,
                left.as_ptr(),
                right.as_ptr(),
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
        let _ = (curve_id, group_op, left, right, output);
        Err(Error::SyscallUnavailable.into())
    }
}

#[inline(always)]
fn curve_pairing_map(
    curve_id: u64,
    num_pairs: u64,
    g1_points: &[u8],
    g2_points: &[u8],
    output: &mut [u8],
) -> Result<(), ProgramError> {
    #[cfg(target_os = "solana")]
    {
        let code = unsafe {
            solana_define_syscall::definitions::sol_curve_pairing_map(
                curve_id,
                num_pairs,
                g1_points.as_ptr(),
                g2_points.as_ptr(),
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
        let _ = (curve_id, num_pairs, g1_points, g2_points, output);
        Err(Error::SyscallUnavailable.into())
    }
}
