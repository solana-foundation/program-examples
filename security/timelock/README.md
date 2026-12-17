# Timelock

A timelock makes a sensitive action wait. The admin proposes it, everyone can see it on chain for a fixed delay, and only then can it run. The admin can cancel it while it waits. Users who disagree with a proposed change get time to react before it lands.

In this example the sensitive action is a SOL withdrawal from a vault account that the program owns.

## Flow

1. `initialize { id, delay }` creates a timelock account for an admin. `id` lets one admin run several timelocks, each with its own delay and pending withdrawal. `delay` is in seconds, from 1 second to 30 days.
2. Anyone funds the timelock with a plain System Program transfer. There is no deposit instruction.
3. `propose { amount }` records a pending withdrawal of `amount` lamports to a destination. Its ETA is the current `Clock::unix_timestamp` plus `delay`.
4. `execute` sends the lamports to the destination once the clock reaches the ETA, then clears the pending withdrawal.
5. `cancel` clears the pending withdrawal before it executes.

## Accounts

The timelock account is a PDA derived from `[b"timelock", admin, id]`, with `id` as 8 little-endian bytes. The program owns it, so `execute` moves lamports by editing balances directly, without a System Program CPI. Its 97 bytes are laid out little-endian:

| Offset | Field         | Type       | Meaning                                                  |
| ------ | ------------- | ---------- | -------------------------------------------------------- |
| 0      | `admin`       | `[u8; 32]` | The only key that can propose or cancel                  |
| 32     | `id`          | `u64`      | Picks this timelock among the admin's timelocks          |
| 40     | `delay`       | `i64`      | Seconds between a proposal and its ETA, at most 30 days  |
| 48     | `eta`         | `i64`      | Earliest execution time, `0` when no proposal is pending |
| 56     | `amount`      | `u64`      | Lamports to withdraw                                     |
| 64     | `destination` | `[u8; 32]` | The only account `execute` will pay                      |
| 96     | `bump`        | `u8`       | PDA bump                                                 |

`state.rs` reads the pending fields as `Option<Pending>`, so `execute` and `cancel` never compare `eta` to zero themselves. `propose` refuses an ETA of zero or less so that it can never be written by accident.

| Instruction    | Data                  | Accounts                                                          |
| -------------- | --------------------- | ----------------------------------------------------------------- |
| `0` initialize | `id: u64, delay: i64` | admin `[signer, writable]`, timelock `[writable]`, System Program |
| `1` propose    | `amount: u64`         | admin `[signer]`, timelock `[writable]`, destination              |
| `2` execute    | none                  | timelock `[writable]`, destination `[writable]`                   |
| `3` cancel     | none                  | admin `[signer]`, timelock `[writable]`                           |

`propose`, `execute` and `cancel` each check that the program owns the timelock account and that its address matches the PDA from the stored admin, id and bump.

## Why `execute` needs no signature

The delay is the guard, not a signer. Once the admin proposes a withdrawal, its amount and destination are fixed and public. Anyone can watch for the ETA and execute it, including a keeper bot, the recipient, or a user who wants it finished. If `execute` required the admin, the admin could hold an approved withdrawal back indefinitely and pick when it lands, so a recipient could never count on it landing. The ETA is the earliest time a withdrawal can run, not a guarantee that it will: the admin can still `cancel` after the ETA until someone executes it.

## Why `propose` refuses to overwrite

Each timelock has one pending slot. An admin who needs several withdrawals in flight uses several timelocks. If a second proposal replaced the first and kept its ETA, the admin could propose a harmless withdrawal, wait until users stop watching, then swap in a different amount or destination just before the ETA. Refusing to overwrite closes that hole and keeps the rule simple: to change a proposal the admin must `cancel` it and propose again. The two can share one transaction, but the new ETA starts from that moment, so watchers always get the full delay to react.

## Errors

| Code | Name                 | Cause                                                            |
| ---- | -------------------- | ---------------------------------------------------------------- |
| 0    | `InvalidDelay`       | `initialize` got a delay outside 1 second to 30 days             |
| 1    | `AlreadyPending`     | `propose` while another withdrawal is pending                    |
| 2    | `NoPending`          | `execute` or `cancel` with nothing pending                       |
| 3    | `NotReady`           | `execute` before the ETA                                         |
| 4    | `WrongDestination`   | `execute` with a destination other than the proposed one         |
| 5    | `BelowRentExemption` | `execute` would leave the timelock below its rent-exempt minimum |
| 6    | `InvalidAmount`      | `propose` with an amount of zero                                 |
| 7    | `InvalidDestination` | `propose` with the timelock itself as the destination            |

A signer other than the stored admin gets the built-in `IncorrectAuthority`, and a second `initialize` on the same timelock gets `AccountAlreadyInitialized`.

## Limits worth knowing

- `Clock::unix_timestamp` comes from validator votes, so it can drift from wall-clock time by a small amount. Choose delays measured in hours or days, not seconds.
- `initialize` refuses an account that already holds data, then creates the PDA with `CreateAccountAllowPrefund`, which still works when someone has already sent lamports to it. Plain `CreateAccount` would fail on a funded address, so anyone could block `initialize` for an admin by funding it first.
- The delay is capped at 30 days. Without a cap a huge delay makes every `propose` overflow, and since the delay cannot change, the funds would be stuck for good.
- The rent-exempt minimum always stays in the timelock. This example has no instruction to close it.

## Run it

From `pinocchio/`:

```bash
pnpm install --frozen-lockfile
pnpm build-and-test
```

The tests run on LiteSVM and move its clock with `setClock` to cross the ETA.
