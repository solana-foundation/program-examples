use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    sysvars::{clock::Clock, Sysvar},
    AccountView, Address, ProgramResult,
};
use pinocchio_associated_token_account::instructions::CreateIdempotent;
use pinocchio_system::instructions::CreateAccountAllowPrefund;
use pinocchio_token::state::Mint;

use crate::{
    state::{BucketLimit, Vault, BUCKET_COUNT},
    util::read_u64,
};

const INIT_DATA_LEN: usize = 8 + BUCKET_COUNT * BucketLimit::LEN;

pub fn initialize(program_id: &Address, accounts: &mut [AccountView], data: &[u8]) -> ProgramResult {
    if data.len() != INIT_DATA_LEN {
        return Err(ProgramError::InvalidInstructionData);
    }
    let id = read_u64(&data[0..8])?;
    let limits = [
        BucketLimit::parse(&data[8..8 + BucketLimit::LEN])?,
        BucketLimit::parse(&data[8 + BucketLimit::LEN..INIT_DATA_LEN])?,
    ];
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
