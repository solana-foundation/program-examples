# Token-2022 extensions

Individual extensions used to have separate project folders under `tokens/token-2022/`. Now each framework builds one program and shares account setup across its examples. For example, run the former `transfer-fee/native` project from `extensions/native`.

## Find your example

Open the [Anchor](./anchor/README.md), [Pinocchio](./pinocchio/README.md) or [native Rust](./native/README.md) README for setup. The table links to the relevant guide section or Pinocchio handler. A dash means that framework has no example for that extension.

| Former folder           | Anchor                                            | Pinocchio                                                                | Native Rust                                       |
| ----------------------- | ------------------------------------------------- | ------------------------------------------------------------------------ | ------------------------------------------------- |
| `default-account-state` | [Guide](./anchor/README.md#default-account-state) | [Handler](./pinocchio/program/src/instructions/default_account_state.rs) | [Guide](./native/README.md#default-account-state) |
| `group`                 | [Guide](./anchor/README.md#group)                 | —                                                                        | —                                                 |
| `immutable-owner`       | [Guide](./anchor/README.md#immutable-owner)       | [Handler](./pinocchio/program/src/instructions/immutable_owner.rs)       | —                                                 |
| `interest-bearing`      | [Guide](./anchor/README.md#interest-bearing)      | [Handler](./pinocchio/program/src/instructions/interest_bearing.rs)      | —                                                 |
| `memo-transfer`         | [Guide](./anchor/README.md#memo-transfer)         | [Handler](./pinocchio/program/src/instructions/memo_transfer.rs)         | —                                                 |
| `metadata`              | [Guide](./anchor/README.md#metadata)              | —                                                                        | —                                                 |
| `mint-close-authority`  | [Guide](./anchor/README.md#mint-close-authority)  | [Handler](./pinocchio/program/src/instructions/mint_close_authority.rs)  | [Guide](./native/README.md#mint-close-authority)  |
| `multiple-extensions`   | —                                                 | [Handler](./pinocchio/program/src/instructions/multiple_extensions.rs)   | [Guide](./native/README.md#multiple-extensions)   |
| `non-transferable`      | [Guide](./anchor/README.md#non-transferable)      | [Handler](./pinocchio/program/src/instructions/non_transferable.rs)      | [Guide](./native/README.md#non-transferable)      |
| `permanent-delegate`    | [Guide](./anchor/README.md#permanent-delegate)    | [Handler](./pinocchio/program/src/instructions/permanent_delegate.rs)    | —                                                 |
| `transfer-fee`          | [Guide](./anchor/README.md#transfer-fee)          | [Handler](./pinocchio/program/src/instructions/transfer_fee.rs)          | [Guide](./native/README.md#transfer-fee)          |

[Token-2022 basics](../basics/anchor), [CPI guard](../cpi-guard/anchor), the [NFT metadata pointer example](../nft-meta-data-pointer/README.md) and [transfer hooks](../transfer-hook) remain separate projects.

## Run one example

Build once from your framework directory using its README. To rerun just the transfer fee test, use `cargo test --test transfer_fee` in Anchor or `pnpm exec mocha --import=tsx tests/transfer-fee.test.ts` in Pinocchio and native Rust.

## Updating a client

Use the combined program address for your framework. In Anchor, regenerate the client from the new IDL and choose the extension-specific initializer. In Pinocchio and native Rust, prepend the selector listed in the framework guide to the old instruction data. Check the required accounts and signers in the matching test.

[Back to the example catalog](../../../README.md#token-extensions)
