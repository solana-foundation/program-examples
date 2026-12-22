# Rate limit

A rate limit caps how fast funds can leave a vault. Each vault stores two inline token buckets, each configured as either an `Amount` bucket (debits the withdrawn token amount) or a `Count` bucket (debits `1` per withdrawal; with `capacity = 1`, acts as a cooldown). Both buckets start full at `capacity`, every withdrawal checks and debits both, and each refills continuously at `capacity / window_secs` per second up to its `capacity`.

This example guards a vault of SPL tokens.

## Flow

1. `initialize { id, limits: [(kind0, cap0, win0), (kind1, cap1, win1)] }` creates a vault PDA and its Associated Token Account (ATA) for `mint`, with both buckets full and immutable. `id` lets one admin run several vaults. Every `kind` must be `0` (`Amount`) or `1` (`Count`), and every `capacity` and `window_secs` must be nonzero.
2. Anyone funds the vault's ATA with a plain SPL Token transfer. There is no deposit instruction.
3. `withdraw { amount }` refills both buckets to `Clock::unix_timestamp`, verifies each can cover its cost (`amount` for `Amount`, `1` for `Count`), debits both, and CPI-transfers `amount` token base units from the vault's ATA to `destination_token_account`.

## Accounts

The vault PDA owns its SPL Token ATA and signs `Transfer` CPIs out of it. Storing both buckets inline in the single `Vault` account guarantees every withdrawal enforces every limit — a caller cannot omit a bucket.

| Account | Seeds                   | Holds                                     |
| ------- | ----------------------- | ----------------------------------------- |
| Vault   | `[b"vault", admin, id]` | Admin, mint, `last_update`, `[Bucket; 2]` |

`id` is 8 little-endian bytes.

Both `anchor/` and `pinocchio/` implement the same flow, PDA seeds, accounts, and security checks.

In `anchor/`, `Vault` (155 bytes) is a standard Anchor `#[account]` struct with an 8-byte discriminator and Borsh serialization (`BucketKind` is a Borsh enum).

In `pinocchio/`, `state/` reads the vault zero-copy: `Vault` and `Bucket` are `#[repr(C)]` structs of `u8` and byte-array fields, so both have alignment 1 and cast straight from the account bytes with no copy in or out.

The Pinocchio vault's 149 bytes:

| Offset | Field           | Type          | Meaning                                                   |
| ------ | --------------- | ------------- | --------------------------------------------------------- |
| 0      | `discriminator` | `u8`          | Account type, always `1`                                  |
| 1      | `version`       | `u8`          | Layout version, `1` for this layout                       |
| 2      | `bump`          | `u8`          | Canonical PDA bump used to sign SPL Token `Transfer` CPIs |
| 3      | `id`            | `u64`         | Per-admin vault id                                        |
| 11     | `admin`         | `[u8; 32]`    | The only key allowed to withdraw                          |
| 43     | `mint`          | `[u8; 32]`    | SPL Token mint guarded by this vault                      |
| 75     | `last_update`   | `i64`         | `Clock::unix_timestamp` of the last refill                |
| 83     | `buckets`       | `[Bucket; 2]` | Two inline 33-byte rate-limit buckets                     |

Each 33-byte `Bucket`:

| Offset | Field         | Type  | Meaning                                                             |
| ------ | ------------- | ----- | ------------------------------------------------------------------- |
| 0      | `kind`        | `u8`  | `0` = `Amount` (token base units), `1` = `Count` (calls)            |
| 1      | `capacity`    | `u64` | Max burst (bucket size); sustained rate is `capacity / window_secs` |
| 9      | `window_secs` | `u64` | Seconds required to refill a full bucket from empty                 |
| 17     | `available`   | `u64` | Units currently available                                           |
| 25     | `carry`       | `u64` | Refill remainder (`capacity * elapsed % window_secs`)               |

In `pinocchio/`, `load_mut` checks program ownership, exact length, discriminator, and version, and `withdraw` derives the vault's canonical ATA from `(vault, TOKEN_PROGRAM_ID, vault.mint)`. In `anchor/`, `#[account]` and `associated_token::*` constraints enforce the same checks.

| Instruction    | Data                                                                        | Accounts                                                                                                                              |
| -------------- | --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| `0` initialize | `id: u64, kind0: u8, cap0: u64, win0: u64, kind1: u8, cap1: u64, win1: u64` | admin `[signer, writable]`, vault `[writable]`, mint, vault ATA `[writable]`, Token Program, Associated Token Program, System Program |
| `1` withdraw   | `amount: u64`                                                               | admin `[signer]`, vault `[writable]`, vault ATA `[writable]`, destination token account `[writable]`, Token Program                   |

