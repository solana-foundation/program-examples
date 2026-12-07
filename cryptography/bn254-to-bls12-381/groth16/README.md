# Groth16: BN254 to BLS12-381

Verifies a Groth16 proof against a verifying key compiled into the program. `before` runs on BN254 and `after` on BLS12-381. The diff shows the whole migration:

```sh
diff -r -x node_modules -x fixtures before/pinocchio after/pinocchio
```

The verifying key is the constant `VERIFYING_KEY` in [`program/src/verifying_key.rs`](./after/pinocchio/program/src/verifying_key.rs), laid out as `alpha (G1) ‖ beta (G2) ‖ gamma (G2) ‖ delta (G2) ‖ ic[0..=n] (G1)`. The instruction takes no accounts, and its data is `0 ‖ -A (G1) ‖ B (G2) ‖ C (G1) ‖ public_inputs[n]`, where `0` is the discriminator byte. Both versions follow the `groth16-solana` convention: the key is kept as the setup produced it, the client negates `A`, and the program checks `e(-A, B) · e(alpha, beta) · e(L, gamma) · e(C, delta) == 1`.

Steps, in the order a migration makes them:

1. **Circuit and setup.** A Groth16 proving key and verifying key belong to one curve. Compile the circuit for the BLS12-381 scalar field, run a new trusted setup, and have provers use the new proving key. With circom and snarkjs, compile with `circom --prime bls12381` and start the powers of tau with `snarkjs powersoftau new bls12-381`; `snarkjs groth16 setup` then works as before. circomlib templates that assume the BN254 field must be ported to the BLS12-381 modulus first: `AliasCheck`, `Num2Bits_strict`, `CompConstant` and `Sign` hardcode 254 bits, and circomlib's Poseidon constants are generated for BN254. With gnark, proofs from circuits that use `api.Commit` (which gnark's range checks use internally) need a verifier that also checks the commitment; this example does not. The setup in this example comes from a seeded RNG and is for tests only. `cargo test --manifest-path=./program/Cargo.toml` regenerates `verifying_key.rs` from the setup with `UPDATE_VECTORS=1`; redeploy the program with the new key.
2. **Point sizes.** The proof goes from 256 to 384 bytes. With 2 public inputs the verifying key goes from 640 to 960 bytes, and each extra input adds 96 bytes instead of 64.
3. **Scalar field.** Public inputs stay 32-byte big-endian scalars, but they are checked against the BLS12-381 scalar field order instead of the BN254 one.
4. **Preparing the inputs.** G1 mul (op 2, input `point ‖ scalar`) becomes `sol_curve_group_op(BLS12_381_G1_BE, GROUP_OP_MUL, scalar, point, out)`, with the scalar first. G1 add (op 0) becomes `GROUP_OP_ADD`.
5. **Pairing.** Four interleaved pairs (768 bytes) become a 384-byte G1 array and a 768-byte G2 array for `sol_curve_pairing_map(BLS12_381_BE, 4, g1s, g2s, out)`, with the same 576-byte result as the [BLS multisig](../bls-multisig) pairing.
6. **Client encoding.** BLS12-381 points use the Zcash uncompressed big-endian layout, with each Fp2 coordinate written `c1 ‖ c0`. [`program/tests/vectors.rs`](./after/pinocchio/program/tests/vectors.rs) shows the arkworks serialization on each curve.

Steps 3 to 5 are in [`program/src/lib.rs`](./after/pinocchio/program/src/lib.rs).

The BLS12-381 pairing syscall checks curve and subgroup membership, so the proof points need no separate validation.

Compiling the key in means one program per circuit, and no caller can pass a different key. Reading the key from an account instead needs an authority-gated instruction to write it and a check that the account is the expected one. The key length also fixes the number of public inputs: an instruction with more or fewer than `ic` expects is rejected.

Neither version prevents replay: there is no nonce or nullifier. Groth16 proofs can be re-randomized into different bytes for the same statement, so the proof bytes cannot serve as a nullifier either.

## Test

```sh
cd after/pinocchio
pnpm install
pnpm build-and-test
```

Syscall mapping and compute units: [overview](../README.md).
