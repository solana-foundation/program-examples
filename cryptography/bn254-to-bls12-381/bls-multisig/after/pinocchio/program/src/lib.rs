#![no_std]

use pinocchio::{error::ProgramError, nostd_panic_handler, AccountView, Address, ProgramResult};
use solana_define_syscall::curve_constants::{BLS12_381_BE, BLS12_381_G2_BE, GROUP_OP_ADD};

pinocchio::address::declare_id!("9xNiVSD8WFUqbMjDcMLq7gFa4X1K9j5Cn9qsD2VY4ukP");

#[cfg(not(feature = "no-entrypoint"))]
pinocchio::entrypoint!(process_instruction);

nostd_panic_handler!();

/// Uncompressed points: G1 is `x ‖ y`, 48 bytes each (32 on BN254); G2 coordinates are pairs of field elements.
pub const G1_POINT: usize = 96;
pub const G2_POINT: usize = 192;

/// The Zcash encoding marks the identity with this bit in the first byte. BN254 uses all zeros instead.
const INFINITY_FLAG: u8 = 0x40;
/// The pairing returns the full 576-byte GT element instead of BN254's 32-byte flag: the product
/// of pairings is 1 when the result is 575 zero bytes followed by `0x01`.
const PAIRING_RESULT: usize = 576;
const PAIRING_TRUE: [u8; PAIRING_RESULT] = {
    let mut one = [0u8; PAIRING_RESULT];
    one[PAIRING_RESULT - 1] = 1;
    one
};

