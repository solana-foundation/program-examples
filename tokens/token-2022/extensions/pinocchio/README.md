# Token-2022 extensions with Pinocchio

[Token-2022 extensions by framework](../README.md#find-your-example) · [Solana token extensions documentation](https://solana.com/developers/docs/tokens/extensions)

This program demonstrates nine ways to configure a mint or token account. Each row links to a complete instruction and its LiteSVM test. Start with **Non-transferable**, then compare it with **Multiple extensions** to see how to add a close authority to the same mint.

## Run locally

Copy the whole `pinocchio` directory if you want to run the example outside this repository. With Rust, the Solana CLI, Node.js and [pnpm 10](../../../../README.md#run-a-grouped-example) installed, run these commands from that directory.

```sh
pnpm install --frozen-lockfile
pnpm build-and-test
```

The build produces one program in `tests/fixtures`. Run `pnpm test` after changing only TypeScript, or run one test file against the built program with `pnpm exec mocha --import=tsx tests/transfer-fee.test.ts`.

## Choose an instruction

The [processor](./program/src/processor.rs) reads the first byte as a selector. Mint instructions take exactly two bytes, `[selector, decimals]`. Token account instructions take just `[selector]`. For example, `[4, 9]` creates a non-transferable mint with nine decimals.

| Selector | Instruction                                                                  | What to look for                                                 | Test                                          |
| -------- | ---------------------------------------------------------------------------- | ---------------------------------------------------------------- | --------------------------------------------- |
| 0        | [Default account state](./program/src/instructions/default_account_state.rs) | Start frozen and change the default to initialized.              | [Test](./tests/default-account-state.test.ts) |
| 1        | [Interest bearing](./program/src/instructions/interest_bearing.rs)           | Change the annual rate from 0% to 1%.                            | [Test](./tests/interest-bearing.test.ts)      |
| 2        | [Mint close authority](./program/src/instructions/mint_close_authority.rs)   | Assign a separate key that can close an empty mint.              | [Test](./tests/mint-close-authority.test.ts)  |
| 3        | [Multiple extensions](./program/src/instructions/multiple_extensions.rs)     | Combine close authority and non-transferability.                 | [Test](./tests/multiple-extensions.test.ts)   |
| 4        | [Non-transferable](./program/src/instructions/non_transferable.rs)           | Prevent transfers of the mint's tokens.                          | [Test](./tests/non-transferable.test.ts)      |
| 5        | [Permanent delegate](./program/src/instructions/permanent_delegate.rs)       | Grant a delegate transfer and burn rights across the mint.       | [Test](./tests/permanent-delegate.test.ts)    |
| 6        | [Transfer fee](./program/src/instructions/transfer_fee.rs)                   | Set a 1% fee and schedule a 10% fee, both capped at five tokens. | [Test](./tests/transfer-fee.test.ts)          |
| 7        | [Immutable owner](./program/src/instructions/immutable_owner.rs)             | Lock the owner before initializing a token account.              | [Test](./tests/immutable-owner.test.ts)       |
| 8        | [Memo transfer](./program/src/instructions/memo_transfer.rs)                 | Require a memo after initializing the destination account.       | [Test](./tests/memo-transfer.test.ts)         |

## Accounts and authorities

The [test helpers](./tests/helpers.ts) show how to build each instruction with Solana Kit. The new account and payer are writable signers. All other accounts are read-only unless they share a key with a signer.

- **Mint instructions (0–6)** take the new mint, mint authority, optional extra authority, payer, rent sysvar, System Program and Token-2022 program, in that order. Include the extra authority only for selectors 2 and 3 (close authority) or 5 (permanent delegate).
- **Immutable owner (7)** takes the new token account, existing mint, owner, payer, System Program and Token-2022 program.
- **Memo transfer (8)** takes the new token account, existing mint, payer, System Program and Token-2022 program. The payer owns the account and signs the enable instruction.

The [shared helpers](./program/src/utils.rs) use the System Program to fund a fresh, rent-exempt account owned by Token-2022. Each mint example initializes its extensions before initializing the mint. The mint authority also becomes the freeze authority. For selector 0, pass the payer as the mint authority so the payer can sign the update. For selectors 1 and 6, the payer controls the rate or fee respectively.

The program uses `pinocchio-token-2022` for typed cross-program invocations and account sizing. Version 0.4 lacks size entries for interest-bearing and transfer-fee configurations, so those instructions show the byte calculations directly.

## Migrating from the separate examples

Build and load `token_2022_extensions_pinocchio_program.so` and target its program address. Keep the previous account order and prepend the selector to the old instruction data. This changes the instruction format for all nine examples. The [dispatch test](./tests/processor.test.ts) covers unknown selectors and incorrect payload lengths.
