# Metaplex token metadata

The former `tokens/create-token`, `tokens/pda-mint-authority` and `tokens/nft-operations` examples now share mint creation, Metaplex instructions and a LiteSVM fixture within each framework. Pick a column and run the examples from that framework's directory.

## Find your example

| Former folder under `tokens/` | Anchor                                                         | Pinocchio                                                        | Native Rust                                                   |
| ----------------------------- | -------------------------------------------------------------- | ---------------------------------------------------------------- | ------------------------------------------------------------- |
| `create-token`                | [Wallet mint](./anchor/README.md#create-token)                 | [Wallet mint](./pinocchio/README.md#create-token)                | [Wallet mint](./native/README.md#create-token)                |
| `pda-mint-authority`          | [Admin-controlled mint](./anchor/README.md#pda-mint-authority) | [PDA mint and edition](./pinocchio/README.md#pda-mint-authority) | [PDA mint and edition](./native/README.md#pda-mint-authority) |
| `nft-operations`              | [Verify a collection](./anchor/README.md#nft-operations)       | [Verify a collection](./pinocchio/README.md#nft-operations)      | —                                                             |

## Create token

Start with a wallet that signs as mint authority. The examples create an SPL mint and a separate Metaplex metadata account with a name, symbol and URI. For metadata stored directly on a Token-2022 mint, see the [metadata extension](../token-2022/extensions/anchor/README.md#metadata).

## PDA mint authority

Compare who can ask the program to sign. Anchor records an admin for a shared mint. Pinocchio and native Rust derive an authority for each payer and use it to issue one token and create a master edition.

## NFT operations

Create a collection, mint a member and inspect the membership flag before and after the collection creator verifies it. The native Rust PDA example covers individual master editions. Collection verification is available in Anchor and Pinocchio.

## Updating a client

Check the framework README for the new program address, instruction names or selectors and PDA seeds. Existing mints retain their original authorities. For offline tests, place a copy of the Metaplex Token Metadata program at `tests/fixtures/token_metadata.so` inside the chosen framework directory before setup.

[Back to the example catalog](../../README.md#tokens)