/// Big-endian, Zcash uncompressed layout: x.c1 ‖ x.c0 ‖ y.c1 ‖ y.c0.
pub const G2_GENERATOR: [u8; G2_POINT] = [
    0x13, 0xe0, 0x2b, 0x60, 0x52, 0x71, 0x9f, 0x60, 0x7d, 0xac, 0xd3, 0xa0, 0x88, 0x27, 0x4f, 0x65, 0x59, 0x6b, 0xd0,
    0xd0, 0x99, 0x20, 0xb6, 0x1a, 0xb5, 0xda, 0x61, 0xbb, 0xdc, 0x7f, 0x50, 0x49, 0x33, 0x4c, 0xf1, 0x12, 0x13, 0x94,
    0x5d, 0x57, 0xe5, 0xac, 0x7d, 0x05, 0x5d, 0x04, 0x2b, 0x7e, 0x02, 0x4a, 0xa2, 0xb2, 0xf0, 0x8f, 0x0a, 0x91, 0x26,
    0x08, 0x05, 0x27, 0x2d, 0xc5, 0x10, 0x51, 0xc6, 0xe4, 0x7a, 0xd4, 0xfa, 0x40, 0x3b, 0x02, 0xb4, 0x51, 0x0b, 0x64,
    0x7a, 0xe3, 0xd1, 0x77, 0x0b, 0xac, 0x03, 0x26, 0xa8, 0x05, 0xbb, 0xef, 0xd4, 0x80, 0x56, 0xc8, 0xc1, 0x21, 0xbd,
    0xb8, 0x06, 0x06, 0xc4, 0xa0, 0x2e, 0xa7, 0x34, 0xcc, 0x32, 0xac, 0xd2, 0xb0, 0x2b, 0xc2, 0x8b, 0x99, 0xcb, 0x3e,
    0x28, 0x7e, 0x85, 0xa7, 0x63, 0xaf, 0x26, 0x74, 0x92, 0xab, 0x57, 0x2e, 0x99, 0xab, 0x3f, 0x37, 0x0d, 0x27, 0x5c,
    0xec, 0x1d, 0xa1, 0xaa, 0xa9, 0x07, 0x5f, 0xf0, 0x5f, 0x79, 0xbe, 0x0c, 0xe5, 0xd5, 0x27, 0x72, 0x7d, 0x6e, 0x11,
    0x8c, 0xc9, 0xcd, 0xc6, 0xda, 0x2e, 0x35, 0x1a, 0xad, 0xfd, 0x9b, 0xaa, 0x8c, 0xbd, 0xd3, 0xa7, 0x6d, 0x42, 0x9a,
    0x69, 0x51, 0x60, 0xd1, 0x2c, 0x92, 0x3a, 0xc9, 0xcc, 0x3b, 0xac, 0xa2, 0x89, 0xe1, 0x93, 0x54, 0x86, 0x08, 0xb8,
    0x28, 0x01,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Error {
    InvalidInputLength,
    SyscallFailed,
    SyscallUnavailable,
    AggregateVerifyFailed,
    IdentityPoint,
}

impl From<Error> for ProgramError {
    fn from(e: Error) -> Self {
        ProgramError::Custom(e as u32)
    }
}

/// Checks an aggregate signature over one message from every listed key:
/// `aggregate_signature (G1) ‖ negated_message_hash (G1) ‖ pubkey (G2) * n`, with `n >= 1`.
pub fn process_instruction(_program_id: &Address, _accounts: &mut [AccountView], input: &[u8]) -> ProgramResult {
    let (signature, rest) = input.split_first_chunk::<G1_POINT>().ok_or(Error::InvalidInputLength)?;
    let (negated_message_hash, pubkeys) = rest.split_first_chunk::<G1_POINT>().ok_or(Error::InvalidInputLength)?;
    if pubkeys.is_empty() || !pubkeys.len().is_multiple_of(G2_POINT) {
        return Err(Error::InvalidInputLength.into());
    }

    let aggregate_pubkey = aggregate_pubkeys(pubkeys)?;
    // e(O, Q) == 1 for every Q, so an identity input passes without anyone signing.
    // Keys that cancel out (pk and -pk) also sum to the identity, so check the aggregate too.
    if is_identity(signature) || is_identity(negated_message_hash) || is_identity(&aggregate_pubkey) {
        return Err(Error::IdentityPoint.into());
    }
    if !pairing_check(signature, negated_message_hash, &aggregate_pubkey)? {
        return Err(Error::AggregateVerifyFailed.into());
    }
    Ok(())
}

/// Sums the keys: the aggregate signature verifies against the sum of the keys that signed.
fn aggregate_pubkeys(pubkeys: &[u8]) -> Result<[u8; G2_POINT], ProgramError> {
    let (first, rest) = pubkeys.split_first_chunk::<G2_POINT>().ok_or(Error::InvalidInputLength)?;
    let mut aggregate = *first;
    let mut sum = [0u8; G2_POINT];
    for pubkey in rest.chunks_exact(G2_POINT) {
        curve_group_op(BLS12_381_G2_BE, GROUP_OP_ADD, &aggregate, pubkey, &mut sum)?;
        aggregate = sum;
    }
    Ok(aggregate)
}

/// Checks `e(signature, G2) · e(-H(m), aggregate_pubkey) == 1`, which is the same as
/// `e(signature, G2) == e(H(m), aggregate_pubkey)`: each signer signed `H(m)` with the secret
/// behind its key. The client negates `H(m)` so one pairing call checks both sides as a product.
fn pairing_check(
    signature: &[u8; G1_POINT],
    negated_message_hash: &[u8; G1_POINT],
    aggregate_pubkey: &[u8; G2_POINT],
) -> Result<bool, ProgramError> {
    // BLS12-381 takes all G1 points in one array and all G2 points in another, in matching order,
    // instead of BN254's interleaved pairs.
    let mut g1_points = [0u8; G1_POINT * 2];
    g1_points[..G1_POINT].copy_from_slice(signature);
    g1_points[G1_POINT..].copy_from_slice(negated_message_hash);

    let mut g2_points = [0u8; G2_POINT * 2];
    g2_points[..G2_POINT].copy_from_slice(&G2_GENERATOR);
    g2_points[G2_POINT..].copy_from_slice(aggregate_pubkey);

    let mut result = [0u8; PAIRING_RESULT];
    curve_pairing_map(BLS12_381_BE, 2, &g1_points, &g2_points, &mut result)?;
    Ok(result == PAIRING_TRUE)
}

/// The identity has the `0x40` flag set. All zeros is not a valid BLS12-381 point, but rejecting it
/// here returns the same error as the BN254 version.
fn is_identity(point: &[u8]) -> bool {
    point[0] & INFINITY_FLAG != 0 || point.iter().all(|&byte| byte == 0)
}

/// BLS12-381 passes the two inputs as separate pointers instead of BN254's one concatenated buffer.
/// Addition checks that points are on the curve, not that they are in the prime-order subgroup; the
/// pairing does that check.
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
