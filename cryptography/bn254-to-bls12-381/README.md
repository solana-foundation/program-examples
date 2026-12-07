# Migrating from BN254 to BLS12-381

Each example here is one program written twice: `before` runs on BN254 with the `sol_alt_bn128_group_op` syscall, and `after` runs on BLS12-381 with `sol_curve_group_op` and `sol_curve_pairing_map`. The versions differ only where the migration does, so a diff shows every change:

```sh
diff -r -x node_modules -x fixtures bls-multisig/before/pinocchio bls-multisig/after/pinocchio
diff -r -x node_modules -x fixtures groth16/before/pinocchio groth16/after/pinocchio
diff -r -x node_modules -x fixtures poseidon/before/pinocchio poseidon/after/pinocchio
diff -r -x node_modules -x fixtures poseidon-onchain/before/pinocchio poseidon-onchain/after/pinocchio
```

| Example                                | Use it if your program                                                 | What it does                                                                      |
| -------------------------------------- | ---------------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| [bls-multisig](./bls-multisig)         | adds G2 keys and checks a pairing to verify BLS signatures             | Verifies an aggregate BLS signature against public keys passed in the instruction |
| [groth16](./groth16)                   | verifies Groth16 proofs, for example with `groth16-solana`             | Verifies a Groth16 proof against a verifying key compiled into the program        |
| [poseidon](./poseidon)                 | passes a `sol_poseidon` hash to a proof as a public input              | Verifies a Groth16 proof bound to the signer; the hash moves into the circuit     |
| [poseidon-onchain](./poseidon-onchain) | stores or compares a `sol_poseidon` hash, such as a commitment or root | Checks a revealed value and salt against a stored Poseidon commitment             |

The BLS12-381 syscalls ([SIMD-0388](https://github.com/solana-foundation/solana-improvement-documents/blob/main/proposals/0388-bls12-381-syscalls.md)) are active on mainnet-beta, testnet and devnet. A program-side crate, [`solana-bls12-381`](https://github.com/anza-xyz/solana-sdk/tree/master/bls12-381), is in the Solana SDK but not yet published to crates.io. Until it is, these examples call the syscalls directly, from `solana_define_syscall::definitions` with the big-endian curve ids from `solana_define_syscall::curve_constants`; switch to the crate once it is released.

## Syscall mapping

| BN254 (`sol_alt_bn128_group_op`)                         | BLS12-381                                                                                         |
| -------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| G1 add, op 0: `a ‖ b`                                    | `sol_curve_group_op(BLS12_381_G1_BE, GROUP_OP_ADD, a, b)`                                         |
| G1 mul, op 2: `point ‖ scalar`                           | `sol_curve_group_op(BLS12_381_G1_BE, GROUP_OP_MUL, scalar, point)`: scalar goes first             |
| G2 add, op 4: `a ‖ b`                                    | `sol_curve_group_op(BLS12_381_G2_BE, GROUP_OP_ADD, a, b)`                                         |
| G2 mul, op 6: `point ‖ scalar`                           | `sol_curve_group_op(BLS12_381_G2_BE, GROUP_OP_MUL, scalar, point)`: scalar goes first             |
| Pairing, op 3: `(g1 ‖ g2) * n`, 32-byte result, 1 = true | `sol_curve_pairing_map(BLS12_381_BE, n, g1s, g2s)`: separate arrays, at most 8 pairs, 576-byte GT |
| `sol_alt_bn128_compression` decompress                   | `sol_curve_decompress(BLS12_381_G1_BE or BLS12_381_G2_BE)`                                        |
| none                                                     | `sol_curve_validate_point`: field, curve and subgroup check                                       |

Point addition and subtraction check that the inputs are on the curve but not that they are in the prime-order subgroup. Multiplication, pairing and decompression do check the subgroup.

## Compute units

Measured in LiteSVM with the tests in each folder:

| Program                  | BN254  | BLS12-381 |
| ------------------------ | ------ | --------- |
| BLS multisig, 3 signers  | 50,408 | 39,248    |
| Groth16, 2 public inputs | 82,390 | 74,523    |
| Poseidon, bound proof    | 87,607 | 84,323    |
| On-chain Poseidon reveal | 1,120  | 1,238,837 |

Each extra signer adds one G2 addition. Each extra public input adds one G1 multiplication and one G1 addition. The Poseidon programs verify a Groth16 proof with 3 public inputs on BN254 (2 plus the hash) and 4 on BLS12-381 (2 plus the halves), and the BN254 one also calls `sol_poseidon`.

## Test

Each folder is a standalone example:

```sh
cd groth16/after/pinocchio
pnpm install
pnpm build-and-test
```

Learn more: [SIMD-0388, the BLS12-381 syscalls](https://github.com/solana-foundation/solana-improvement-documents/blob/main/proposals/0388-bls12-381-syscalls.md) · [Groth16 paper](https://eprint.iacr.org/2016/260)
