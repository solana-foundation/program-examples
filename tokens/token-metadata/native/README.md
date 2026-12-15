# Metaplex token metadata in native Rust

[Metaplex token metadata by framework](../README.md#find-your-example)

The [program](program/src/lib.rs) uses one [mint creation handler](program/src/create.rs) for a wallet signer and a program-derived authority. The [Metaplex helpers](program/src/mpl_util.rs) build the metadata and master edition instructions directly.

Run from this directory with Rust, the Solana CLI, Node.js and [pnpm 10](../../../README.md#run-a-grouped-example) installed. Keep the repository checkout intact because this program inherits Rust dependencies from the [root Cargo workspace](../../../Cargo.toml).

```sh
pnpm install --frozen-lockfile
pnpm build-and-test
```

[Postinstall](prepare.mjs) downloads the Metaplex Token Metadata program from mainnet once. Place an existing copy at `tests/fixtures/token_metadata.so` before installation to skip the download. The tests execute locally in LiteSVM.

## Create token

[Wallet mint tests](tests/create-token.test.ts) · [Instruction and account helpers](tests/helpers.ts)

Send `CreateWalletMint` (0) with a name, symbol, URI and decimals byte. Each Borsh string begins with its UTF-8 byte length as a little-endian u32. The limits are 32, 10 and 200 bytes respectively.

The wallet signs as mint and freeze authority. The payer funds a new SPL mint and immutable metadata. The tests use separate signers and check both zero and nine decimals. A zero-decimal mint alone does not issue a token or create a master edition.

## PDA mint authority

[Authority checks](program/src/authority.rs) · [NFT issuance](program/src/mint.rs) · [PDA tests](tests/pda-mint-authority.test.ts)

1. Send `InitAuthority` (1) once per payer. The program derives the authority from `[b"mint_authority", payer_public_key]` and stores the canonical bump in one byte.
2. Send `CreatePdaMint` (2) with the three Borsh strings. The PDA signs the metadata CPI for a new zero-decimal mint.
3. Send `MintNft` (3) to create or reuse the payer's associated token account, issue one token and transfer mint and freeze authority to a master edition that allows one print.

The same payer signs all three steps. The tests check that another wallet cannot use that payer's authority between creation and issuance.

## Migration

Build `token_metadata_native_program.so` for both examples. Keep the former account order. Prefix the old create-token payload with 0. For pda-mint-authority, replace selectors 0–2 with 1–3 and derive a fresh authority with the payer's key as the second seed. Existing mints remain under their original authorities.
