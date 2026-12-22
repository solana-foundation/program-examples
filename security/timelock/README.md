# Timelock

A timelock makes a sensitive action wait. The admin proposes it, everyone can see it on chain for a fixed delay, and only then can it run. The admin can cancel it while it waits. Users who disagree with a proposed change get time to react before it lands.

This example guards a vault of SOL. Each proposal is its own account and holds one of two actions: a withdrawal from the vault, or a change to the vault's delay.

## Flow

1. `initialize { id, delay }` creates a vault for an admin. `id` lets one admin run several vaults. `delay` is in seconds, from 1 second to 30 days.
2. Anyone funds the vault with a plain System Program transfer. There is no deposit instruction.
3. The admin proposes an action. Each proposal creates a new proposal account, paid for by the admin, with an ETA of the current `Clock::unix_timestamp` plus the vault's `delay`.
    - `propose_withdraw { amount }` proposes sending `amount` lamports to a destination.
    - `propose_set_delay { delay }` proposes a new delay, from 1 second to 30 days.
4. Once the clock reaches the ETA, anyone can `execute` the proposal. A withdrawal moves the lamports from the vault to the destination. A delay change replaces the vault's `delay`. The proposal account is then closed and its rent goes back to the admin.
5. Before it executes, the admin can `cancel` a proposal, which closes it the same way.

A vault can have any number of proposals waiting at once, and they execute in any order.

## Accounts

Both account types are PDAs owned by the program, so `execute` moves lamports by editing balances directly, without a System Program CPI.

| Account  | Seeds                         | Holds                                    |
| -------- | ----------------------------- | ---------------------------------------- |
| Vault    | `[b"vault", admin, id]`       | The SOL, the admin, the delay, a counter |
| Proposal | `[b"proposal", vault, index]` | One waiting action and its ETA           |

`id` and `index` are 8 little-endian bytes. `index` comes from the vault's `next_proposal` counter, which `propose_*` reads and increments, so every proposal of a vault gets a fresh address. A client reads the counter to derive the next proposal address.

Both `anchor/` and `pinocchio/` implement the same flow, PDA seeds, accounts and security checks.

In `anchor/`, `Vault` (56 bytes) and `Proposal` (89 bytes) are standard Anchor `#[account]` structs with 8-byte discriminators and Borsh serialization (`Action` is a Borsh enum).

In `pinocchio/`, `state/` reads both accounts zero-copy: each is a `#[repr(C)]` struct of `u8` and byte-array fields, so it has an alignment of 1 and is cast straight from the account bytes, with no copy in or out. Numbers are stored as little-endian byte arrays and read through accessors.

The Pinocchio vault's 50 bytes:

| Offset | Field           | Type       | Meaning                                                 |
| ------ | --------------- | ---------- | ------------------------------------------------------- |
| 0      | `discriminator` | `u8`       | Account type, always `1`                                |
| 1      | `version`       | `u8`       | Layout version, `1` for this layout                     |
| 2      | `admin`         | `[u8; 32]` | The only key that can propose or cancel                 |
| 34     | `delay`         | `i64`      | Seconds between a proposal and its ETA, at most 30 days |
| 42     | `next_proposal` | `u64`      | Index of the next proposal                              |

The Pinocchio proposal's 83 bytes:

| Offset | Field           | Type       | Meaning                                                       |
| ------ | --------------- | ---------- | ------------------------------------------------------------- |
| 0      | `discriminator` | `u8`       | Account type, always `2`                                      |
| 1      | `version`       | `u8`       | Layout version, `1` for this layout                           |
| 2      | `vault`         | `[u8; 32]` | The vault this proposal acts on                               |
| 34     | `eta`           | `i64`      | Earliest execution time                                       |
| 42     | `kind`          | `u8`       | `0` withdrawal, `1` delay change                              |
| 43     | `action_data`   | `[u8; 40]` | Action payload decoded by `kind` (unused trailing bytes zero) |

`action_data` holds `amount: u64` (bytes `0..8`) and `destination: [u8; 32]` (bytes `8..40`) for a withdrawal, or `delay: i64` (bytes `0..8`) for a delay change. `Proposal::action` decodes `kind` and `action_data` into an `Action` enum.

In `pinocchio/`, PDA seeds are derived and verified on creation (`initialize` and `propose_*`). Neither account signs CPIs after creation, so `load` checks program ownership, exact length, non-zero discriminator and version without re-deriving the PDA (no external actor can write non-zero bytes into an account owned by this program). A wrong length, discriminator, version or `kind` fails with `InvalidAccountData`.

