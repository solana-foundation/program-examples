# Rate limit

A rate limit caps how fast funds can leave a vault. The vault uses a token bucket: it starts full at `capacity` lamports, each withdrawal spends tokens, and tokens refill continuously at `capacity / window_secs` per second up to `capacity`. A burst can spend the full bucket at once, and after that withdrawals are paced by the refill rate.

This example guards a vault of SOL.

## Flow

1. `initialize { id, capacity, window_secs }` creates a vault for an admin with a full bucket. `id` lets one admin run several vaults. `capacity` and `window_secs` must both be nonzero.
2. Anyone funds the vault with a plain System Program transfer. There is no deposit instruction.
3. `withdraw { amount }` refills the bucket to the current `Clock::unix_timestamp`, spends `amount` tokens, and transfers `amount` lamports from the vault to `destination`.
4. `set_limits { capacity, window_secs }` refills the bucket under the old limits, then applies the new limits. Lowering `capacity` clamps the tokens already in the bucket.

## Accounts

The vault is a PDA owned by the program, so `withdraw` moves lamports by editing balances directly, without a System Program CPI.

| Account | Seeds                   | Holds                                        |
| ------- | ----------------------- | -------------------------------------------- |
| Vault   | `[b"vault", admin, id]` | The SOL, the admin, the limits, bucket state |

`id` is 8 little-endian bytes.

`state.rs` reads the vault zero-copy: it is a `#[repr(C)]` struct of `u8` and byte-array fields, so it has an alignment of 1 and is cast straight from the account bytes, with no copy in or out. Numbers are stored as little-endian byte arrays and read through accessors.

The vault's 74 bytes:

| Offset | Field           | Type       | Meaning                                                   |
| ------ | --------------- | ---------- | --------------------------------------------------------- |
| 0      | `discriminator` | `u8`       | Account type, always `1`                                  |
| 1      | `version`       | `u8`       | Layout version, `1` for this layout                       |
| 2      | `admin`         | `[u8; 32]` | The only key that can withdraw or change limits           |
| 34     | `capacity`      | `u64`      | Maximum lamports withdrawable per window (bucket ceiling) |
| 42     | `window_secs`   | `u64`      | Seconds required to refill a full bucket from empty       |
| 50     | `tokens`        | `u64`      | Lamports currently available to withdraw                  |
| 58     | `carry`         | `u64`      | Refill remainder (`capacity * elapsed % window_secs`)     |
| 66     | `last_ts`       | `i64`      | `Clock::unix_timestamp` of the last refill                |

PDA seeds are derived and verified on creation (`initialize`). The vault never signs CPIs after creation, so `load_mut` checks program ownership, exact length, non-zero discriminator, and version without re-deriving the PDA (no external actor can write non-zero bytes into an account owned by this program). A wrong length, discriminator, or version fails with `InvalidAccountData`.

| Instruction    | Data                                       | Accounts                                                       |
| -------------- | ------------------------------------------ | -------------------------------------------------------------- |
| `0` initialize | `id: u64, capacity: u64, window_secs: u64` | admin `[signer, writable]`, vault `[writable]`, System Program |
| `1` withdraw   | `amount: u64`                              | admin `[signer]`, vault `[writable]`, destination `[writable]` |
| `2` set_limits | `capacity: u64, window_secs: u64`          | admin `[signer]`, vault `[writable]`                           |

## How the token bucket refills

On every `withdraw` and `set_limits`, `Vault::refill` computes `accrued = capacity * elapsed + carry` in `u128`. Because `capacity`, `elapsed`, and `carry` are `u64` values (with `carry < window_secs`), the product plus remainder is at most `2^128 - 2^64 - 1`, so the math never overflows `u128`.

- `accrued / window_secs` whole tokens are added to the bucket.
- `accrued % window_secs` is saved in `carry`, so frequent withdrawals do not lose fractional refills to integer truncation.
- If the bucket reaches `capacity`, `tokens` caps at `capacity` and `carry` resets to `0`.
- If `Clock::unix_timestamp <= last_ts`, the refill is a no-op.
- `set_limits` refills under the old limits first, advances `last_ts`, clamps `tokens` to the new `capacity`, and clears `carry` because it was denominated in the old window.

Refills are computed lazily on `withdraw` and `set_limits`, so no crank is needed. To compute the live maximum withdrawal off-chain without sending a transaction, read the vault and the `Clock` sysvar and calculate `min(capacity, tokens + (capacity * max(0, clock_ts - last_ts) + carry) / window_secs)`, capped by `vault_lamports - rent_minimum`.

## Errors

| Code | Name                 | Cause                                                                    |
| ---- | -------------------- | ------------------------------------------------------------------------ |
| 0    | `RateLimited`        | `withdraw` requested more lamports than tokens currently in the bucket   |
| 1    | `InvalidLimits`      | `initialize` or `set_limits` received a zero `capacity` or `window_secs` |
| 2    | `BelowRentExemption` | `withdraw` would leave the vault below its rent-exempt minimum           |
| 3    | `InvalidAmount`      | `withdraw` with an amount of zero                                        |
| 4    | `InvalidDestination` | `withdraw` with the vault itself as the destination                      |

A signer other than the vault's admin gets the built-in `IncorrectAuthority`. A second `initialize` on the same vault gets `AccountAlreadyInitialized`. An account not owned by this program gets `InvalidAccountOwner`.

## Limits worth knowing

- The limit bounds how fast the admin key can drain the vault under normal operation. It does not protect against a compromised admin key on its own, because the same key can call `set_limits` and raise the limit at once. A production vault would put limit changes behind a separate authority or a timelock.
- `Clock::unix_timestamp` comes from validator votes, so it can drift from wall-clock time by a small amount. Treat the window as approximate.
- `initialize` creates the vault PDA with `CreateAccountAllowPrefund`, which still works when someone has already sent lamports to it. Plain `CreateAccount` would fail on a funded address, so anyone could block initialization by funding the address first. It also refuses an account that already holds data.
- The vault's `admin` is fixed at initialization, and the vault holds native SOL only (no SPL tokens).
- The vault's rent-exempt minimum always stays in it. This example has no instruction to close a vault.

## Run it

From `pinocchio/`:

```bash
pnpm install --frozen-lockfile
pnpm build-and-test
```

The tests run on LiteSVM and move its clock with `setClock` to drive refills.
