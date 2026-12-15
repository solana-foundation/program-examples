# Create an SPL token

The runnable examples moved to [token metadata](../token-metadata/README.md#create-token). Choose a framework and run the commands from its directory.

[Anchor](../token-metadata/anchor/README.md#create-token) · [Pinocchio](../token-metadata/pinocchio/README.md#create-token) · [Native Rust](../token-metadata/native/README.md#create-token)

## How decimals work

The mint stores the number of decimal places. With nine decimals, one whole token equals 1,000,000,000 base units. With zero decimals, each base unit represents one whole token. Creating a zero-decimal mint alone does not issue an NFT.

## Mint and metadata

1. Create a mint account and fund its rent-exempt balance.
2. Initialize the mint with its decimals and authorities. The mint tracks the total supply.
3. Create a separate Metaplex metadata account for the mint. It records a name, symbol and URI. The URI can point to a JSON document that includes the image URL.

To see how a program signs for a mint, continue to [PDA mint authority](../token-metadata/README.md#pda-mint-authority).
