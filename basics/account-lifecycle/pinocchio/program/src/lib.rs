#![no_std]

mod instructions;

use pinocchio::{entrypoint, error::ProgramError, nostd_panic_handler, AccountView, Address, ProgramResult};

use instructions::*;

entrypoint!(process_instruction);
nostd_panic_handler!();

fn process_instruction(program_id: &Address, accounts: &mut [AccountView], data: &[u8]) -> ProgramResult {
    let [profile, user, system] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    if !user.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }
    if !pinocchio_system::check_id(system.address()) {
        return Err(ProgramError::IncorrectProgramId);
    }

    // Only the signer whose key was used to derive this profile may change it.
    let (expected, bump) = Address::find_program_address(&[PROFILE_SEED, user.address().as_ref()], program_id);
    if profile.address() != &expected {
        return Err(ProgramError::InvalidSeeds);
    }

    let (&tag, payload) = data.split_first().ok_or(ProgramError::InvalidInstructionData)?;
    if tag != 0 && !profile.owned_by(program_id) {
        return Err(ProgramError::IllegalOwner);
    }

    match tag {
        0 if payload.len() == ADDRESS_LEN => create(program_id, profile, user, bump, payload),
        1 if payload.len() == ADDRESS_LEN => update(profile, payload),
        2 if payload.len() == REGION_LEN => grow(profile, user, payload),
        3 if payload.len() == WORK_LEN => shrink(profile, user, payload),
        4 if payload.is_empty() => close(profile, user),
        _ => Err(ProgramError::InvalidInstructionData),
    }
}
