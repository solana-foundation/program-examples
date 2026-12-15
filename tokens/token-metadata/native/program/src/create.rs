use crate::{authority, mpl_util, Metadata};
use solana_account_info::AccountInfo;
use solana_cpi::{invoke, invoke_signed};
use solana_program_error::{ProgramError, ProgramResult};
use solana_program_pack::Pack;
use solana_pubkey::Pubkey;
use solana_system_interface::{instruction as system, program::ID as SYSTEM_ID};
use solana_sysvar::{rent::Rent, Sysvar};
use spl_token_interface::{instruction as token, state::Mint};

pub enum Authority {
    Wallet(u8),
    Pda,
}

pub fn create_mint(program_id: &Pubkey, accounts: &[AccountInfo], info: Metadata, mode: Authority) -> ProgramResult {
    let [mint, authority, metadata, payer, rent, system_program, token_program, metaplex] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    if system_program.key != &SYSTEM_ID
        || token_program.key != &spl_token_interface::ID
        || metaplex.key != &mpl_util::TOKEN_METADATA_PROGRAM_ID
    {
        return Err(ProgramError::IncorrectProgramId);
    }
    if info.name.len() > 32 || info.symbol.len() > 10 || info.uri.len() > 200 {
        return Err(ProgramError::InvalidInstructionData);
    }

    let bump;
    let (decimals, seeds): (u8, &[&[&[u8]]]) = match mode {
        Authority::Wallet(decimals) => {
            if !authority.is_signer {
                return Err(ProgramError::MissingRequiredSignature);
            }
            (decimals, &[])
        }
        Authority::Pda => {
            bump = [authority::checked_bump(program_id, authority, payer)?];
            (0, &[&[authority::PREFIX, payer.key.as_ref(), &bump]])
        }
    };

    invoke(
        &system::create_account(
            payer.key,
            mint.key,
            Rent::get()?.minimum_balance(Mint::LEN),
            Mint::LEN as u64,
            token_program.key,
        ),
        &[payer.clone(), mint.clone(), system_program.clone()],
    )?;
    invoke(
        &token::initialize_mint(token_program.key, mint.key, authority.key, Some(authority.key), decimals)?,
        &[mint.clone(), rent.clone(), token_program.clone()],
    )?;

    // An empty seed list uses the wallet signature already present on the transaction.
    invoke_signed(
        &mpl_util::create_metadata_account_v3(metadata.key, mint.key, authority.key, payer.key, info),
        accounts,
        seeds,
    )
}
