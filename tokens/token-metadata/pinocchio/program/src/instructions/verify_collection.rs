use pinocchio::{
    cpi::{invoke_signed, Seed, Signer},
    error::ProgramError,
    instruction::{InstructionAccount, InstructionView},
    AccountView, Address, ProgramResult,
};

use super::{authority_bump, COLLECTION_SEED};
use crate::metaplex::TOKEN_METADATA_PROGRAM_ID;

pub fn verify(program_id: &Address, accounts: &mut [AccountView]) -> ProgramResult {
    let [payer, mint_authority, metadata, collection_mint, collection_metadata, collection_master_edition, system_program, sysvar_instructions, token_metadata_program] =
        accounts
    else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let bump = [authority_bump(program_id, payer, mint_authority, COLLECTION_SEED)?];
    let seeds = [Seed::from(COLLECTION_SEED), Seed::from(payer.address().as_ref()), Seed::from(&bump)];
    let signers = [Signer::from(&seeds)];

    let data = [52, 1]; // Verify, CollectionV1
    let verify_accounts = [
        InstructionAccount::readonly_signer(mint_authority.address()),
        InstructionAccount::readonly(token_metadata_program.address()),
        InstructionAccount::writable(metadata.address()),
        InstructionAccount::readonly(collection_mint.address()),
        InstructionAccount::writable(collection_metadata.address()),
        InstructionAccount::readonly(collection_master_edition.address()),
        InstructionAccount::readonly(system_program.address()),
        InstructionAccount::readonly(sysvar_instructions.address()),
    ];
    let instruction =
        InstructionView { program_id: &TOKEN_METADATA_PROGRAM_ID, accounts: &verify_accounts, data: &data };

    invoke_signed(
        &instruction,
        &[
            *mint_authority,
            *token_metadata_program,
            *metadata,
            *collection_mint,
            *collection_metadata,
            *collection_master_edition,
            *system_program,
            *sysvar_instructions,
        ],
        &signers,
    )
}
