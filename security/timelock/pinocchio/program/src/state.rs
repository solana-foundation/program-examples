use core::mem::{align_of, size_of};

use pinocchio::{account::RefMut, error::ProgramError, AccountView, Address, ProgramResult};

use crate::error::TimelockError;

#[derive(Clone, Copy)]
pub enum Action {
    Withdraw { amount: u64, destination: [u8; 32] },
    SetDelay { delay: i64 },
}

#[derive(Clone, Copy)]
pub struct Pending {
    pub eta: i64,
    pub action: Action,
}

#[repr(C)]
pub struct Timelock {
    discriminator: u8,
    version: u8,
    bump: u8,
    admin: [u8; 32],
    id: [u8; 8],
    delay: [u8; 8],
    eta: [u8; 8],
    kind: u8,
    amount: [u8; 8],
    destination: [u8; 32],
    new_delay: [u8; 8],
}

const _: () = assert!(align_of::<Timelock>() == 1);

impl Timelock {
    pub const DISCRIMINATOR: u8 = 1;

    pub const VERSION: u8 = 1;

    pub const SEED_PREFIX: &'static [u8] = b"timelock";

    pub const MAX_DELAY: i64 = 30 * 86_400;

    pub const LEN: usize = size_of::<Self>();

    const WITHDRAW: u8 = 0;

    const SET_DELAY: u8 = 1;

    pub fn check_delay(delay: i64) -> ProgramResult {
        if !(1..=Self::MAX_DELAY).contains(&delay) {
            return Err(TimelockError::InvalidDelay.into());
        }
        Ok(())
    }

    pub fn initialize(account: &mut AccountView, admin: [u8; 32], id: u64, delay: i64, bump: u8) -> ProgramResult {
        let mut data = account.try_borrow_mut()?;
        *Self::from_bytes_mut(&mut data)? = Self {
            discriminator: Self::DISCRIMINATOR,
            version: Self::VERSION,
            bump,
            admin,
            id: id.to_le_bytes(),
            delay: delay.to_le_bytes(),
            eta: [0; 8],
            kind: 0,
            amount: [0; 8],
            destination: [0; 32],
            new_delay: [0; 8],
        };
        Ok(())
    }

    pub fn load_mut<'a>(program_id: &Address, account: &'a mut AccountView) -> Result<RefMut<'a, Self>, ProgramError> {
        if !account.owned_by(program_id) {
            return Err(ProgramError::InvalidAccountOwner);
        }
        let address = *account.address().as_array();
        let timelock = RefMut::try_map(account.try_borrow_mut()?, Self::from_bytes_mut).map_err(|(_, error)| error)?;
        if timelock.discriminator != Self::DISCRIMINATOR || timelock.version != Self::VERSION {
            return Err(ProgramError::InvalidAccountData);
        }
        let expected_address = Address::create_program_address(
            &[Self::SEED_PREFIX, &timelock.admin, &timelock.id, &[timelock.bump]],
            program_id,
        )
        .map_err(|_| ProgramError::InvalidSeeds)?;
        if expected_address.as_array() != &address {
            return Err(ProgramError::InvalidSeeds);
        }
        Ok(timelock)
    }

    fn from_bytes_mut(bytes: &mut [u8]) -> Result<&mut Self, ProgramError> {
        if bytes.len() != Self::LEN {
            return Err(ProgramError::InvalidAccountData);
        }
        // SAFETY: the length matches and every field is a u8 or a byte array, so any bytes form a valid
        // Timelock and its alignment of 1 holds at any address.
        Ok(unsafe { &mut *bytes.as_mut_ptr().cast::<Self>() })
    }

    pub fn admin(&self) -> &[u8; 32] {
        &self.admin
    }

    pub fn delay(&self) -> i64 {
        i64::from_le_bytes(self.delay)
    }

    pub fn set_delay(&mut self, delay: i64) {
        self.delay = delay.to_le_bytes();
    }

    pub fn pending(&self) -> Result<Option<Pending>, ProgramError> {
        let eta = i64::from_le_bytes(self.eta);
        let action = match (eta, self.kind) {
            (0, _) => return Ok(None),
            (_, Self::WITHDRAW) => {
                Action::Withdraw { amount: u64::from_le_bytes(self.amount), destination: self.destination }
            }
            (_, Self::SET_DELAY) => Action::SetDelay { delay: i64::from_le_bytes(self.new_delay) },
            _ => return Err(ProgramError::InvalidAccountData),
        };
        Ok(Some(Pending { eta, action }))
    }

    pub fn set_pending(&mut self, pending: Option<Pending>) {
        self.eta = [0; 8];
        self.kind = 0;
        self.amount = [0; 8];
        self.destination = [0; 32];
        self.new_delay = [0; 8];
        let Some(Pending { eta, action }) = pending else {
            return;
        };
        self.eta = eta.to_le_bytes();
        match action {
            Action::Withdraw { amount, destination } => {
                self.kind = Self::WITHDRAW;
                self.amount = amount.to_le_bytes();
                self.destination = destination;
            }
            Action::SetDelay { delay } => {
                self.kind = Self::SET_DELAY;
                self.new_delay = delay.to_le_bytes();
            }
        }
    }
}
