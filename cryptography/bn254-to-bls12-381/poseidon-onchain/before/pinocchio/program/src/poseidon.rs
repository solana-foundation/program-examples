use pinocchio::error::ProgramError;

/// The BN254 scalar field order, big-endian.
pub const MODULUS: [u8; 32] = [
    0x30, 0x64, 0x4e, 0x72, 0xe1, 0x31, 0xa0, 0x29, 0xb8, 0x50, 0x45, 0xb6, 0x81, 0x81, 0x58, 0x5d, 0x28, 0x33, 0xe8,
    0x48, 0x79, 0xb9, 0x70, 0x91, 0x43, 0xe1, 0xf5, 0x93, 0xf0, 0x00, 0x00, 0x01,
];

/// Poseidon over the BN254 scalar field with the circom parameters, through `sol_poseidon`, which only
/// supports BN254 (`Bn254X5`, parameter 0).
/// Inputs and output are 32-byte big-endian scalars.
pub fn hash(inputs: &[[u8; 32]; 2]) -> Result<[u8; 32], ProgramError> {
    #[cfg(target_os = "solana")]
    {
        const POSEIDON_BN254_X5: u64 = 0;
        const POSEIDON_BIG_ENDIAN: u64 = 0;
        let vals = [inputs[0].as_slice(), inputs[1].as_slice()];
        let mut hash = [0u8; 32];
        let code = unsafe {
            solana_define_syscall::definitions::sol_poseidon(
                POSEIDON_BN254_X5,
                POSEIDON_BIG_ENDIAN,
                vals.as_ptr() as *const u8,
                vals.len() as u64,
                hash.as_mut_ptr(),
            )
        };
        match code {
            0 => Ok(hash),
            _ => Err(crate::Error::SyscallFailed.into()),
        }
    }
    #[cfg(not(target_os = "solana"))]
    {
        let _ = inputs;
        Err(crate::Error::SyscallUnavailable.into())
    }
}