The one-byte tags in the table are Pinocchio's. Anchor takes the same arguments and accounts in the same order, but identifies each instruction by the 8-byte discriminator in the IDL that `anchor build` writes to `target/idl/rate_limit.json`.

## How the token buckets refill

On every `withdraw`, `Vault::refill_all` computes `elapsed = now - last_update` once and refills each bucket in `u128` via `accrued = capacity * elapsed + carry`. Because `capacity`, `elapsed`, and `carry` are `u64` values (with `carry < window_secs`), the math never overflows `u128`.

- `accrued / window_secs` whole units are added to `available`.
- `accrued % window_secs` is saved in `carry`, so frequent withdrawals do not lose fractional refills to integer truncation.
- If a bucket reaches `capacity`, `available` caps at `capacity` and `carry` resets to `0`.
- If `Clock::unix_timestamp <= last_update`, the refill is a no-op.
- Starting from a full bucket, up to `2 × capacity` can be withdrawn across a single `window_secs` interval (the initial burst plus one window of refill); long-term sustained outflow is bounded by `capacity / window_secs`.

Refills are computed lazily on `withdraw`, so no crank is needed. To compute the live maximum withdrawal off-chain without sending a transaction, read the vault, its ATA balance, and the `Clock` sysvar, compute each bucket's live allowance `min(capacity, available + (capacity * max(0, clock_ts - last_update) + carry) / window_secs)`, return `0` if any `Count` bucket is `0`, and otherwise take the minimum of all `Amount` buckets and the vault ATA's token balance.

## Errors

| Pinocchio | Anchor | Name                 | Cause                                                                              |
| --------- | ------ | -------------------- | ---------------------------------------------------------------------------------- |
| 0         | 6000   | `RateLimited`        | `withdraw` requested more than at least one bucket's current `available` allowance |
| 1         | 6001   | `InvalidLimits`      | `initialize` received a zero `capacity` or `window_secs`                           |
| 2         | 6002   | `InvalidAmount`      | `withdraw` with an amount of zero                                                  |
| 3         | -      | `InvalidDestination` | `withdraw` with the vault's own ATA as the destination                             |
| -         | 6003   | `Unauthorized`       | `withdraw` signed by a key other than the vault's admin                            |
| -         | 6004   | `ArithmeticOverflow` | Bucket math overflowed                                                             |

In `pinocchio/`, a signer other than the vault's admin gets `IncorrectAuthority`, a second `initialize` gets `AccountAlreadyInitialized`, and an account not owned by this program gets `InvalidAccountOwner`. In `anchor/`, Anchor's built-in account constraints reject wrong owners, re-initialization, and duplicate mutable accounts, so withdrawing to the vault's own ATA gets `ConstraintDuplicateMutableAccount`. Withdrawing more tokens than the vault ATA holds fails inside the SPL Token program with `InsufficientFunds`.

## Limits worth knowing

- Limits are fixed at initialization so even a compromised `admin` key cannot raise them to bypass the cap. A production vault that needs mutable limits should gate updates behind a separate governance authority or a timelock.
- `initialize` does not cap `window_secs`. A huge value (e.g. `u64::MAX`) makes the refill rate effectively zero, so once the initial `capacity` is spent the remaining funds can be locked permanently. Limits cannot be changed afterwards, so validate them before funding the vault.
- `Clock::unix_timestamp` comes from validator votes, so it can drift from wall-clock time by a small amount. Treat the windows as approximate.
- `initialize` is prefund-safe: Pinocchio uses `CreateAccountAllowPrefund` + `CreateIdempotent`, and Anchor uses `init` + `init_if_needed` for the vault ATA, so prefunding either address cannot block initialization.
- The vault's `admin`, `mint`, and limits are fixed at initialization, and the example targets classic SPL Token (not Token-2022). There is no instruction to close a vault.

## Run it

From `anchor/`:

```bash
anchor build --ignore-keys
anchor test --skip-build --skip-local-validator --skip-deploy
```

From `pinocchio/`:

```bash
pnpm install --frozen-lockfile
pnpm build-and-test
```

Both test suites run on LiteSVM and advance the clock sysvar to drive refills.
