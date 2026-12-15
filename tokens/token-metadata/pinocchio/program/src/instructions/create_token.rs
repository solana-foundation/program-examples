use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    AccountView, Address, ProgramResult,
};

use super::{stored_bump, MINT_SEED};
use crate::{
    metaplex::{create_metadata_cpi, Asset, Metadata, METADATA_CAPACITY},
    token::create_mint,
};

/// A wallet signs directly as mint and metadata update authority.
pub fn wallet(accounts: &mut [AccountView], args: &[u8]) -> ProgramResult {
    let [mint, authority, metadata, payer, system, _token, _metaplex] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    if !authority.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    let (&decimals, fields) = args.split_last().ok_or(ProgramError::InvalidInstructionData)?;
    let mut buffer = [0; METADATA_CAPACITY];
    let data = Metadata::parse(fields)?.encode(Asset::Plain, &mut buffer)?;
    create_mint(mint, payer, authority, decimals)?;
    create_metadata_cpi(metadata, mint, authority, payer, system, data, &[])
}

/// An initialized PDA signs instead. The next instruction mints the NFT and creates its edition.
pub fn with_pda(program_id: &Address, accounts: &mut [AccountView], args: &[u8]) -> ProgramResult {
    let [mint, authority, metadata, payer, system, _token, _metaplex] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let bump = [stored_bump(program_id, payer, authority)?];
    let seeds = [Seed::from(MINT_SEED), Seed::from(payer.address().as_ref()), Seed::from(&bump)];
    let mut buffer = [0; METADATA_CAPACITY];
    let data = Metadata::parse(args)?.encode(Asset::Plain, &mut buffer)?;
    create_mint(mint, payer, authority, 0)?;
    create_metadata_cpi(metadata, mint, authority, payer, system, data, &[Signer::from(&seeds)])
}
