use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    sysvars::{clock::Clock, Sysvar},
    AccountView, Address, ProgramResult,
};
use pinocchio_associated_token_account::instructions::CreateIdempotent;
use pinocchio_system::instructions::CreateAccountAllowPrefund;
use pinocchio_token::state::Mint;

use crate::state::{BucketKind, BucketLimit, Vault, BUCKET_COUNT};

const BUCKET_LIMIT_LEN: usize = 17;
const INIT_DATA_LEN: usize = 8 + BUCKET_COUNT * BUCKET_LIMIT_LEN;

fn parse_limit(data: &[u8]) -> Result<BucketLimit, ProgramError> {
    let kind = BucketKind::from_u8(data[0]).ok_or(ProgramError::InvalidInstructionData)?;
    let capacity = u64::from_le_bytes(data[1..9].try_into().map_err(|_| ProgramError::InvalidInstructionData)?);
    let window_secs = u64::from_le_bytes(data[9..17].try_into().map_err(|_| ProgramError::InvalidInstructionData)?);
    Ok(BucketLimit { kind, capacity, window_secs })
}

pub fn initialize(program_id: &Address, accounts: &mut [AccountView], data: &[u8]) -> ProgramResult {
    if data.len() != INIT_DATA_LEN {
        return Err(ProgramError::InvalidInstructionData);
    }
    let id = u64::from_le_bytes(data[0..8].try_into().map_err(|_| ProgramError::InvalidInstructionData)?);
    let limits =
        [parse_limit(&data[8..8 + BUCKET_LIMIT_LEN])?, parse_limit(&data[8 + BUCKET_LIMIT_LEN..INIT_DATA_LEN])?];
    let [admin, vault_account, mint, vault_token_account, token_program, associated_token_program, system_program] =
        accounts
    else {
        return Err(if accounts.len() < 7 {
            ProgramError::NotEnoughAccountKeys
        } else {
            ProgramError::InvalidArgument
        });
    };

    if !admin.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }
    if token_program.address() != &pinocchio_token::ID
        || associated_token_program.address() != &pinocchio_associated_token_account::ID
        || !pinocchio_system::check_id(system_program.address())
    {
        return Err(ProgramError::IncorrectProgramId);
    }

    Vault::check_limits(&limits)?;

    if !Mint::from_account_view(mint)?.is_initialized() {
        return Err(ProgramError::InvalidAccountData);
    }

    let id_bytes = id.to_le_bytes();
    let (vault_pda, bump) =
        Address::find_program_address(&[Vault::SEED_PREFIX, admin.address().as_ref(), &id_bytes], program_id);
    if vault_account.address() != &vault_pda {
        return Err(ProgramError::InvalidSeeds);
    }
    if !vault_account.is_data_empty() {
        return Err(ProgramError::AccountAlreadyInitialized);
    }

    let bump_bytes = [bump];
    let seeds = [
        Seed::from(Vault::SEED_PREFIX),
        Seed::from(admin.address().as_ref()),
        Seed::from(&id_bytes),
        Seed::from(&bump_bytes),
    ];

    CreateAccountAllowPrefund::with_minimum_balance(admin, vault_account, Vault::LEN as u64, program_id, None)?
        .invoke_signed(&[Signer::from(&seeds)])?;

    CreateIdempotent {
        funding_account: admin,
        account: vault_token_account,
        wallet: vault_account,
        mint,
        system_program,
        token_program,
    }
    .invoke()?;

    let now = Clock::get()?.unix_timestamp;
    Vault::init_mut(vault_account)?.init(
        bump,
        id,
        *admin.address().as_array(),
        *mint.address().as_array(),
        &limits,
        now,
    );

    Ok(())
}
