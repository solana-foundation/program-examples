# Account lifecycle

The former `basics/account-data`, `basics/realloc` and `basics/close-account` examples now follow one profile from creation to closure. Choose one framework below and run all three steps from its directory. Each project has its own program and tests.

## Find your example

| Former folder under `basics/` | Anchor                                             | Pinocchio                                                    | Native Rust                                        |
| ----------------------------- | -------------------------------------------------- | ------------------------------------------------------------ | -------------------------------------------------- |
| `account-data`                | [Create and read](./anchor/README.md#account-data) | [Create and update](./pinocchio/README.md#account-data)      | [Create and read](./native/README.md#account-data) |
| `realloc`                     | [Resize the message](./anchor/README.md#realloc)   | [Resize fixed-length records](./pinocchio/README.md#realloc) | [Resize Borsh records](./native/README.md#realloc) |
| `close-account`               | [Close](./anchor/README.md#close-account)          | [Close](./pinocchio/README.md#close-account)                 | [Close](./native/README.md#close-account)          |

## Follow the balance

1. Create a profile for the signing user. Derive its program address from `[b"profile", user_public_key]` and the selected program ID.
2. Grow the profile and check how much the user pays to keep it rent-exempt. Shrink it and check the refund. Anchor changes the message, while Pinocchio and native Rust add a region and then replace the address with a work record.
3. Close the profile and check that the user receives its remaining lamports. The signer can create a fresh profile at the same address.

## Updating a client

Each framework uses its own instruction encoding and account layout. Start with a fresh profile under the new program ID. Use the original programs to manage any accounts you created with the separate examples.

[Back to the example catalog](../../README.md#basics)
