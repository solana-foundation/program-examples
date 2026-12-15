use crate::{authority, mpl_util};
use solana_account_info::AccountInfo;
use solana_cpi::{invoke, invoke_signed};
use solana_program_error::{ProgramError, ProgramResult};
use solana_pubkey::Pubkey;
use solana_system_interface::program::ID as SYSTEM_ID;
use spl_associated_token_account_interface as ata;
use spl_token_interface::instruction as token;

pub fn mint_nft(program_id: &Pubkey, accounts: &[AccountInfo]) -> ProgramResult {
    let [mint, metadata, edition, authority, destination, payer, _rent, system_program, token_program, associated_program, metaplex] =
        accounts
    else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    let bump = authority::checked_bump(program_id, authority, payer)?;
    let seeds: &[&[u8]] = &[authority::PREFIX, payer.key.as_ref(), &[bump]];
    if system_program.key != &SYSTEM_ID
        || token_program.key != &spl_token_interface::ID
        || associated_program.key != &ata::program::ID
        || metaplex.key != &mpl_util::TOKEN_METADATA_PROGRAM_ID
    {
        return Err(ProgramError::IncorrectProgramId);
    }

    // Idempotent creation also checks an existing account's owner and mint.
    let create =
        ata::instruction::create_associated_token_account_idempotent(payer.key, payer.key, mint.key, token_program.key);
    if destination.key != &create.accounts[1].pubkey {
        return Err(ProgramError::InvalidArgument);
    }
    invoke(&create, accounts)?;
    invoke_signed(
        &token::mint_to(token_program.key, mint.key, destination.key, authority.key, &[], 1)?,
        accounts,
        &[seeds],
    )?;

    // Transfer mint and freeze authority to the master edition, allowing one print.
    invoke_signed(
        &mpl_util::create_master_edition_v3(edition.key, mint.key, authority.key, payer.key, metadata.key, 1),
        accounts,
        &[seeds],
    )
}
