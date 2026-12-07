#![no_std]

use pinocchio::{error::ProgramError, nostd_panic_handler, AccountView, Address, ProgramResult};

pinocchio::address::declare_id!("GFyDg3B1y68wFvER71iazSTmC64pEmGsuaih6H3B7yMf");

#[cfg(not(feature = "no-entrypoint"))]
pinocchio::entrypoint!(process_instruction);

nostd_panic_handler!();

/// Uncompressed points: G1 is `x ‖ y`, 32 bytes each; G2 coordinates are pairs of field elements.
pub const G1_POINT: usize = 64;
pub const G2_POINT: usize = 128;

/// `sol_alt_bn128_group_op` op codes. Every op takes its inputs as one concatenated buffer.
const ALT_BN128_PAIRING_BE: u64 = 3;
const ALT_BN128_G2_ADD_BE: u64 = 4;
/// The pairing returns 32 bytes: 1 when the product of pairings is 1, otherwise 0.
const PAIRING_RESULT: usize = 32;
const PAIRING_TRUE: [u8; PAIRING_RESULT] = {
    let mut one = [0u8; PAIRING_RESULT];
    one[PAIRING_RESULT - 1] = 1;
    one
};

/// Big-endian, EIP-197 layout: x.c1 ‖ x.c0 ‖ y.c1 ‖ y.c0.
pub const G2_GENERATOR: [u8; G2_POINT] = [
    0x19, 0x8e, 0x93, 0x93, 0x92, 0x0d, 0x48, 0x3a, 0x72, 0x60, 0xbf, 0xb7, 0x31, 0xfb, 0x5d, 0x25, 0xf1, 0xaa, 0x49,
    0x33, 0x35, 0xa9, 0xe7, 0x12, 0x97, 0xe4, 0x85, 0xb7, 0xae, 0xf3, 0x12, 0xc2, 0x18, 0x00, 0xde, 0xef, 0x12, 0x1f,
    0x1e, 0x76, 0x42, 0x6a, 0x00, 0x66, 0x5e, 0x5c, 0x44, 0x79, 0x67, 0x43, 0x22, 0xd4, 0xf7, 0x5e, 0xda, 0xdd, 0x46,
    0xde, 0xbd, 0x5c, 0xd9, 0x92, 0xf6, 0xed, 0x09, 0x06, 0x89, 0xd0, 0x58, 0x5f, 0xf0, 0x75, 0xec, 0x9e, 0x99, 0xad,
    0x69, 0x0c, 0x33, 0x95, 0xbc, 0x4b, 0x31, 0x33, 0x70, 0xb3, 0x8e, 0xf3, 0x55, 0xac, 0xda, 0xdc, 0xd1, 0x22, 0x97,
    0x5b, 0x12, 0xc8, 0x5e, 0xa5, 0xdb, 0x8c, 0x6d, 0xeb, 0x4a, 0xab, 0x71, 0x80, 0x8d, 0xcb, 0x40, 0x8f, 0xe3, 0xd1,
    0xe7, 0x69, 0x0c, 0x43, 0xd3, 0x7b, 0x4c, 0xe6, 0xcc, 0x01, 0x66, 0xfa, 0x7d, 0xaa,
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
    let mut input = [0u8; G2_POINT * 2];
    for pubkey in rest.chunks_exact(G2_POINT) {
        input[..G2_POINT].copy_from_slice(&aggregate);
        input[G2_POINT..].copy_from_slice(pubkey);
        alt_bn128_group_op(ALT_BN128_G2_ADD_BE, &input, &mut aggregate)?;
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
    // BN254 takes interleaved pairs: `G1 ‖ G2 ‖ G1 ‖ G2`.
    let mut input = [0u8; (G1_POINT + G2_POINT) * 2];
    let (first, second) = input.split_at_mut(G1_POINT + G2_POINT);
    first[..G1_POINT].copy_from_slice(signature);
    first[G1_POINT..].copy_from_slice(&G2_GENERATOR);
    second[..G1_POINT].copy_from_slice(negated_message_hash);
    second[G1_POINT..].copy_from_slice(aggregate_pubkey);

    let mut result = [0u8; PAIRING_RESULT];
    alt_bn128_group_op(ALT_BN128_PAIRING_BE, &input, &mut result)?;
    Ok(result == PAIRING_TRUE)
}

/// BN254 encodes the identity (point at infinity) as all zeros.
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
