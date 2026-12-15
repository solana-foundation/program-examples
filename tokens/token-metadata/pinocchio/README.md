# Token metadata with Pinocchio

[Metaplex token metadata by framework](../README.md#find-your-example)

Compare three ways to create SPL mints and attach Metaplex metadata. Start with a wallet signature, then use a stored mint authority PDA, then create and verify a collection with a separate PDA.

Run from this directory with Rust, the Solana CLI, Node.js and [pnpm 10](../../../README.md#run-a-grouped-example) installed.

```sh
pnpm install --frozen-lockfile
pnpm build-and-test
```

[Postinstall](./prepare.mjs) downloads the public Token Metadata program from mainnet into `tests/fixtures/token_metadata.so` on first use. All transactions run locally in LiteSVM. If you already have the fixture, put it at that path before installation.

## Create token

[Wallet handler](./program/src/instructions/create_token.rs) · [Test](./tests/create-token.test.ts)

Send selector `0`, three Borsh strings (name, symbol, URI), then one byte for decimals. Each string starts with its UTF-8 byte length as a little-endian u32. The maximum lengths are 32, 10 and 200 bytes respectively.

The wallet signs as mint and freeze authority. The payer funds a new mint and immutable metadata. The test uses a separate wallet and payer and checks both zero and nine decimals. A zero-decimal mint alone does not create an NFT or issue a token.

## PDA mint authority

[Initialize](./program/src/instructions/init_authority.rs) · [Create](./program/src/instructions/create_token.rs) · [Mint](./program/src/instructions/mint_nft.rs) · [Test](./tests/pda-mint-authority.test.ts)

1. Send `[1, bump]` to initialize the PDA derived from `["mint_authority", payer_public_key]`. The program checks the canonical bump and stores it in one byte. Initialize once per payer.
2. Send selector `2` and the three strings to create a zero-decimal mint with the PDA as authority and immutable metadata.
3. Send `[3]` to create the payer's associated token account, mint one token and create a master edition that allows one print.

The payer signs each step. The program checks the stored authority's owner and derives its address from the signer's key and stored bump before signing any CPI. Another payer cannot use that PDA to claim the token between steps 2 and 3.

## NFT operations

[Create a collection or member](./program/src/instructions/collection.rs) · [Verify](./program/src/instructions/verify_collection.rs) · [Test](./tests/nft-operations.test.ts)

1. Send `[4]` to create a sized collection. Its mint and metadata authority is derived from `["authority", payer_public_key]` on each call.
2. Send `[5]` with the collection mint among the accounts. The new NFT references the collection with its verified flag set to false.
3. Send `[6]` with the collection authority and the member metadata. Metaplex checks the authority and the collection relationship before marking membership verified.

Both assets have a verified creator, mutable metadata and a master edition with no prints. The test decodes membership before and after verification and checks that another signer cannot use the collection authority.

## Shared code and migration

The [entrypoint](./program/src/lib.rs) selects the instruction by its first byte. [Token helpers](./program/src/token.rs) handle mint creation and issuance. [Metaplex helpers](./program/src/metaplex.rs) encode the CPIs directly. The [test helpers](./tests/helpers.ts) derive addresses and decode account state.

The former Pinocchio projects now build one `token_metadata_pinocchio_program.so`. Use the combined program address and retain each instruction's previous account order. Prepend selector `0` for create-token. Replace the old selectors 0–2 with 1–3 for pda-mint-authority and 4–6 for nft-operations. Derive fresh PDAs with the payer's public key as the second seed. Existing mints remain under their original authorities.
