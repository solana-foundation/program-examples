#![no_std]

use pinocchio::{error::ProgramError, nostd_panic_handler, AccountView, Address, ProgramResult};
use verifying_key::VERIFYING_KEY;

mod verifying_key;

pinocchio::address::declare_id!("E1nGrGJrhioBDU3Xu7gRMbeNukc9oLAx7qn4cPzh1hsh");

#[cfg(not(feature = "no-entrypoint"))]
pinocchio::entrypoint!(process_instruction);

nostd_panic_handler!();

/// Uncompressed points: G1 is `x ‖ y`, 32 bytes each; G2 coordinates are pairs of field elements.
pub const G1_POINT: usize = 64;
pub const G2_POINT: usize = 128;
pub const SCALAR: usize = 32;
pub const PROOF: usize = G1_POINT + G2_POINT + G1_POINT;
pub const DERIVED_INPUTS: usize = 1;

/// `sol_alt_bn128_group_op` op codes. Every op takes its inputs as one concatenated buffer.
const ALT_BN128_G1_ADD_BE: u64 = 0;
const ALT_BN128_G1_MUL_BE: u64 = 2;
const ALT_BN128_PAIRING_BE: u64 = 3;
/// The pairing returns 32 bytes: 1 when the product of pairings is 1, otherwise 0.
const PAIRING_RESULT: usize = 32;
const POSEIDON_BN254_X5: u64 = 0;
const POSEIDON_BIG_ENDIAN: u64 = 0;
const PAIRING_TRUE: [u8; PAIRING_RESULT] = {
    let mut one = [0u8; PAIRING_RESULT];
    one[PAIRING_RESULT - 1] = 1;
    one
};
/// `r`, the order of the BN254 scalar field. Public inputs are integers mod `r`.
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
}

impl From<Error> for ProgramError {
    fn from(e: Error) -> Self {
        ProgramError::Custom(e as u32)
    }
}

pub fn process_instruction(
    _program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    let (discriminator, input) = instruction_data.split_first().ok_or(ProgramError::InvalidInstructionData)?;
    let [signer, ..] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    // The proof is bound to this address, so only its holder can submit it.
    if !signer.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    match discriminator {
        0 => verify(signer.address(), input),
        _ => Err(ProgramError::InvalidInstructionData),
    }
}

/// Checks a proof against the verifying key compiled into the program, bound to the signer.
/// Accounts: `[signer]`.
/// Input: `-A (G1) ‖ B (G2) ‖ C (G1) ‖ public_inputs[n] (32-byte big-endian scalars)`.
/// The program appends one public input derived from the signer, never read from `input`:
/// `poseidon(address_halves(signer))`, the BN254 Poseidon hash of the signer's address.
fn verify(signer: &Address, input: &[u8]) -> ProgramResult {
    let (proof, public_inputs) = input.split_at_checked(PROOF).ok_or(Error::InvalidInputLength)?;
    if !public_inputs.len().is_multiple_of(SCALAR) {
        return Err(Error::InvalidInputLength.into());
    }

    let (alpha, rest) = VERIFYING_KEY.split_at(G1_POINT);
    let (g2_points, ic) = rest.split_at(G2_POINT * 3);
    // One IC point per public input, plus ic[0]: the key fixes how many public inputs a proof has.
    if ic.len() != G1_POINT * (public_inputs.len() / SCALAR + DERIVED_INPUTS + 1) {
        return Err(Error::InvalidInputLength.into());
    }
    let (beta, rest) = g2_points.split_at(G2_POINT);
    let (gamma, delta) = rest.split_at(G2_POINT);

    // The hash move: the program hashes the address with `sol_poseidon`, which only supports BN254.
    let address_hash = poseidon(POSEIDON_BN254_X5, POSEIDON_BIG_ENDIAN, &address_halves(signer))?;
    let derived = [address_hash.as_slice()];
    let prepared = prepare_inputs(public_inputs.chunks_exact(SCALAR).chain(derived), ic)?;
    let (negated_a, rest) = proof.split_at(G1_POINT);
    let (b, c) = rest.split_at(G2_POINT);
    if !pairing_check([negated_a, alpha, &prepared, c], [b, beta, gamma, delta])? {
        return Err(Error::ProofVerificationFailed.into());
    }
    Ok(())
}

