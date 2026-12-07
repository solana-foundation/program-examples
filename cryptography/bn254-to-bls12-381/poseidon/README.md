# Poseidon: BN254 to BLS12-381

Verifies a Groth16 proof bound to the signer, whose address the `before` program hashes with Poseidon. `before` runs on BN254 and `after` on BLS12-381. The diff shows the whole migration:

```sh
diff -r -x node_modules -x fixtures before/pinocchio after/pinocchio
```

`sol_poseidon` hashes over the BN254 scalar field only, and there is no Poseidon syscall for the BLS12-381 scalar field. A program that hashes a value on-chain and passes the hash to a BN254 proof as a public input moves that hash into the circuit: the program passes the value itself, and the circuit hashes it.

Both versions are the Groth16 example plus a required signer: the instruction takes `[signer]` and the program appends public inputs derived from the signer's address after the ones in the instruction data. `address_halves` splits the address into two 32-byte big-endian scalars, each holding 16 of its bytes, since a full address can be larger than either scalar field.

| Version  | Public inputs the program appends          | Circuit                                                  |
| -------- | ------------------------------------------ | -------------------------------------------------------- |
| `before` | `sol_poseidon(Bn254X5, BigEndian, halves)` | takes the hash as a public input                         |
| `after`  | the two halves                             | takes the halves as public inputs and hashes them itself |

Steps 1 and 2 are in [`program/src/lib.rs`](./after/pinocchio/program/src/lib.rs):

1. **The hash move.** In `verify`, `poseidon(..., &address_halves(signer))` becomes `address_halves(signer)`, `DERIVED_INPUTS` goes from 1 to 2, and the `sol_poseidon` wrapper goes away.
2. **The curve swap.** Everything else is the [Groth16](../groth16) migration: point sizes, the scalar field order, `prepare_inputs` and the pairing.
3. **Circuit.** The circuit hashes the halves with a Poseidon gadget over the BLS12-381 scalar field and constrains a private `address_hash` to the result, standing in for wherever a real circuit uses the hash, such as a Merkle leaf. [`program/tests/vectors.rs`](./after/pinocchio/program/tests/vectors.rs) uses the arkworks gadget with width 3, x^5, 8 full and 57 partial rounds and constants from the Grain LFSR. These are the reference parameters from the Poseidon authors (`poseidonperm_x5_255_3`). Other libraries (HorizenLabs, Filecoin's neptune, circomlib) use different constants, so the off-chain hasher must use this set. The circuits are illustrative only.
4. **Off-chain hasher.** Anything that computes the same hash off-chain uses the same parameters and conventions. The arkworks Poseidon CRH does not pad its input, so `hash([7])` equals `hash([7, 0])`: use it with a fixed number of inputs. Its output is element 1 of the permutation state, where circomlib returns element 0.
5. **Stored hashes.** A BLS12-381 Poseidon hash is a different value from the BN254 one. Recompute stored `sol_poseidon` values, such as Merkle roots, with the circuit's hash.

To keep the binding, the program derives these public inputs from the signer and never reads them from the instruction data. The verifying key is compiled into the program as in the [Groth16](../groth16) example, and the replay caveat is the same.

## Test

```sh
cd after/pinocchio
pnpm install
pnpm build-and-test
```

Syscall mapping and compute units: [overview](../README.md).
