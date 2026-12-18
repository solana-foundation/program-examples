# Rate limit

A rate limit caps how fast funds can leave a vault. Each vault stores two inline token buckets (for example, a short-term burst limit and a longer sustained limit): both start full at `capacity`, every withdrawal checks and debits both buckets, and each bucket refills continuously at `capacity / window_secs` per second up to its `capacity`.

This example guards a vault of SPL tokens.

## Flow

1. `initialize { id, limits: [(cap0, win0), (cap1, win1)] }` creates a vault PDA and its Associated Token Account (ATA) for `mint`, with both buckets full. `id` lets one admin run several vaults. Every `capacity` and `window_secs` must be nonzero.
2. Anyone funds the vault's ATA with a plain SPL Token transfer. There is no deposit instruction.
3. `withdraw { amount }` refills both buckets to `Clock::unix_timestamp`, verifies both have at least `amount` available, debits `amount` from both, and CPI-transfers `amount` token base units from the vault's ATA to `destination_token_account`.
4. `set_limits { limits: [(cap0, win0), (cap1, win1)] }` refills both buckets under the old limits, then applies the new limits. Lowering a bucket's `capacity` clamps the `available` allowance already in it.

## Accounts

The vault PDA owns its SPL Token ATA and signs `Transfer` CPIs out of it. Storing both buckets inline in the single `Vault` account guarantees every withdrawal enforces every limit — a caller cannot omit a bucket.

| Account | Seeds                   | Holds                                                    |
| ------- | ----------------------- | -------------------------------------------------------- |
| Vault   | `[b"vault", admin, id]` | Admin, mint, vault ATA address, `last_ts`, `[Bucket; 2]` |

`id` is 8 little-endian bytes.

`state.rs` reads the vault zero-copy: `Vault` and `Bucket` are `#[repr(C)]` structs of `u8` and byte-array fields, so both have alignment 1 and cast straight from the account bytes with no copy in or out.

The vault's 179 bytes:

| Offset | Field           | Type          | Meaning                                                   |
| ------ | --------------- | ------------- | --------------------------------------------------------- |
| 0      | `discriminator` | `u8`          | Account type, always `1`                                  |
| 1      | `version`       | `u8`          | Layout version, `1` for this layout                       |
| 2      | `bump`          | `u8`          | Canonical PDA bump used to sign SPL Token `Transfer` CPIs |
| 3      | `id`            | `u64`         | Per-admin vault id                                        |
| 11     | `admin`         | `[u8; 32]`    | The only key that can withdraw or change limits           |
| 43     | `mint`          | `[u8; 32]`    | SPL Token mint guarded by this vault                      |
| 75     | `token_account` | `[u8; 32]`    | Vault's canonical ATA for `mint`                          |
| 107    | `last_ts`       | `i64`         | `Clock::unix_timestamp` of the last refill                |
| 115    | `buckets`       | `[Bucket; 2]` | Two inline 32-byte rate-limit buckets                     |

Each 32-byte `Bucket`:

| Offset | Field         | Type  | Meaning                                               |
| ------ | ------------- | ----- | ----------------------------------------------------- |
| 0      | `capacity`    | `u64` | Maximum token base units withdrawable per window      |
| 8      | `window_secs` | `u64` | Seconds required to refill a full bucket from empty   |
| 16     | `available`   | `u64` | Token base units currently available to withdraw      |
| 24     | `carry`       | `u64` | Refill remainder (`capacity * elapsed % window_secs`) |

`load_mut` checks program ownership, exact length, discriminator, and version. `withdraw` also checks that `vault_token_account` matches the stored `token_account` address before signing the CPI.

| Instruction    | Data                                                  | Accounts                                                                                                                              |
| -------------- | ----------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| `0` initialize | `id: u64, cap0: u64, win0: u64, cap1: u64, win1: u64` | admin `[signer, writable]`, vault `[writable]`, mint, vault ATA `[writable]`, Token Program, Associated Token Program, System Program |
| `1` withdraw   | `amount: u64`                                         | admin `[signer]`, vault `[writable]`, vault ATA `[writable]`, destination token account `[writable]`, Token Program                   |
| `2` set_limits | `cap0: u64, win0: u64, cap1: u64, win1: u64`          | admin `[signer]`, vault `[writable]`                                                                                                  |

## How the token buckets refill

On every `withdraw` and `set_limits`, `Vault::refill_all` computes `elapsed = now - last_ts` once and refills each bucket in `u128` via `accrued = capacity * elapsed + carry`. Because `capacity`, `elapsed`, and `carry` are `u64` values (with `carry < window_secs`), the math never overflows `u128`.

- `accrued / window_secs` whole units are added to `available`.
- `accrued % window_secs` is saved in `carry`, so frequent withdrawals do not lose fractional refills to integer truncation.
- If a bucket reaches `capacity`, `available` caps at `capacity` and `carry` resets to `0`.
- If `Clock::unix_timestamp <= last_ts`, the refill is a no-op.
- `set_limits` refills both buckets under the old limits first, advances `last_ts`, clamps each bucket's `available` to its new `capacity`, and clears `carry`.

Refills are computed lazily on `withdraw` and `set_limits`, so no crank is needed. To compute the live maximum withdrawal off-chain without sending a transaction, read the vault, its ATA balance, and the `Clock` sysvar, then take the minimum across both buckets of `min(capacity, available + (capacity * max(0, clock_ts - last_ts) + carry) / window_secs)`, capped by the vault ATA's token balance.

## Errors

| Code | Name                 | Cause                                                                              |
| ---- | -------------------- | ---------------------------------------------------------------------------------- |
| 0    | `RateLimited`        | `withdraw` requested more than at least one bucket's current `available` allowance |
| 1    | `InvalidLimits`      | `initialize` or `set_limits` received a zero `capacity` or `window_secs`           |
| 2    | `InvalidAmount`      | `withdraw` with an amount of zero                                                  |
| 3    | `InvalidDestination` | `withdraw` with the vault's own ATA as the destination                             |

A signer other than the vault's admin gets `IncorrectAuthority`. A second `initialize` on the same vault gets `AccountAlreadyInitialized`. An account not owned by this program gets `InvalidAccountOwner`. Withdrawing more tokens than the vault ATA holds fails inside the SPL Token program with `InsufficientFunds`.

## Limits worth knowing

- The limit bounds how fast the admin key can drain the vault under normal operation. It does not protect against a compromised admin key on its own, because the same key can call `set_limits` and raise the limit at once. A production vault would put limit changes behind a separate authority or a timelock.
- `Clock::unix_timestamp` comes from validator votes, so it can drift from wall-clock time by a small amount. Treat the windows as approximate.
- `initialize` uses `CreateAccountAllowPrefund` for the vault PDA and `CreateIdempotent` for its ATA, so prefunding either address cannot block initialization.
- The vault's `admin` and `mint` are fixed at initialization, and the example targets classic SPL Token (not Token-2022). There is no instruction to close a vault.

## Run it

From `pinocchio/`:

```bash
pnpm install --frozen-lockfile
pnpm build-and-test
```

The tests run on LiteSVM and move its clock with `setClock` to drive refills.
