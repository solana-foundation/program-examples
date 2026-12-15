mod authority;
mod create;
mod mint;
mod mpl_util;

use borsh::BorshDeserialize;
use solana_account_info::AccountInfo;
use solana_program_entrypoint::entrypoint;
use solana_program_error::{ProgramError, ProgramResult};
use solana_pubkey::Pubkey;

entrypoint!(process_instruction);

#[derive(BorshDeserialize)]
struct Metadata {
    name: String,
    symbol: String,
    uri: String,
}

#[derive(BorshDeserialize)]
enum Instruction {
    CreateWalletMint(Metadata, u8),
    InitAuthority,
    CreatePdaMint(Metadata),
    MintNft,
}

fn process_instruction(program_id: &Pubkey, accounts: &[AccountInfo], data: &[u8]) -> ProgramResult {
    let instruction = Instruction::try_from_slice(data).map_err(|_| ProgramError::InvalidInstructionData)?;
    match instruction {
        Instruction::CreateWalletMint(metadata, decimals) => {
            create::create_mint(program_id, accounts, metadata, create::Authority::Wallet(decimals))
        }
        Instruction::InitAuthority => authority::init(program_id, accounts),
        Instruction::CreatePdaMint(metadata) => {
            create::create_mint(program_id, accounts, metadata, create::Authority::Pda)
        }
        Instruction::MintNft => mint::mint_nft(program_id, accounts),
    }
}
