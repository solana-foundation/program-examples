# BLS multisig: BN254 to BLS12-381

Verifies an aggregate BLS signature over one message from a list of public keys. `before` runs on BN254 and `after` on BLS12-381. The diff shows the whole migration:

```sh
diff -r -x node_modules -x fixtures before/pinocchio after/pinocchio
```

The program takes no accounts. Its instruction data is `aggregate_signature (G1) ‖ negated_message_hash (G1) ‖ pubkey (G2) * n`. It adds the public keys together and checks `e(signature, G2) · e(-H(m), aggregate_pubkey) == 1`.

Steps, in the order they appear in [`program/src/lib.rs`](./after/pinocchio/program/src/lib.rs):

1. **Point sizes.** `G1_POINT` goes from 64 to 96 bytes and `G2_POINT` from 128 to 192.
2. **G2 generator.** The constant moves from the EIP-197 encoding to the Zcash encoding. Both write big-endian coordinates with each Fp2 element as `c1 ‖ c0`; Zcash also uses flag bits in the first byte, such as `0x40` for the identity.
3. **Key aggregation.** G2 add (op 4, input `a ‖ b`) becomes `sol_curve_group_op(BLS12_381_G2_BE, GROUP_OP_ADD, a, b, out)`.
4. **Identity check.** The BN254 identity is all zeros. On BLS12-381 the identity has the `0x40` flag set in its first byte. Both versions reject an identity signature, message hash or aggregate key, because `e(O, Q) == 1` for every `Q`.
5. **Pairing.** Op 3 takes interleaved `G1 ‖ G2` pairs and returns 32 bytes. `sol_curve_pairing_map(BLS12_381_BE, 2, g1s, g2s, out)` takes the G1 and G2 points in two arrays and returns a 576-byte GT element, where 575 zero bytes followed by `0x01` means the check passed.
6. **Client.** Signers need new BLS12-381 keys. Hash messages with `bls12_381.shortSignatures.hash(message, 'BLS_SIG_BLS12381G1_XMD:SHA-256_SSWU_RO_POP_')` from `@noble/curves`. Points are uncompressed Zcash big-endian, the output of `toBytes(false)`.

One verify transaction fits 7 BN254 keys or 4 BLS12-381 keys. A program that stores G2 keys needs 192 bytes per key instead of 128. Programs free to change layout can put keys in G1 and signatures in G2 (ciphersuite `BLS_SIG_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_`): 96-byte keys, 7 per transaction instead of 4, as Alpenglow does.

## What the program does not check

- **The keys.** The caller passes the keys, so a real multisig stores its key set in an account that only an authority can change. Each key needs a proof of possession when it is registered, or one signer can pick a key that cancels the others and sign alone: a signature over the public key with its own tag, `BLS_POP_BLS12381G1_XMD:SHA-256_SSWU_RO_POP_` ([draft-irtf-cfrg-bls-signature, section 4.2.3](https://datatracker.ietf.org/doc/draft-irtf-cfrg-bls-signature/)). G2 add only checks that a point is on the curve, so the registry also validates each key, for example with `sol_curve_validate_point`, and rejects identity and duplicate keys.
- **The message.** The caller passes `-H(m)`. Recompute it from the real message, or hash to the curve in program code (there is no hash-to-curve syscall), and include a nonce or domain so an old signature cannot be replayed.

## Test

```sh
cd after/pinocchio
pnpm install
pnpm build-and-test
```

The BN254 tests use precomputed vectors, and the BLS12-381 tests sign with `@noble/curves` using fixed seeds. Syscall mapping and compute units: [overview](../README.md).
