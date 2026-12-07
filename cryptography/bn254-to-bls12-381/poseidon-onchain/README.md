# On-chain Poseidon: BN254 to BLS12-381

Stores a Poseidon commitment and checks a revealed value and salt against it, hashing on-chain. `before` runs on BN254 and `after` on BLS12-381. The diff shows the whole migration:

```sh
diff -r -x node_modules -x fixtures before/pinocchio after/pinocchio
```

When the program itself needs the hash, for example to check a commitment or update a Merkle root, the hash cannot move into a circuit. This example stores `committer ‖ Poseidon(value, salt)` in a 64-byte account with instruction 0, and instruction 1 recomputes the hash from a revealed `value ‖ salt` and compares. Both instructions take `[commitment, committer]` with the committer signing, so only the account that committed can reveal. Commit also requires the commitment account to sign.

In the program, the change is [`program/src/poseidon.rs`](./after/pinocchio/program/src/poseidon.rs): `MODULUS` becomes the BLS12-381 scalar field order, and `hash` keeps its signature but computes BLS12-381 Poseidon in program code instead of calling `sol_poseidon`, with the same parameters as the circuit in the [Poseidon](../poseidon) example. In `lib.rs` only the program id and the two syscall error variants change.

If no circuit needs to recompute the hash, use `sol_sha256` or `sol_keccak256` instead: about 117 CU for two inputs, against 1.24M for Poseidon in program code. Reveal costs 1,120 CU before and 1,238,837 CU after. Each hash costs about 1.24M CU, so request the 1.4M limit with `SetComputeUnitLimit`. A Merkle path costs that much per level. The field arithmetic in `poseidon.rs` is not audited or optimized for compute units. [`program/tests/vectors.rs`](./after/pinocchio/program/tests/vectors.rs) checks it against the arkworks Poseidon CRH and the reference test vector from the Poseidon authors.

A BLS12-381 Poseidon hash is a different value from the BN254 one, so commitments stored with `sol_poseidon` do not match the new program: recompute them from the original values, or commit again. The `after` `poseidon::hash` reduces inputs at or above the field order silently, where `sol_poseidon` rejects them, so code that reuses it keeps the range check from `reveal`.

The salt must be random, the hash does not include the committer so a commitment can be copied, and there is no instruction to close the account.

## Test

```sh
cd after/pinocchio
pnpm install
pnpm build-and-test
```

Syscall mapping and compute units: [overview](../README.md).