| Instruction           | Data                  | Accounts                                                                                                      |
| --------------------- | --------------------- | ------------------------------------------------------------------------------------------------------------- |
| `0` initialize        | `id: u64, delay: i64` | admin `[signer, writable]`, vault `[writable]`, System Program                                                |
| `1` propose_withdraw  | `amount: u64`         | admin `[signer, writable]`, vault `[writable]`, proposal `[writable]`, destination, System Program            |
| `2` execute           | none                  | vault `[writable]`, proposal `[writable]`, admin `[writable]`, then destination `[writable]` for a withdrawal |
| `3` cancel            | none                  | admin `[signer, writable]`, vault, proposal `[writable]`                                                      |
| `4` propose_set_delay | `delay: i64`          | admin `[signer, writable]`, vault `[writable]`, proposal `[writable]`, System Program                         |

The one-byte tags in the table are Pinocchio's. Anchor takes the same arguments and accounts in the same order, but identifies each instruction by the 8-byte discriminator in the IDL that `anchor build` writes to `target/idl/timelock.json`. Its `execute` always takes the destination account: for a delay change, pass the program ID, which is how Anchor encodes an omitted optional account.

## Why `execute` needs no signature

The delay is the guard, not a signer. Once the admin proposes an action, its fields are fixed and public. Anyone can watch for the ETA and execute it, including a keeper bot, the recipient, or a user who wants it finished. If `execute` required the admin, the admin could hold an approved action back indefinitely and pick when it lands, so nobody could count on it landing. The ETA is the earliest time an action can run, not a guarantee that it will: the admin can still `cancel` after the ETA until someone executes it.

Because anyone can execute, `execute` takes the admin account only to refund the proposal's rent, and checks that it is the vault's admin. Otherwise the executor could pass their own account and keep the rent.

## Why a delay change waits too

The delay protects every other action, so changing it is itself a sensitive action. If the admin could set the delay directly, they could drop it to 1 second and withdraw everything before anyone reacts. `propose_set_delay` therefore waits out the current delay like a withdrawal. Proposals already waiting keep the ETA they were given, and the new delay applies from the next proposal.

## Why proposals are separate accounts

A proposal never changes after it is created: to change one, the admin cancels it and proposes again, and the new proposal waits the full delay. So watchers always see an action for the full delay before it can run. A proposal also records its vault, and `execute` and `cancel` check it, so a proposal for one vault can never act on another vault of the same admin.

Separate accounts also let several actions wait at once without sharing a slot. They are checked only when they execute, so the withdrawals waiting on a vault can add up to more than its balance. Each one fails with `BelowRentExemption` if the vault cannot cover it then.

## Errors

| Pinocchio | Anchor | Name                 | Cause                                                                       |
| --------- | ------ | -------------------- | --------------------------------------------------------------------------- |
| 0         | 6000   | `InvalidDelay`       | `initialize` or `propose_set_delay` got a delay outside 1 second to 30 days |
| 1         | 6001   | `NotReady`           | `execute` before the ETA                                                    |
| 2         | 6002   | `WrongDestination`   | `execute` with a destination other than the proposed one                    |
| 3         | 6003   | `BelowRentExemption` | `execute` would leave the vault below its rent-exempt minimum               |
| 4         | 6004   | `InvalidAmount`      | `propose_withdraw` with an amount of zero                                   |
| 5         | 6005   | `InvalidDestination` | `propose_withdraw` with the vault or the proposal as the destination        |
| 6         | 6006   | `WrongVault`         | `execute` or `cancel` with a proposal that belongs to another vault         |
| -         | 6007   | `Unauthorized`       | A signer or rent recipient other than the vault's admin                     |
| -         | 6008   | `UnexpectedAccount`  | `execute` with an account the action does not use                           |
| -         | 6009   | `ArithmeticOverflow` | The ETA or the proposal counter overflowed                                  |

In `pinocchio/`, a signer or rent recipient other than the vault's admin gets the built-in `IncorrectAuthority`, and a second `initialize` on the same vault gets `AccountAlreadyInitialized`. A proposal that was already executed or cancelled is closed, so `execute` and `cancel` fail on it with `InvalidAccountOwner` in `pinocchio/` and `AccountNotInitialized` in `anchor/`.

## Limits worth knowing

- `Clock::unix_timestamp` comes from validator votes, so it can drift from wall-clock time by a small amount. Choose delays measured in hours or days, not seconds.
- `initialize` and `propose_*` create their PDA with `CreateAccountAllowPrefund`, which still works when someone has already sent lamports to it. Plain `CreateAccount` would fail on a funded address, so anyone could block them by funding the address first. Both also refuse an account that already holds data.
- The delay is capped at 30 days. Without a cap a huge delay makes every proposal overflow, including the `propose_set_delay` that could lower it, so the funds would be stuck for good.
- Proposals do not expire: once the ETA passes, anyone can execute a proposal until the admin cancels it.
- The vault's `admin` is fixed at initialization, and the vault holds native SOL only (no SPL tokens).
- The vault's rent-exempt minimum always stays in it. This example has no instruction to close a vault.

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

Both test suites run on LiteSVM and advance the clock sysvar to cross the ETA.
