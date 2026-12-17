# Program Examples

## Onchain program examples for ⚓ Anchor, 🤥 Pinocchio, and 🦀 Native Rust.

[![Anchor](https://github.com/solana-foundation/program-examples/actions/workflows/anchor.yml/badge.svg?event=schedule)](https://github.com/solana-foundation/program-examples/actions/workflows/anchor.yml) [![Pinocchio](https://github.com/solana-foundation/program-examples/actions/workflows/solana-pinocchio.yml/badge.svg?event=schedule)](https://github.com/solana-foundation/program-examples/actions/workflows/solana-pinocchio.yml) [![Native](https://github.com/solana-foundation/program-examples/actions/workflows/solana-native.yml/badge.svg?event=schedule)](https://github.com/solana-foundation/program-examples/actions/workflows/solana-native.yml)

Explore Solana programs by topic in the [catalog](#the-example-programs). Each topic links to the available implementations in [Anchor](https://www.anchor-lang.com/), [Pinocchio](https://github.com/febo/pinocchio) and native Rust.

> [!NOTE]
> You can create accounts, transfer SOL, issue tokens and mint NFTs using existing Solana programs. These examples show how to perform those operations from your own program. See the [Solana developer site](https://solana.com/developers) for an introduction.

## Where did my example move?

Related examples now share one program and test setup **per framework**. You can follow a single account through its lifecycle or compare token features without rebuilding a separate project for every step. The catalog still lists each topic individually.

| Former examples                                           | New folder and framework guide                                             |
| --------------------------------------------------------- | -------------------------------------------------------------------------- |
| Account data, realloc and close account                   | [`basics/account-lifecycle`](./basics/account-lifecycle/README.md)         |
| Create token, PDA mint authority and NFT operations       | [`tokens/token-metadata`](./tokens/token-metadata/README.md)               |
| Individual Token-2022 extensions, including transfer fees | [`tokens/token-2022/extensions`](./tokens/token-2022/extensions/README.md) |

Keep the framework at the end of the path. For example, `basics/realloc/anchor` moved to [`basics/account-lifecycle/anchor`](./basics/account-lifecycle/anchor/README.md#realloc).

If you have an existing client, check the framework README for changes to program IDs, instructions, account layouts and PDA seeds. Moving the source does not migrate deployed accounts.

## Run a grouped example

Start at the repository root with Rust and the Solana CLI installed. Choose one framework and run the commands from its directory. The examples below run the account lifecycle tests locally in LiteSVM.

**Anchor** uses the toolchain in `Anchor.toml` and Rust tests under `programs/<program>/tests/`.

```sh
cd basics/account-lifecycle/anchor
anchor build --ignore-keys
anchor test --skip-build --skip-local-validator --skip-deploy
```

**Pinocchio and native Rust** use Node.js and TypeScript tests under `tests/`. Each project has its own lockfile. The commands below use Corepack to select the repository's pnpm version. If you already have pnpm 10.33.0, you can use `pnpm` directly. Replace `native` with `pinocchio` to run the other implementation.

```sh
cd basics/account-lifecycle/native
corepack pnpm@10.33.0 install --frozen-lockfile
corepack pnpm@10.33.0 build-and-test
```

Run `corepack pnpm@10.33.0 test` to reuse the built program after editing only TypeScript. The Metaplex examples download a program fixture on first use. See each project README for offline setup.

**If a given example is missing, please send us a PR to add it!** Our aim is to have every example available in every option. We'd also love to see more programs involving staking, wrapped tokens, oracles, compression and VRF. Follow the [contributing guidelines](./CONTRIBUTING.md) to keep things consistent.

## The example programs

[Basics](#basics) · [Tokens](#tokens) · [Token extensions](#token-extensions) · [Compression](#compression) · [Cryptography](#cryptography) · [Security](#security) · [Oracles](#oracles) · [Games](#games)

## Basics

### Hello world

[Hello World on Solana! A minimal program that logs a greeting.](./basics/hello-solana/README.md)

[anchor](./basics/hello-solana/anchor) [pinocchio](./basics/hello-solana/pinocchio) [native](./basics/hello-solana/native)

### Account-data

Create a profile and read its data. Continue with [realloc and closure](./basics/account-lifecycle/README.md) on the same account.

[anchor](./basics/account-lifecycle/anchor#account-data) [pinocchio](./basics/account-lifecycle/pinocchio#account-data) [native](./basics/account-lifecycle/native#account-data)

### Storing global state - Counter

[Store global state in an account, making a counter that increments when called.](./basics/counter/README.md)

[anchor](./basics/counter/anchor) [pinocchio](./basics/counter/pinocchio) [native](./basics/counter/native)

### Saving per-user state - Favorites

Save and update per-user state on the blockchain, ensuring users can only update their own information.

[anchor](./basics/favorites/anchor) [pinocchio](./basics/favorites/pinocchio) [native](./basics/favorites/native)

### Checking Instruction Accounts

[Check that the accounts provided in incoming instructions meet particular criteria.](./basics/checking-accounts/README.md)

[anchor](./basics/checking-accounts/anchor) [pinocchio](./basics/checking-accounts/pinocchio) [native](./basics/checking-accounts/native)

### Closing Accounts

Close the profile and return its lamports to the signer.

[anchor](./basics/account-lifecycle/anchor#close-account) [pinocchio](./basics/account-lifecycle/pinocchio#close-account) [native](./basics/account-lifecycle/native#close-account)

### Creating Accounts

[Make new accounts on the blockchain, calculating the necessary minimum rent from the account's size.](./basics/create-account/README.md)

[anchor](./basics/create-account/anchor) [pinocchio](./basics/create-account/pinocchio) [native](./basics/create-account/native)

### Cross program invocations

[Invoke an instruction handler from one onchain program in another onchain program.](./basics/cross-program-invocation/README.md)

[anchor](./basics/cross-program-invocation/anchor) [native](./basics/cross-program-invocation/native)

### PDA rent-payer

[Use a PDA to pay the rent for the creation of a new account.](./basics/pda-rent-payer/README.md)

[anchor](./basics/pda-rent-payer/anchor) [pinocchio](./basics/pda-rent-payer/pinocchio) [native](./basics/pda-rent-payer/native)

### Processing instructions

[Add parameters to an instruction handler and use them.](./basics/processing-instructions/README.md)

[anchor](./basics/processing-instructions/anchor) [pinocchio](./basics/processing-instructions/pinocchio) [native](./basics/processing-instructions/native)

### Storing date in program derived addresses

Store and retrieve state in Solana.

[anchor](./basics/program-derived-addresses/anchor) [pinocchio](./basics/program-derived-addresses/pinocchio) [native](./basics/program-derived-addresses/native)

### Handling accounts that expand in size

Use `realloc` to grow or shrink a profile and adjust its rent balance.

[anchor](./basics/account-lifecycle/anchor#realloc) [pinocchio](./basics/account-lifecycle/pinocchio#realloc) [native](./basics/account-lifecycle/native#realloc)

### Laying out larger programs

[Layout larger Solana onchain programs.](./basics/repository-layout/README.md)

[anchor](./basics/repository-layout/anchor) [native](./basics/repository-layout/native)

### Transferring SOL

[Send SOL between two accounts.](./basics/transfer-sol/README.md)

[anchor](./basics/transfer-sol/anchor) [pinocchio](./basics/transfer-sol/pinocchio) [native](./basics/transfer-sol/native)

## Tokens

### Creating tokens

[Create an SPL mint and attach Metaplex metadata](./tokens/token-metadata/README.md#create-token) with a name, symbol and URI.

[anchor](./tokens/token-metadata/anchor#create-token) [pinocchio](./tokens/token-metadata/pinocchio#create-token) [native](./tokens/token-metadata/native#create-token)

### NFT operations

[Create a collection, mint an NFT and verify its membership](./tokens/token-metadata/README.md#nft-operations) using Metaplex Token Metadata.

[anchor](./tokens/token-metadata/anchor#nft-operations) [pinocchio](./tokens/token-metadata/pinocchio#nft-operations)

### Transferring Tokens

[Create a token mint, mint tokens, and transfer tokens between accounts.](./tokens/transfer-tokens/README.md)

[anchor](./tokens/transfer-tokens/anchor) [pinocchio](./tokens/transfer-tokens/pinocchio) [native](./tokens/transfer-tokens/native)

### Allowing users to swap digital assets - Escrow

Allow two users to swap digital assets with each other, each getting 100% of what the other has offered due to the power of decentralization!

[anchor](./tokens/escrow/anchor) [pinocchio](./tokens/escrow/pinocchio) [native](./tokens/escrow/native)

### Fundraising with SPL Tokens

Create a fundraiser account specifying a target mint and amount, allowing contributors to deposit tokens until the goal is reached.

[anchor](./tokens/token-fundraiser/anchor)

### Distributing tokens with Merkle-proof claims

[Fund a vault once, publish a Merkle root of a balance snapshot, and let each holder claim their allocation with a proof](./tokens/merkle-tree-token-claimer/README.md) — the claim pattern behind large airdrops and chain migrations.

[anchor](./tokens/merkle-tree-token-claimer/anchor)

### Minting a token from inside a program with a PDA as the mint authority

[Use a program-derived address (PDA) as the mint authority](./tokens/token-metadata/README.md#pda-mint-authority) and check who may request a signature.

[anchor](./tokens/token-metadata/anchor#pda-mint-authority) [native](./tokens/token-metadata/native#pda-mint-authority) [pinocchio](./tokens/token-metadata/pinocchio#pda-mint-authority)

### Creating an Automated Market Maker

[Create liquidity pools to allow trading of new digital assets and allows users that provide liquidity to be rewarded by creating an Automated Market Maker.](./tokens/token-swap/README.md)

[anchor](./tokens/token-swap/anchor)

### External delegate token master

Control token transfers using an external secp256k1 delegate signature.

[anchor](./tokens/external-delegate-token-master/anchor)

## Token Extensions

The [Token-2022 guide](./tokens/token-2022/extensions/README.md) maps each extension to its framework project. Pinocchio links below open the instruction source. Token-2022 basics, CPI guard, the NFT metadata pointer example and transfer hooks still have their own projects.

### Basics - create token mints, mint tokens, and transfer tokens with Token Extensions

Create token mints, mint tokens, and transfer tokens using Token Extensions.

[anchor](./tokens/token-2022/basics/anchor)

### Preventing CPIs with CPI guard

Enable CPI guard to prevents certain token action from occurring within CPI (Cross-Program Invocation).

[anchor](./tokens/token-2022/cpi-guard/anchor)

### Using default account state

Set the default state for new token accounts to frozen, then change it to initialized.

[anchor](./tokens/token-2022/extensions/anchor#default-account-state) [native](./tokens/token-2022/extensions/native#default-account-state) [pinocchio](./tokens/token-2022/extensions/pinocchio/program/src/instructions/default_account_state.rs)

### Grouping tokens

Create a mint whose group pointer refers to the mint itself.

[anchor](./tokens/token-2022/extensions/anchor#group)

### Creating token accounts whose owner cannot be changed

Prevent changes to the owner of a token account.

[anchor](./tokens/token-2022/extensions/anchor#immutable-owner) [pinocchio](./tokens/token-2022/extensions/pinocchio/program/src/instructions/immutable_owner.rs)

### Interest bearing tokens

Create tokens that show an 'interest' calculation.

[anchor](./tokens/token-2022/extensions/anchor#interest-bearing) [pinocchio](./tokens/token-2022/extensions/pinocchio/program/src/instructions/interest_bearing.rs)

### Requiring transactions to include descriptive memos

Create tokens where transfers must have a memo describing the transaction attached.

[anchor](./tokens/token-2022/extensions/anchor#memo-transfer) [pinocchio](./tokens/token-2022/extensions/pinocchio/program/src/instructions/memo_transfer.rs)

### Adding on-chain metadata to the token mint

Store and update metadata directly on a Token-2022 mint. For a separate Metaplex metadata account, see [token metadata](./tokens/token-metadata/README.md).

[anchor](./tokens/token-2022/extensions/anchor#metadata)

### Storing NFT metadata using the metadata pointer extension

Create an NFT using the Token Extensions metadata pointer, storing onchain metadata (including custom fields) inside the mint account itself.

[anchor](./tokens/token-2022/nft-meta-data-pointer/anchor)

### Allow a designated account to close a mint

Set an authority that can close a mint when its supply is zero.

[anchor](./tokens/token-2022/extensions/anchor#mint-close-authority) [native](./tokens/token-2022/extensions/native#mint-close-authority) [pinocchio](./tokens/token-2022/extensions/pinocchio/program/src/instructions/mint_close_authority.rs)

### Using multiple token extensions

Combine non-transferability and a close authority on one mint.

[native](./tokens/token-2022/extensions/native#multiple-extensions) [pinocchio](./tokens/token-2022/extensions/pinocchio/program/src/instructions/multiple_extensions.rs)

### Non-transferrable - create tokens that can't be transferred.

Create tokens that cannot be transferred.

[anchor](./tokens/token-2022/extensions/anchor#non-transferable) [native](./tokens/token-2022/extensions/native#non-transferable) [pinocchio](./tokens/token-2022/extensions/pinocchio/program/src/instructions/non_transferable.rs)

### Permanent Delegate - Create tokens permanently under the control of a particular account

Create tokens that remain under the control of an account, even when transferred elsewhere.

[anchor](./tokens/token-2022/extensions/anchor#permanent-delegate) [pinocchio](./tokens/token-2022/extensions/pinocchio/program/src/instructions/permanent_delegate.rs)

### Create tokens with a transfer-fee.

Create tokens with an inbuilt transfer fee.

[anchor](./tokens/token-2022/extensions/anchor#transfer-fee) [native](./tokens/token-2022/extensions/native#transfer-fee) [pinocchio](./tokens/token-2022/extensions/pinocchio/program/src/instructions/transfer_fee.rs)

### Transfer hook - hello world

A minimal transfer hook program that executes custom logic on every token transfer.

[anchor](./tokens/token-2022/transfer-hook/hello-world/anchor)

### Transfer hook - counter

Count how many times tokens have been transferred using a transfer hook.

[anchor](./tokens/token-2022/transfer-hook/counter/anchor)

### Transfer hook - using account data as seed

Use token account owner data as seeds to derive extra accounts in a transfer hook.

[anchor](./tokens/token-2022/transfer-hook/account-data-as-seed/anchor)

### Transfer hook - allow/block list

Restrict or allow token transfers using an on-chain allow/block list managed by a list authority.

[anchor](./tokens/token-2022/transfer-hook/allow-block-list-token/anchor)

### Transfer hook - block list with Codama clients

A block-list transfer hook as a full project: Pinocchio program, Codama-generated Rust and TypeScript clients, and a CLI.

[pinocchio](./tokens/token-2022/transfer-hook/block-list/pinocchio)

### Transfer hook - transfer cost

Charge an additional cost or fee on every token transfer using a transfer hook.

[anchor](./tokens/token-2022/transfer-hook/transfer-cost/anchor)

### Transfer hook - transfer switch

Enable or disable token transfers with an on-chain switch using a transfer hook.

[anchor](./tokens/token-2022/transfer-hook/transfer-switch/anchor)

## Compression

### Cnft-burn

Burn compressed NFTs.

[anchor](./compression/cnft-burn/anchor)

### Cnft-vault

Store Metaplex compressed NFTs inside a PDA.

[anchor](./compression/cnft-vault/anchor)

### Cutils

Work with Metaplex compressed NFTs.

[anchor](./compression/cutils/anchor)

## Cryptography

One stateless program per curve, wrapping the raw cryptographic syscalls. These run in LiteSVM today but only work on public clusters once their feature gates activate. Applied examples (multisig, key registry, encrypted ballot) live in the [crypto-primitives-examples](https://github.com/solana-foundation/crypto-primitives-examples) reference repo.

### BN254 (alt_bn128) operations

Add and scalar-multiply G2 points (SIMD-0302) and verify aggregate BLS signatures with a single pairing check, via the `sol_alt_bn128_group_op` syscall.

[pinocchio](./cryptography/bn254/pinocchio)

### BLS12-381 curve operations

Add, subtract, and scalar-multiply BLS12-381 G1 and G2 points with the `sol_curve_group_op` syscall.

[pinocchio](./cryptography/bls12-381/pinocchio)

### Migrating from BN254 to BLS12-381

BN254 and BLS12-381 versions of a BLS multisig, a Groth16 verifier and two Poseidon patterns, so a diff shows every change.

[pinocchio](./cryptography/bn254-to-bls12-381)

## Security

### Rate limit

[Cap how fast an admin can withdraw SPL tokens from a vault using two inline token buckets.](./security/rate-limit/README.md)

[anchor](./security/rate-limit/anchor) [pinocchio](./security/rate-limit/pinocchio)

### Timelock

[Delay a sensitive action on a vault so it can be seen, and cancelled, before it runs.](./security/timelock/README.md)

[anchor](./security/timelock/anchor) [pinocchio](./security/timelock/pinocchio)

## Oracles

### pyth

Use a data source for offchain data (called an Oracle) to perform activities onchain.

[anchor](./oracles/pyth/anchor)

## Games

### World Cup bracket prediction

A bracket-prediction game: entrants pay a fee to submit a 32-game bracket, an oracle posts results, scores are tallied on-chain, and the unique winner sweeps the pot. A full Pinocchio + Codama project with a generated Rust client.

[pinocchio](./games/world-cup/pinocchio)

### Gacha (provably-fair pack pulls)

A provably-fair gacha / loot-box game — the on-chain mechanic behind RWA pack platforms like Collector Crypt and Phygitals. Buyers open pulls revealed with an RFC 9381 ECVRF anchored in the deployed [`cc-vrf`](https://vrf.collectorcrypt.com) registry by CPI; the VRF input binds buyer entropy, reveals are publicly verifiable off-chain, unsettled pulls are refundable, and prizes are minted as Token-2022 NFTs carrying a `rarity` metadata field. A full Pinocchio + Codama project with a generated Rust client.

[pinocchio](./games/gacha/pinocchio)

---
