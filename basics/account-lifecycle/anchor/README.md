# Account lifecycle in Anchor

[Account lifecycle by framework](../README.md#find-your-example)

Follow one profile through [creation, resizing and closure](programs/account-lifecycle/src/lib.rs). Run the [Rust tests](programs/account-lifecycle/tests/lifecycle.rs) from this directory using the toolchain in `Anchor.toml`.

```sh
anchor build --ignore-keys
anchor test --skip-build --skip-local-validator --skip-deploy
```

## Account data

Call `create` with an address and a message. Use fictional data because account contents are public. The user funds a profile PDA derived from `[b"profile", user.key().as_ref()]`. The tests use `Profile::try_deserialize` to read back the signer, address and message.

## Realloc

Call `realloc` with a new message. Anchor resizes the profile to fit the message and preserves the address. The account needs 8 bytes for the discriminator, 32 for the user, 1 for the house number and 4 for each of the four string lengths, plus the UTF-8 bytes of the strings. Anchor charges the user for additional rent on growth and refunds the excess on shrink. The tests cover a multibyte character, a same-size edit and an empty message.

## Close account

Call `close` to return the remaining lamports to the user. Both `realloc` and `close` check the signer against the PDA seeds and the stored user. The tests account for transaction fees when checking the refund and verify that a second signer cannot resize or close the profile.

## Migration

The former `account-data`, `realloc` and `close-account` projects now use one program ID and a new account layout. Regenerate clients from `target/idl/account_lifecycle.json` and use `create`, `realloc` and `close`. Create a fresh profile under this program. Manage existing accounts with their original programs.
