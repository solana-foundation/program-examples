use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    AccountView, Address, ProgramResult,
};

use super::{stored_bump, MINT_SEED};
use crate::{metaplex::create_master_edition_cpi, token::mint_one};

pub fn mint(program_id: &Address, accounts: &mut [AccountView]) -> ProgramResult {
    let [mint, metadata, edition, authority, destination, payer, system, token, _ata, _metaplex] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let bump = [stored_bump(program_id, payer, authority)?];
    let seeds = [Seed::from(MINT_SEED), Seed::from(payer.address().as_ref()), Seed::from(&bump)];
    let signers = [Signer::from(&seeds)];

    mint_one(mint, payer, authority, destination, system, token, &signers)?;
    // Allow one printed edition, as in the standalone PDA mint example.
    create_master_edition_cpi(edition, mint, authority, payer, metadata, token, system, 1, &signers)
}
