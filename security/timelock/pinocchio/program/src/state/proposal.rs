use core::mem::{align_of, size_of};

use pinocchio::{account::Ref, error::ProgramError, AccountView, Address, ProgramResult};

#[derive(Clone, Copy)]
pub enum Action {
    Withdraw { amount: u64, destination: [u8; 32] },
    SetDelay { delay: i64 },
}

#[repr(C)]
pub struct Proposal {
    discriminator: u8,
    version: u8,
    vault: [u8; 32],
    eta: [u8; 8],
    kind: u8,
    action_data: [u8; 40],
}

const _: () = assert!(align_of::<Proposal>() == 1);
const _: () = assert!(size_of::<Proposal>() == 83);

impl Proposal {
    pub const DISCRIMINATOR: u8 = 2;

    pub const VERSION: u8 = 1;

    pub const SEED_PREFIX: &'static [u8] = b"proposal";

    pub const LEN: usize = size_of::<Self>();

    const WITHDRAW: u8 = 0;

    const SET_DELAY: u8 = 1;

    pub fn initialize(account: &mut AccountView, vault: [u8; 32], eta: i64, action: Action) -> ProgramResult {
        let mut data = account.try_borrow_mut()?;
        let mut action_data = [0; 40];
        let kind = match action {
            Action::Withdraw { amount, destination } => {
                action_data[..8].copy_from_slice(&amount.to_le_bytes());
                action_data[8..40].copy_from_slice(&destination);
                Self::WITHDRAW
            }
            Action::SetDelay { delay } => {
                action_data[..8].copy_from_slice(&delay.to_le_bytes());
                Self::SET_DELAY
            }
        };
        *Self::from_bytes_mut(&mut data)? = Self {
            discriminator: Self::DISCRIMINATOR,
            version: Self::VERSION,
            vault,
            eta: eta.to_le_bytes(),
            kind,
            action_data,
        };
        Ok(())
    }

    pub fn load<'a>(program_id: &Address, account: &'a AccountView) -> Result<Ref<'a, Self>, ProgramError> {
        if !account.owned_by(program_id) {
            return Err(ProgramError::InvalidAccountOwner);
        }
        let proposal = Ref::try_map(account.try_borrow()?, Self::from_bytes).map_err(|(_, error)| error)?;
        if proposal.discriminator != Self::DISCRIMINATOR || proposal.version != Self::VERSION {
            return Err(ProgramError::InvalidAccountData);
        }
        Ok(proposal)
    }

    pub fn close(account: &mut AccountView, recipient: &mut AccountView) -> ProgramResult {
        let recipient_lamports =
            recipient.lamports().checked_add(account.lamports()).ok_or(ProgramError::ArithmeticOverflow)?;
        recipient.set_lamports(recipient_lamports);
        account.close()
    }

    fn from_bytes(bytes: &[u8]) -> Result<&Self, ProgramError> {
        if bytes.len() != Self::LEN {
            return Err(ProgramError::InvalidAccountData);
        }
        // SAFETY: the length matches and every field is a u8 or a byte array, so any bytes form a valid
        // Proposal and its alignment of 1 holds at any address.
        Ok(unsafe { &*bytes.as_ptr().cast::<Self>() })
    }

    fn from_bytes_mut(bytes: &mut [u8]) -> Result<&mut Self, ProgramError> {
        if bytes.len() != Self::LEN {
            return Err(ProgramError::InvalidAccountData);
        }
        // SAFETY: as in `from_bytes`.
        Ok(unsafe { &mut *bytes.as_mut_ptr().cast::<Self>() })
    }

    pub fn vault(&self) -> &[u8; 32] {
        &self.vault
    }

    pub fn eta(&self) -> i64 {
        i64::from_le_bytes(self.eta)
    }

    pub fn action(&self) -> Result<Action, ProgramError> {
        let (head, tail) = self.action_data.split_first_chunk::<8>().ok_or(ProgramError::InvalidAccountData)?;
        match self.kind {
            Self::WITHDRAW => {
                let destination: [u8; 32] = tail.try_into().map_err(|_| ProgramError::InvalidAccountData)?;
                Ok(Action::Withdraw { amount: u64::from_le_bytes(*head), destination })
            }
            Self::SET_DELAY => Ok(Action::SetDelay { delay: i64::from_le_bytes(*head) }),
            _ => Err(ProgramError::InvalidAccountData),
        }
    }
}
