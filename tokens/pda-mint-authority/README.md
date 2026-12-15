# PDA mint authority

The runnable examples moved to [token metadata](../token-metadata/README.md#pda-mint-authority). Choose a framework and run the commands from its directory.

- [Anchor](../token-metadata/anchor/README.md#pda-mint-authority) stores the admin allowed to request tokens from a shared mint.
- [Pinocchio](../token-metadata/pinocchio/README.md#pda-mint-authority) and [native Rust](../token-metadata/native/README.md#pda-mint-authority) derive a mint authority for each payer. Follow the tests from initialization through NFT issuance.

A program-derived address (PDA) has no private key. The program checks the caller and uses its PDA seeds to sign the cross-program invocation. Compare this with the [wallet mint example](../token-metadata/README.md#create-token).
