use solana_account_info::{next_account_info, AccountInfo};
use solana_cpi::invoke;
use solana_program_entrypoint::entrypoint;
use solana_program_error::{ProgramError, ProgramResult};
use solana_pubkey::Pubkey;
use solana_system_interface::instruction as system;
use solana_sysvar::{rent::Rent, Sysvar};
use spl_token_2022_interface::{
    extension::{
        default_account_state::instruction::{initialize_default_account_state, update_default_account_state},
        transfer_fee::instruction::{initialize_transfer_fee_config, set_transfer_fee},
        ExtensionType,
    },
    instruction as token,
    state::{AccountState, Mint},
};

entrypoint!(process_instruction);

fn process_instruction(_program_id: &Pubkey, accounts: &[AccountInfo], data: &[u8]) -> ProgramResult {
    let [selector, decimals] = *data else {
        return Err(ProgramError::InvalidInstructionData);
    };
    // Match the corresponding Pinocchio selectors. The same list drives sizing and initialization.
    use ExtensionType::{DefaultAccountState, MintCloseAuthority, NonTransferable, TransferFeeConfig};
    let extensions: &[ExtensionType] = match selector {
        0 => &[DefaultAccountState],
        2 => &[MintCloseAuthority],
        3 => &[MintCloseAuthority, NonTransferable],
        4 => &[NonTransferable],
        6 => &[TransferFeeConfig],
        _ => return Err(ProgramError::InvalidInstructionData),
    };

    let iter = &mut accounts.iter();
    let mint = next_account_info(iter)?;
    let authority = next_account_info(iter)?;
    let close_authority =
        if extensions.contains(&MintCloseAuthority) { Some(next_account_info(iter)?.key) } else { None };
    let payer = next_account_info(iter)?;
    let rent = next_account_info(iter)?;
    let system_program = next_account_info(iter)?;
    let token_program = next_account_info(iter)?;
    if token_program.key != &spl_token_2022_interface::ID || system_program.key != &solana_system_interface::program::ID
    {
        return Err(ProgramError::IncorrectProgramId);
    }

    let space = ExtensionType::try_calculate_account_len::<Mint>(extensions)?;
    invoke(
        &system::create_account(
            payer.key,
            mint.key,
            Rent::get()?.minimum_balance(space),
            space as u64,
            token_program.key,
        ),
        &[payer.clone(), mint.clone(), system_program.clone()],
    )?;

    // Each extension must be initialized before the base mint.
    for extension in extensions {
        let ix = match extension {
            DefaultAccountState => {
                initialize_default_account_state(token_program.key, mint.key, &AccountState::Frozen)?
            }
            MintCloseAuthority => token::initialize_mint_close_authority(token_program.key, mint.key, close_authority)?,
            NonTransferable => token::initialize_non_transferable_mint(token_program.key, mint.key)?,
            TransferFeeConfig => initialize_transfer_fee_config(
                token_program.key,
                mint.key,
                Some(payer.key),
                Some(payer.key),
                100,
                max_fee(decimals)?,
            )?,
            _ => return Err(ProgramError::InvalidInstructionData),
        };
        invoke(&ix, &[mint.clone(), token_program.clone()])?;
    }
    invoke(
        &token::initialize_mint(token_program.key, mint.key, authority.key, Some(authority.key), decimals)?,
        &[mint.clone(), rent.clone(), token_program.clone()],
    )?;

    // These updates require an initialized mint and a signature from the relevant authority.
    if extensions.contains(&DefaultAccountState) {
        invoke(
            &update_default_account_state(token_program.key, mint.key, authority.key, &[], &AccountState::Initialized)?,
            &[mint.clone(), authority.clone(), token_program.clone()],
        )?;
    }
    if extensions.contains(&TransferFeeConfig) {
        invoke(
            &set_transfer_fee(token_program.key, mint.key, payer.key, &[], 1000, max_fee(decimals)?)?,
            &[mint.clone(), payer.clone(), token_program.clone()],
        )?;
    }
    Ok(())
}

// Both rates cap the fee at five whole tokens, expressed in base units.
fn max_fee(decimals: u8) -> Result<u64, ProgramError> {
    10u64.checked_pow(decimals.into()).and_then(|scale| scale.checked_mul(5)).ok_or(ProgramError::ArithmeticOverflow)
}
