# Account lifecycle in native Rust

[Account lifecycle by framework](../README.md#find-your-example)

Follow a user's profile from creation through reallocation and closure.

Run these commands from this directory with Rust, the Solana CLI, Node.js and [pnpm 10](../../../README.md#run-a-grouped-example) installed. Keep the repository checkout intact because this program inherits Rust dependencies from the [root Cargo workspace](../../../Cargo.toml).

```sh
pnpm install --frozen-lockfile
pnpm build-and-test
```

The [program](program/src/lib.rs) expects the writable profile PDA, writable user signer and read-only System Program. Derive the PDA from `[b"profile", user_public_key]` and the program ID. A separate fee payer in the [test helper](tests/helpers.ts) makes the user's rent payments and refunds easy to measure.

## Account data

Send `Create` (0) with a name, house number (u8), street and city. Use fictional data because the records are public. The user funds any rent shortfall, then the program signs for the PDA to allocate it and assign ownership.

[Profile layouts](program/src/state.rs) use a Borsh enum. The first byte identifies the layout. Each string starts with a little-endian u32 byte count followed by UTF-8 bytes. The [account data tests](tests/account-data.test.ts) read the address back and check the signer requirement.

## Realloc

The [realloc tests](tests/realloc.test.ts) follow both layout changes in order.

1. `ReallocAddress` (1) preserves the address and adds a state and ZIP code (u32). The profile layout changes from 0 to 1.
2. `ReallocWork` (2) replaces the extended address with a name, position, company and years employed (u8). The profile layout becomes 2.

The serialized length determines whether the account grows or shrinks. The example uses a shorter work record. Growth charges only the rent shortfall. Shrinking refunds the balance above the new minimum.

## Close account

Send `Close` (3) without a payload. The program refunds the full balance to the user, resizes the profile to zero and returns ownership to the System Program. The [closure tests](tests/close-account.test.ts) recreate the PDA after closing each layout.

## Migration

The former account-data, realloc and close-account projects now build `account_lifecycle_native_program.so`. Use a fresh profile PDA and the instruction tags above. The old keypair accounts and user PDAs use different addresses and layouts. Manage them through their original programs.
