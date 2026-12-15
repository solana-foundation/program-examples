# Metaplex token metadata in Anchor

[Metaplex token metadata by framework](../README.md#find-your-example)

The [program](programs/token-metadata/src/lib.rs) compares wallet signatures, PDA signatures and collection verification. The [LiteSVM tests](programs/token-metadata/tests/metadata.rs) show the accounts and signers for each instruction.

Run from this directory using the toolchain in `Anchor.toml`.

```sh
anchor build --ignore-keys
anchor test --skip-build --skip-local-validator --skip-deploy
```

On first use the tests run `solana program dump` to fetch the public Metaplex Token Metadata program from mainnet. For offline tests, place a copy at `tests/fixtures/token_metadata.so` beforehand. All transactions run locally.

## Create token

[Wallet mint](programs/token-metadata/src/instructions/wallet.rs) · [Shared metadata CPI](programs/token-metadata/src/instructions/mod.rs)

Call `create_wallet_mint` with decimals and a name, symbol and URI. The payer funds a new SPL mint and signs as its mint authority and metadata update authority. The metadata is immutable. The test checks both nine and zero decimals. Choosing zero decimals alone does not issue a token or create a master edition.

## PDA mint authority

[PDA mint and issuance](programs/token-metadata/src/instructions/pda.rs) · [Mint configuration](programs/token-metadata/src/state.rs)

1. Call `create_pda_mint` once. The mint PDA uses `[b"mint"]` and signs for its own metadata. The first initializer becomes the admin in the `[b"mint_config"]` PDA. This is a single shared mint per deployment.
2. Call `mint_token` as that admin. The program converts whole tokens to base units at nine decimals, creates the admin’s associated token account if needed and signs the mint CPI. The test checks that another wallet cannot mint.

## NFT operations

[Collection and member creation](programs/token-metadata/src/instructions/nft.rs) · [Verification](programs/token-metadata/src/instructions/verify_collection.rs)

1. Call `create_collection` to mint one token and create a sized collection. Both this step and the next use the same `CreateNft` accounts for the mint, destination, metadata and master edition.
2. Call `mint_nft` with those accounts for a fresh mint and the collection mint. The member starts with an unverified collection reference. Each master edition allows zero prints.
3. Call `verify_collection` as the collection creator. The program derives the signing PDA from `[b"authority", creator_public_key]`. The test checks that a different signer cannot use this PDA, then reads the verified flag after the creator signs.

## Migration

The former create-token, pda-mint-authority and nft-operations projects now share one program ID. Regenerate clients from `target/idl/token_metadata.json` and derive new PDAs. The NFT authority now includes the signer’s public key. Existing mints remain under their original authorities.
