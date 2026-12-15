# Token-2022 extensions in native Rust

[Token-2022 extensions by framework](../README.md#find-your-example)

Run the five examples from this directory with Rust, the Solana CLI, Node.js and [pnpm 10](../../../../README.md#run-a-grouped-example) installed. Keep the repository checkout intact because this program inherits Rust dependencies from the [root Cargo workspace](../../../../Cargo.toml).

```sh
pnpm install --frozen-lockfile
pnpm build-and-test
```

The [program](program/src/lib.rs) uses one list of extensions to calculate the mint size and initialize each extension before initializing the mint. The [test helper](tests/helpers.ts) constructs the instruction and decodes the resulting mint.

## Migration

Each former project now uses `token_2022_extensions_native_program.so`. Send two bytes, the example selector followed by the original decimals byte. The selector numbers match the corresponding Pinocchio examples. Pass the writable mint signer, mint and freeze authority, optional close authority (only for selectors 2 and 3), writable payer signer, Rent sysvar, System Program and Token-2022 program in that order.

## Default account state

[Selector 0](tests/default-account-state.test.ts) sets the default to frozen, then changes it to initialized. The freeze authority signs the update. A frozen account cannot transfer tokens until thawed.

## Mint close authority

[Selector 2](tests/mint-close-authority.test.ts) records the supplied close authority. Token-2022 permits this authority to close a mint when its supply is zero.

## Multiple extensions

[Selector 3](tests/multiple-extensions.test.ts) combines close authority and non-transferability on one mint. The test checks both extensions and the combined size.

## Non-transferable

[Selector 4](tests/non-transferable.test.ts) creates a mint whose tokens cannot be transferred.

## Transfer fee

[Selector 6](tests/transfer-fee.test.ts) sets a 1% fee and schedules a 10% fee. Both cap the charge at five whole tokens. The payer controls fee updates and withdrawals. The [validation test](tests/validation.test.ts) checks that the cap fits in a u64.
