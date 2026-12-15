#![no_std]

mod instructions;
mod metaplex;
mod token;

use pinocchio::{entrypoint, error::ProgramError, nostd_panic_handler, AccountView, Address, ProgramResult};

use instructions::*;

entrypoint!(process_instruction);
nostd_panic_handler!();

fn process_instruction(program_id: &Address, accounts: &mut [AccountView], data: &[u8]) -> ProgramResult {
    match data {
        [0, args @ ..] => create_token::wallet(accounts, args),
        [1, bump] => init_authority::init(program_id, accounts, *bump),
        [2, args @ ..] => create_token::with_pda(program_id, accounts, args),
        [3] => mint_nft::mint(program_id, accounts),
        [4] => collection::create_collection(program_id, accounts),
        [5] => collection::mint_member(program_id, accounts),
        [6] => verify_collection::verify(program_id, accounts),
        _ => Err(ProgramError::InvalidInstructionData),
    }
}
