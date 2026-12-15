use anchor_lang::{
    prelude::*,
    system_program::{create_account, CreateAccount},
};
use anchor_spl::{
    token_2022::{
        initialize_account3, initialize_mint2,
        spl_token_2022::{
            extension::ExtensionType,
            pod::{PodAccount, PodMint},
        },
        InitializeAccount3, InitializeMint2,
    },
    token_interface::{Mint, Token2022},
};

fn allocate<'info>(payer: &Signer<'info>, account: &Signer<'info>, space: usize) -> Result<()> {
    create_account(
        CpiContext::new(System::id(), CreateAccount { from: payer.to_account_info(), to: account.to_account_info() }),
        Rent::get()?.minimum_balance(space),
        space as u64,
        &Token2022::id(),
    )
}

#[derive(Accounts)]
pub struct CreateMint<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(mut)]
    pub mint_account: Signer<'info>,
    pub token_program: Program<'info, Token2022>,
    pub system_program: Program<'info, System>,
}

impl CreateMint<'_> {
    pub fn allocate(&self, extension: ExtensionType) -> Result<()> {
        let space = ExtensionType::try_calculate_account_len::<PodMint>(&[extension])?;
        allocate(&self.payer, &self.mint_account, space)
    }

    /// Initialize extensions first. The payer is both mint and freeze authority.
    pub fn initialize_mint(&self) -> Result<()> {
        initialize_mint2(
            CpiContext::new(self.token_program.key(), InitializeMint2 { mint: self.mint_account.to_account_info() }),
            2,
            &self.payer.key(),
            Some(&self.payer.key()),
        )
    }
}

#[derive(Accounts)]
pub struct CreateTokenAccount<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(mut)]
    pub token_account: Signer<'info>,
    pub mint_account: InterfaceAccount<'info, Mint>,
    pub token_program: Program<'info, Token2022>,
    pub system_program: Program<'info, System>,
}

impl CreateTokenAccount<'_> {
    pub fn allocate(&self, extension: ExtensionType) -> Result<()> {
        let space = ExtensionType::try_calculate_account_len::<PodAccount>(&[extension])?;
        allocate(&self.payer, &self.token_account, space)
    }

    pub fn initialize_token_account(&self) -> Result<()> {
        initialize_account3(CpiContext::new(
            self.token_program.key(),
            InitializeAccount3 {
                account: self.token_account.to_account_info(),
                mint: self.mint_account.to_account_info(),
                authority: self.payer.to_account_info(),
            },
        ))
    }
}
