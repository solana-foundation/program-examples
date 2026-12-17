# Timelock

A timelock makes a sensitive action wait. The admin proposes it, everyone can see it on chain for a fixed delay, and only then can it run. The admin can cancel it while it waits. Users who disagree with a proposed change get time to react before it lands.

This example has two kinds of sensitive action: a SOL withdrawal from a vault account that the program owns, and a change to the timelock's own delay.

## Flow

1. `initialize { id, delay }` creates a timelock account for an admin. `id` lets one admin run several timelocks, each with its own delay and pending action. `delay` is in seconds, from 1 second to 30 days.
2. Anyone funds the timelock with a plain System Program transfer. There is no deposit instruction.
3. The admin proposes one action. Its ETA is the current `Clock::unix_timestamp` plus `delay`.
    - `propose_withdraw { amount }` records a withdrawal of `amount` lamports to a destination.
    - `propose_set_delay { delay }` records a new delay, from 1 second to 30 days.
4. `execute` runs the action once the clock reaches the ETA, then clears it. A withdrawal sends the lamports to the destination. A delay change replaces `delay`, so the next proposal waits the new delay.
5. `cancel` clears the pending action before it executes.

## Accounts

The timelock account is a PDA derived from `[b"timelock", admin, id]`, with `id` as 8 little-endian bytes. The program owns it, so `execute` moves lamports by editing balances directly, without a System Program CPI. `state.rs` reads it zero-copy: `Timelock` is a `#[repr(C)]` struct of `u8` and byte-array fields, so it has an alignment of 1 and is cast straight from the account bytes, with no copy in or out. Numbers are stored as little-endian byte arrays and read through accessors. Its 108 bytes are laid out as:

| Offset | Field           | Type       | Meaning                                                  |
| ------ | --------------- | ---------- | -------------------------------------------------------- |
| 0      | `discriminator` | `u8`       | Account type, always `1`                                 |
| 1      | `version`       | `u8`       | Layout version, `1` for this layout                      |
| 2      | `bump`          | `u8`       | PDA bump                                                 |
| 3      | `admin`         | `[u8; 32]` | The only key that can propose or cancel                  |
| 35     | `id`            | `u64`      | Picks this timelock among the admin's timelocks          |
| 43     | `delay`         | `i64`      | Seconds between a proposal and its ETA, at most 30 days  |
| 51     | `eta`           | `i64`      | Earliest execution time, `0` when no proposal is pending |
| 59     | `kind`          | `u8`       | `0` withdrawal, `1` delay change                         |
| 60     | `amount`        | `u64`      | Withdrawal: lamports to withdraw                         |
| 68     | `destination`   | `[u8; 32]` | Withdrawal: the only account `execute` will pay          |
| 100    | `new_delay`     | `i64`      | Delay change: the delay to apply                         |

The fields of the action that is not pending stay zero. `Timelock::pending` turns the pending fields into `Option<Pending>`, whose `action` is an `Action` enum with one variant per kind, so `execute` and `cancel` never compare `eta` to zero themselves. An unknown `kind`, discriminator or version fails with `InvalidAccountData`. Proposing refuses an ETA of zero or less so that it can never be written by accident.

| Instruction           | Data                  | Accounts                                                                   |
| --------------------- | --------------------- | -------------------------------------------------------------------------- |
| `0` initialize        | `id: u64, delay: i64` | admin `[signer, writable]`, timelock `[writable]`, System Program          |
| `1` propose_withdraw  | `amount: u64`         | admin `[signer]`, timelock `[writable]`, destination                       |
| `2` execute           | none                  | timelock `[writable]`, then destination `[writable]` for a withdrawal only |
| `3` cancel            | none                  | admin `[signer]`, timelock `[writable]`                                    |
| `4` propose_set_delay | `delay: i64`          | admin `[signer]`, timelock `[writable]`                                    |

Every instruction after `initialize` checks that the program owns the timelock account, that its discriminator and version match, and that its address matches the PDA from the stored admin, id and bump.

## Why `execute` needs no signature

The delay is the guard, not a signer. Once the admin proposes an action, its fields are fixed and public. Anyone can watch for the ETA and execute it, including a keeper bot, the recipient, or a user who wants it finished. If `execute` required the admin, the admin could hold an approved action back indefinitely and pick when it lands, so nobody could count on it landing. The ETA is the earliest time an action can run, not a guarantee that it will: the admin can still `cancel` after the ETA until someone executes it.

## Why a delay change waits too

The delay protects every other action, so changing it is itself a sensitive action. If the admin could set the delay directly, they could drop it to 1 second and withdraw everything before anyone reacts. `propose_set_delay` therefore waits out the current delay like a withdrawal. A pending withdrawal keeps the ETA it was given when proposed, and the new delay applies from the next proposal.

## Why proposing refuses to overwrite

Each timelock has one pending slot, shared by both kinds of action. An admin who needs several actions in flight uses several timelocks. If a second proposal replaced the first and kept its ETA, the admin could propose a harmless action, wait until users stop watching, then swap in a different amount, destination or delay just before the ETA. Refusing to overwrite closes that hole and keeps the rule simple: to change a proposal the admin must `cancel` it and propose again. The two can share one transaction, but the new ETA starts from that moment, so watchers always get the full delay to react.

## Errors

| Code | Name                 | Cause                                                                       |
| ---- | -------------------- | --------------------------------------------------------------------------- |
| 0    | `InvalidDelay`       | `initialize` or `propose_set_delay` got a delay outside 1 second to 30 days |
| 1    | `AlreadyPending`     | proposing while another action is pending                                   |
| 2    | `NoPending`          | `execute` or `cancel` with nothing pending                                  |
| 3    | `NotReady`           | `execute` before the ETA                                                    |
| 4    | `WrongDestination`   | `execute` with a destination other than the proposed one                    |
| 5    | `BelowRentExemption` | `execute` would leave the timelock below its rent-exempt minimum            |
| 6    | `InvalidAmount`      | `propose_withdraw` with an amount of zero                                   |
| 7    | `InvalidDestination` | `propose_withdraw` with the timelock itself as the destination              |

A signer other than the stored admin gets the built-in `IncorrectAuthority`, and a second `initialize` on the same timelock gets `AccountAlreadyInitialized`.

## Limits worth knowing

- `Clock::unix_timestamp` comes from validator votes, so it can drift from wall-clock time by a small amount. Choose delays measured in hours or days, not seconds.
- `initialize` refuses an account that already holds data, then creates the PDA with `CreateAccountAllowPrefund`, which still works when someone has already sent lamports to it. Plain `CreateAccount` would fail on a funded address, so anyone could block `initialize` for an admin by funding it first.
- The delay is capped at 30 days. Without a cap a huge delay makes every proposal overflow, including the `propose_set_delay` that could lower it, so the funds would be stuck for good.
- The rent-exempt minimum always stays in the timelock. This example has no instruction to close it.

## Run it

From `pinocchio/`:

```bash
pnpm install --frozen-lockfile
pnpm build-and-test
```

The tests run on LiteSVM and move its clock with `setClock` to cross the ETA.
