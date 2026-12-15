mod state;

use borsh::BorshDeserialize;
use solana_account_info::AccountInfo;
use solana_cpi::{invoke, invoke_signed};
use solana_program_entrypoint::entrypoint;
use solana_program_error::{ProgramError, ProgramResult};
use solana_pubkey::Pubkey;
use solana_system_interface::{instruction as system, program::ID as SYSTEM_ID};
use solana_sysvar::{rent::Rent, Sysvar};
use state::{Address, Profile, Region, Work};

entrypoint!(process_instruction);

#[derive(BorshDeserialize)]
enum Instruction {
    Create(Address),
    ReallocAddress(Region),
    ReallocWork(Work),
    Close,
}

fn process_instruction(program_id: &Pubkey, accounts: &[AccountInfo], data: &[u8]) -> ProgramResult {
    let [profile, user, system_program] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    if !user.is_signer {
        return Err(ProgramError::MissingRequiredSignature);
    }
    let (expected, bump) = Pubkey::find_program_address(&[b"profile", user.key.as_ref()], program_id);
    if profile.key != &expected {
        return Err(ProgramError::InvalidSeeds);
    }
    if system_program.key != &SYSTEM_ID {
        return Err(ProgramError::IncorrectProgramId);
    }

    let instruction = Instruction::try_from_slice(data).map_err(|_| ProgramError::InvalidInstructionData)?;
    if let Instruction::Create(address) = instruction {
        if profile.owner != &SYSTEM_ID || !profile.data_is_empty() {
            return Err(ProgramError::AccountAlreadyInitialized);
        }
        let bytes = borsh::to_vec(&Profile::Address(address))?;
        // A PDA can receive lamports before creation. Fund only the shortfall.
        fund_rent(accounts, bytes.len())?;
        let seeds: &[&[u8]] = &[b"profile", user.key.as_ref(), &[bump]];
        invoke_signed(&system::allocate(profile.key, bytes.len() as u64), accounts, &[seeds])?;
        invoke_signed(&system::assign(profile.key, program_id), accounts, &[seeds])?;
        profile.try_borrow_mut_data()?.copy_from_slice(&bytes);
        return Ok(());
    }

    if profile.owner != program_id {
        return Err(ProgramError::IllegalOwner);
    }
    if let Instruction::Close = instruction {
        refund(profile, user, profile.lamports())?;
        profile.resize(0)?;
        profile.assign(&SYSTEM_ID);
        return Ok(());
    }

    let current = Profile::try_from_slice(&profile.try_borrow_data()?)?;
    let next = match (current, instruction) {
        (Profile::Address(address), Instruction::ReallocAddress(region)) => Profile::Extended(address, region),
        (Profile::Extended(..), Instruction::ReallocWork(work)) => Profile::Work(work),
        _ => return Err(ProgramError::InvalidAccountData),
    };
    realloc(accounts, next)
}

fn realloc(accounts: &[AccountInfo], next: Profile) -> ProgramResult {
    let profile = &accounts[0];
    let bytes = borsh::to_vec(&next)?;
    if bytes.len() > profile.data_len() {
        fund_rent(accounts, bytes.len())?;
    } else if bytes.len() < profile.data_len() {
        let minimum = Rent::get()?.minimum_balance(bytes.len());
        refund(profile, &accounts[1], profile.lamports().saturating_sub(minimum))?;
    }
    profile.resize(bytes.len())?;
    profile.try_borrow_mut_data()?.copy_from_slice(&bytes);
    Ok(())
}

fn fund_rent(accounts: &[AccountInfo], size: usize) -> ProgramResult {
    let profile = &accounts[0];
    let user = &accounts[1];
    let needed = Rent::get()?.minimum_balance(size).saturating_sub(profile.lamports());
    if needed > 0 {
        invoke(&system::transfer(user.key, profile.key, needed), accounts)?;
    }
    Ok(())
}

// The program owns the profile, so it can return lamports directly.
fn refund(profile: &AccountInfo, user: &AccountInfo, amount: u64) -> ProgramResult {
    **profile.try_borrow_mut_lamports()? -= amount;
    **user.try_borrow_mut_lamports()? = user.lamports().checked_add(amount).ok_or(ProgramError::ArithmeticOverflow)?;
    Ok(())
}
