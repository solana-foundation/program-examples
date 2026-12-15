# Token-2022 extensions in Anchor

[Token-2022 extensions by framework](../README.md#find-your-example)

Each example starts with its own mint or token account. The [program](programs/token-extensions/src/lib.rs) exposes a separate initializer for each extension. The [shared accounts](programs/token-extensions/src/instructions/common.rs) calculate rent and space from the extension type. Each handler shows when to initialize the extension relative to the base mint or account.

Run from this directory with the toolchain in `Anchor.toml`.

```sh
anchor build --ignore-keys
anchor test --skip-build --skip-local-validator --skip-deploy
# Or run just the transfer fee example after building
cargo test --test transfer_fee
```

## Migration

The former standalone programs now use one program ID. Regenerate clients from `target/idl/token_extensions.json` and derive PDAs with the new ID.

## Default account state

Start new token accounts frozen. Update the default and compare accounts created before and after the change.

[`initialize_default_account_state`](programs/token-extensions/src/instructions/default_account_state.rs) · [LiteSVM test](programs/token-extensions/tests/default_account_state.rs)

## Group

Create a mint with a group pointer that points back to the mint. The single seed `b"group"` allows one such PDA per program. This example only sets the pointer.

[`initialize_group`](programs/token-extensions/src/instructions/group.rs) · [LiteSVM test](programs/token-extensions/tests/group.rs)

## Immutable owner

Initialize the immutable owner extension before initializing the token account. A later attempt to change the owner fails.

[`initialize_immutable_owner`](programs/token-extensions/src/instructions/immutable_owner.rs) · [LiteSVM test](programs/token-extensions/tests/immutable_owner.rs)

## Interest bearing

Set a rate, advance the clock in LiteSVM and compare the displayed balance after a rate change.

[`initialize_interest_bearing`](programs/token-extensions/src/instructions/interest_bearing.rs) · [LiteSVM test](programs/token-extensions/tests/interest_bearing.rs)

## Memo transfer

Require a memo immediately before an incoming transfer, then disable the requirement.

[`initialize_memo_transfer`](programs/token-extensions/src/instructions/memo_transfer.rs) · [LiteSVM test](programs/token-extensions/tests/memo_transfer.rs)

## Metadata

Store Token-2022 metadata on the mint. Update fields, remove a key, emit metadata and change the update authority.

[`initialize_metadata`](programs/token-extensions/src/instructions/metadata/initialize.rs) · [LiteSVM test](programs/token-extensions/tests/metadata.rs)

## Mint close authority

Close a zero-supply mint through a CPI or directly through Token-2022.

[`initialize_mint_close_authority`](programs/token-extensions/src/instructions/mint_close_authority.rs) · [LiteSVM test](programs/token-extensions/tests/mint_close_authority.rs)

## Non-transferable

Create a mint whose tokens cannot be transferred. The test checks the rejected transfer and both balances.

[`initialize_non_transferable`](programs/token-extensions/src/instructions/non_transferable.rs) · [LiteSVM test](programs/token-extensions/tests/non_transferable.rs)

## Permanent delegate

Grant a permanent delegate authority to burn tokens held by another account.

[`initialize_permanent_delegate`](programs/token-extensions/src/instructions/permanent_delegate.rs) · [LiteSVM test](programs/token-extensions/tests/permanent_delegate.rs)

## Transfer fee

Set a fee, transfer tokens, harvest withheld amounts to the mint, withdraw them and update the fee.

[`initialize_transfer_fee`](programs/token-extensions/src/instructions/transfer_fee/initialize.rs) · [LiteSVM test](programs/token-extensions/tests/transfer_fee.rs)
