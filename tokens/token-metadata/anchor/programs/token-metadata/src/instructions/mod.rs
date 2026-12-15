pub mod nft;
pub mod pda;
pub mod verify_collection;
pub mod wallet;

pub use nft::*;
pub use pda::*;
pub use verify_collection::*;
pub use wallet::*;

use anchor_lang::prelude::*;
use anchor_spl::metadata::{create_metadata_accounts_v3, mpl_token_metadata::types::DataV2, CreateMetadataAccountsV3};

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct TokenInfo {
    pub name: String,
    pub symbol: String,
    pub uri: String,
}

/// Wallet and PDA mints use identical immutable metadata, but sign the CPI differently.
fn create_metadata<'info>(
    ctx: CpiContext<'_, '_, '_, 'info, CreateMetadataAccountsV3<'info>>,
    info: TokenInfo,
) -> Result<()> {
    let data = DataV2 {
        name: info.name,
        symbol: info.symbol,
        uri: info.uri,
        seller_fee_basis_points: 0,
        creators: None,
        collection: None,
        uses: None,
    };
    create_metadata_accounts_v3(ctx, data, false, true, None)
}