/// Splits an address into two 32-byte big-endian scalars, each holding 16 of its bytes in order.
/// A full address can be larger than the scalar field, so it does not fit in one public input.
fn address_halves(address: &Address) -> [[u8; SCALAR]; 2] {
    let mut halves = [[0u8; SCALAR]; 2];
    for (half, bytes) in halves.iter_mut().zip(address.as_array().chunks_exact(SCALAR / 2)) {
        half[SCALAR / 2..].copy_from_slice(bytes);
    }
    halves
}

/// Computes `L = ic[0] + Σ public_inputs[i] · ic[i + 1]`, which folds the public inputs into one
/// point so the pairing check binds the proof to them.
fn prepare_inputs<'a>(
    public_inputs: impl Iterator<Item = &'a [u8]>,
    ic: &[u8],
) -> Result<[u8; G1_POINT], ProgramError> {
    let (first, rest) = ic.split_first_chunk::<G1_POINT>().ok_or(Error::InvalidInputLength)?;
    let mut prepared = *first;
    let mut mul_input = [0u8; G1_POINT + SCALAR];
    let mut add_input = [0u8; G1_POINT * 2];
    for (scalar, point) in public_inputs.zip(rest.chunks_exact(G1_POINT)) {
        // `s` and `s + r` give the same point, so without this check one proof would verify for two
        // different public inputs.
        if scalar >= &SCALAR_FIELD_MODULUS[..] {
            return Err(Error::PublicInputNotCanonical.into());
        }
        // BN254 mul (op 2) takes `point ‖ scalar` in one buffer.
        mul_input[..G1_POINT].copy_from_slice(point);
        mul_input[G1_POINT..].copy_from_slice(scalar);
        alt_bn128_group_op(ALT_BN128_G1_MUL_BE, &mul_input, &mut add_input[G1_POINT..])?;
        add_input[..G1_POINT].copy_from_slice(&prepared);
        alt_bn128_group_op(ALT_BN128_G1_ADD_BE, &add_input, &mut prepared)?;
    }
    Ok(prepared)
}

/// Checks `e(-A, B) · e(alpha, beta) · e(L, gamma) · e(C, delta) == 1`, the Groth16 equation
/// `e(A, B) == e(alpha, beta) · e(L, gamma) · e(C, delta)` with every term on one side. The client
/// negates `A` so one pairing call checks it as a product.
fn pairing_check(g1: [&[u8]; 4], g2: [&[u8]; 4]) -> Result<bool, ProgramError> {
    // BN254 takes interleaved pairs: `G1 ‖ G2`, four times.
    let mut input = [0u8; (G1_POINT + G2_POINT) * 4];
    for ((pair, g1_point), g2_point) in input.chunks_exact_mut(G1_POINT + G2_POINT).zip(g1).zip(g2) {
        pair[..G1_POINT].copy_from_slice(g1_point);
        pair[G1_POINT..].copy_from_slice(g2_point);
    }

    let mut result = [0u8; PAIRING_RESULT];
    alt_bn128_group_op(ALT_BN128_PAIRING_BE, &input, &mut result)?;
    Ok(result == PAIRING_TRUE)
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

#[inline(always)]
fn poseidon(parameters: u64, endianness: u64, inputs: &[[u8; SCALAR]; 2]) -> Result<[u8; SCALAR], ProgramError> {
    #[cfg(target_os = "solana")]
    {
        let vals = [inputs[0].as_slice(), inputs[1].as_slice()];
        let mut hash = [0u8; SCALAR];
        let code = unsafe {
            solana_define_syscall::definitions::sol_poseidon(
                parameters,
                endianness,
                vals.as_ptr() as *const u8,
                vals.len() as u64,
                hash.as_mut_ptr(),
            )
        };
        match code {
            0 => Ok(hash),
            _ => Err(Error::SyscallFailed.into()),
        }
    }
    #[cfg(not(target_os = "solana"))]
    {
        let _ = (parameters, endianness, inputs);
        Err(Error::SyscallUnavailable.into())
    }
}
