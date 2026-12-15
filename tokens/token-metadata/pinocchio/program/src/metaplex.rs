//! Hand-built Metaplex Token Metadata instructions shared by the three examples.
use pinocchio::{
    cpi::{invoke_signed, Signer},
    error::ProgramError,
    instruction::{InstructionAccount, InstructionView},
    AccountView, Address, ProgramResult,
};

pub const TOKEN_METADATA_PROGRAM_ID: Address = Address::from_str_const("metaqbxxUerdq28cj1RbAWkYQm3ybzjb6a8bt518x1s");
const CREATE_METADATA_ACCOUNT_V3: u8 = 33;
const CREATE_MASTER_EDITION_V3: u8 = 17;

// Three length-prefixed strings, a creator, a collection reference and option tags.
pub const METADATA_CAPACITY: usize = 1 + (12 + 32 + 10 + 200) + 2 + 39 + 34 + 1 + 1 + 10;

pub enum Asset<'a> {
    Plain,
    Collection { creator: &'a Address },
    Member { creator: &'a Address, collection: &'a Address },
}

pub struct Metadata<'a> {
    pub name: &'a str,
    pub symbol: &'a str,
    pub uri: &'a str,
}

impl<'a> Metadata<'a> {
    pub fn parse(mut args: &'a [u8]) -> Result<Self, ProgramError> {
        let name = read_string(&mut args, 32)?;
        let symbol = read_string(&mut args, 10)?;
        let uri = read_string(&mut args, 200)?;
        if !args.is_empty() {
            return Err(ProgramError::InvalidInstructionData);
        }
        Ok(Self { name, symbol, uri })
    }

    pub fn encode<'b>(&self, asset: Asset, buffer: &'b mut [u8]) -> Result<&'b [u8], ProgramError> {
        let mut offset = 0;
        let mut write = |bytes: &[u8]| -> ProgramResult {
            let end = offset + bytes.len();
            buffer.get_mut(offset..end).ok_or(ProgramError::InvalidInstructionData)?.copy_from_slice(bytes);
            offset = end;
            Ok(())
        };

        write(&[CREATE_METADATA_ACCOUNT_V3])?;
        for value in [self.name, self.symbol, self.uri] {
            write(&(value.len() as u32).to_le_bytes())?;
            write(value.as_bytes())?;
        }
        write(&0u16.to_le_bytes())?; // seller fee in basis points
        match asset {
            Asset::Plain => write(&[0])?, // no creators
            Asset::Collection { creator } | Asset::Member { creator, .. } => {
                write(&[1])?;
                write(&1u32.to_le_bytes())?; // one creator
                write(creator.as_ref())?;
                write(&[1, 100])?; // verified, 100% share
            }
        }
        if let Asset::Member { collection, .. } = asset {
            write(&[1, 0])?; // membership starts unverified
            write(collection.as_ref())?;
        } else {
            write(&[0])?;
        }
        write(&[0])?; // no uses
        write(&[u8::from(!matches!(asset, Asset::Plain))])?; // mutable
        if matches!(asset, Asset::Collection { .. }) {
            write(&[1, 0])?; // Some(CollectionDetails::V1)
            write(&0u64.to_le_bytes())?; // starts empty
        } else {
            write(&[0])?;
        }
        Ok(&buffer[..offset])
    }
}

fn read_string<'a>(input: &mut &'a [u8], max: usize) -> Result<&'a str, ProgramError> {
    let (length, rest) = input.split_first_chunk::<4>().ok_or(ProgramError::InvalidInstructionData)?;
    let len = u32::from_le_bytes(*length) as usize;
    if len > max {
        return Err(ProgramError::InvalidInstructionData);
    }
    let (value, remaining) = rest.split_at_checked(len).ok_or(ProgramError::InvalidInstructionData)?;
    *input = remaining;
    core::str::from_utf8(value).map_err(|_| ProgramError::InvalidInstructionData)
}

/// Invokes Metaplex `CreateMetadataAccountV3`, signed by a wallet or PDA.
///
/// Accounts (Metaplex order): metadata (w), mint, mint_authority (signer),
/// payer (w, signer), update_authority, system_program. The optional rent
/// account is omitted.
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_metadata_cpi(
    metadata: &AccountView,
    mint: &AccountView,
    mint_authority: &AccountView,
    payer: &AccountView,
    system_program: &AccountView,
    data: &[u8],
    signers: &[Signer],
) -> ProgramResult {
    let accounts = [
        InstructionAccount::writable(metadata.address()),
        InstructionAccount::readonly(mint.address()),
        InstructionAccount::readonly_signer(mint_authority.address()),
        InstructionAccount::writable_signer(payer.address()),
        InstructionAccount::readonly(mint_authority.address()),
        InstructionAccount::readonly(system_program.address()),
    ];
    let instruction = InstructionView { program_id: &TOKEN_METADATA_PROGRAM_ID, accounts: &accounts, data };
    invoke_signed(&instruction, &[*metadata, *mint, *mint_authority, *payer, *mint_authority, *system_program], signers)
}

/// Invokes Metaplex `CreateMasterEditionV3`, signed by a wallet or PDA.
///
/// Accounts (Metaplex order): edition (w), mint (w), update_authority (signer),
/// mint_authority (signer), payer (w, signer), metadata (w), token_program,
/// system_program. The optional rent account is omitted.
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_master_edition_cpi(
    edition: &AccountView,
    mint: &AccountView,
    mint_authority: &AccountView,
    payer: &AccountView,
    metadata: &AccountView,
    token_program: &AccountView,
    system_program: &AccountView,
    max_supply: u64,
    signers: &[Signer],
) -> ProgramResult {
    let mut data = [0; 10];
    data[0] = CREATE_MASTER_EDITION_V3;
    data[1] = 1; // Some(max_supply)
    data[2..].copy_from_slice(&max_supply.to_le_bytes());
    let accounts = [
        InstructionAccount::writable(edition.address()),
        InstructionAccount::writable(mint.address()),
        InstructionAccount::readonly_signer(mint_authority.address()),
        InstructionAccount::readonly_signer(mint_authority.address()),
        InstructionAccount::writable_signer(payer.address()),
        InstructionAccount::writable(metadata.address()),
        InstructionAccount::readonly(token_program.address()),
        InstructionAccount::readonly(system_program.address()),
    ];
    let instruction = InstructionView { program_id: &TOKEN_METADATA_PROGRAM_ID, accounts: &accounts, data: &data };
    invoke_signed(
        &instruction,
        &[*edition, *mint, *mint_authority, *mint_authority, *payer, *metadata, *token_program, *system_program],
        signers,
    )
}
