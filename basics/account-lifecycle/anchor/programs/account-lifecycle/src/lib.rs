use anchor_lang::prelude::*;

declare_id!("BHBPyVoMppXAFcJDiuZ4Pr7J6fq4Si6ihAJ1omvFkd6Q");

#[program]
pub mod account_lifecycle {
    use super::*;

    pub fn create(ctx: Context<Create>, address: Address, message: String) -> Result<()> {
        ctx.accounts.profile.set_inner(Profile { user: ctx.accounts.user.key(), address, message });
        Ok(())
    }

    pub fn update_message(ctx: Context<UpdateMessage>, message: String) -> Result<()> {
        ctx.accounts.profile.message = message;
        Ok(())
    }

    pub fn close(_ctx: Context<Close>) -> Result<()> {
        // Anchor returns the balance to the user on exit.
        Ok(())
    }
}

#[derive(Accounts)]
#[instruction(address: Address, message: String)]
pub struct Create<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(
        init,
        payer = user,
        seeds = [b"profile", user.key().as_ref()],
        bump,
        space = Profile::space(&address, &message),
    )]
    pub profile: Account<'info, Profile>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
#[instruction(message: String)]
pub struct UpdateMessage<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(
        mut,
        seeds = [b"profile", user.key().as_ref()],
        bump,
        has_one = user,
        realloc = Profile::space(&profile.address, &message),
        realloc::payer = user,
        realloc::zero = true,
    )]
    pub profile: Account<'info, Profile>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct Close<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(
        mut,
        seeds = [b"profile", user.key().as_ref()],
        bump,
        has_one = user,
        close = user,
    )]
    pub profile: Account<'info, Profile>,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, PartialEq)]
pub struct Address {
    pub name: String,
    pub house_number: u8,
    pub street: String,
    pub city: String,
}

#[account]
pub struct Profile {
    pub user: Pubkey,
    pub address: Address,
    pub message: String,
}

impl Profile {
    fn space(address: &Address, message: &str) -> usize {
        // Borsh encodes each string as a u32 byte count followed by UTF-8 bytes.
        let fixed = Self::DISCRIMINATOR.len() + 32 + 1 + 4 * 4;
        fixed + address.name.len() + address.street.len() + address.city.len() + message.len()
    }
}
