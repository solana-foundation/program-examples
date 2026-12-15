use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    AccountView, Address, ProgramResult,
};

use super::{authority_bump, COLLECTION_SEED};
use crate::{
    metaplex::{create_master_edition_cpi, create_metadata_cpi, Asset, Metadata, METADATA_CAPACITY},
    token::{create_mint, mint_one},
};

pub fn create_collection(program_id: &Address, accounts: &mut [AccountView]) -> ProgramResult {
    let [payer, mint, authority, metadata, edition, destination, system, token, _ata, _metaplex] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    let fields = Metadata { name: "DummyCollection", symbol: "DC", uri: "" };
    let mut buffer = [0; METADATA_CAPACITY];
    let data = fields.encode(Asset::Collection { creator: authority.address() }, &mut buffer)?;
    mint_asset(program_id, payer, mint, authority, metadata, edition, destination, system, token, data)
}

pub fn mint_member(program_id: &Address, accounts: &mut [AccountView]) -> ProgramResult {
    let [payer, mint, authority, metadata, edition, destination, collection, system, token, _ata, _metaplex] = accounts
    else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    // A reference alone does not prove membership. The collection authority verifies it separately.
    let fields = Metadata { name: "Mint Test", symbol: "YAY", uri: "" };
    let mut buffer = [0; METADATA_CAPACITY];
    let data =
        fields.encode(Asset::Member { creator: authority.address(), collection: collection.address() }, &mut buffer)?;
    mint_asset(program_id, payer, mint, authority, metadata, edition, destination, system, token, data)
}

#[allow(clippy::too_many_arguments)]
fn mint_asset(
    program_id: &Address,
    payer: &AccountView,
    mint: &mut AccountView,
    authority: &AccountView,
    metadata: &AccountView,
    edition: &AccountView,
    destination: &AccountView,
    system: &AccountView,
    token: &AccountView,
    data: &[u8],
) -> ProgramResult {
    let bump = [authority_bump(program_id, payer, authority, COLLECTION_SEED)?];
    let seeds = [Seed::from(COLLECTION_SEED), Seed::from(payer.address().as_ref()), Seed::from(&bump)];
    let signers = [Signer::from(&seeds)];

    create_mint(mint, payer, authority, 0)?;
    mint_one(mint, payer, authority, destination, system, token, &signers)?;
    create_metadata_cpi(metadata, mint, authority, payer, system, data, &signers)?;
    create_master_edition_cpi(edition, mint, authority, payer, metadata, token, system, 0, &signers)
}
