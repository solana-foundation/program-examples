# Account lifecycle with Pinocchio

[Account lifecycle by framework](../README.md#find-your-example)

Follow one profile from creation through updates, resizing and closure. Run these commands from this directory with Rust, the Solana CLI, Node.js and [pnpm 10](../../../README.md#run-a-grouped-example) installed.

```sh
pnpm install --frozen-lockfile
pnpm build-and-test
```

The [entrypoint](./program/src/lib.rs) expects three accounts in order. Pass the writable profile PDA, the writable user signer and the read-only System Program. Derive the PDA from `[b"profile", user_public_key]` and this program's ID. The program checks the signer and canonical address on every call and requires program ownership for changes to existing profiles. The [test helpers](./tests/helpers.ts) show the equivalent Solana Kit code.

Each instruction starts with a one-byte selector. The program checks exact payload lengths. The examples use zero-padded UTF-8 fields and little-endian integers. Use fictional data because on-chain records are public.

## Account data

- [Create](./program/src/instructions/create.rs) with selector `0`. Supply a name (16 bytes), house number (1), street (16) and city (16). The program signs for the PDA and the user funds the rent shortfall for 49 bytes.
- [Update](./program/src/instructions/update.rs) with selector `1` and the same fields. This also works after growth and preserves the region.

[Read the data and authorization tests](./tests/account-data.test.ts)

## Realloc

The [resize instructions](./program/src/instructions/reallocate.rs) use distinct lengths to identify the current layout. A production schema that can have multiple records of the same size would need an explicit type tag.

- **Grow** with selector `2`, a state (8 bytes) and ZIP code (4). The user funds any additional rent needed for 61 bytes. The original address stays intact.
- **Shrink** with selector `3` after growth. Replace the entire record with a name (8 bytes), position (8), company (8) and years employed (1). The program returns the balance above the 25-byte rent minimum to the signer. Close this work record before creating another address.

[Read the reallocation tests](./tests/realloc.test.ts)

## Close account

[Close](./program/src/instructions/close.rs) with selector `4` and no payload. The program returns all lamports to the signer and clears the PDA's owner and length. The runtime removes the empty account. The same user can create it again.

[Read the closure tests](./tests/close-account.test.ts)

## Migrating from the separate examples

The former Pinocchio account-data, realloc and close-account projects now build one `account_lifecycle_pinocchio_program.so`. Use a fresh profile PDA under the new program ID and the selectors above. The old keypair accounts and user PDAs have different layouts. Existing funds must be managed through the original programs. Closure now refunds the entire balance, including the rent previously left on a zero-length account.
