mod common;
use common::setup;
use {
    anchor_lang::{
        solana_program::{instruction::Instruction, pubkey::Pubkey, system_program},
        InstructionData, ToAccountMetas,
    },
    anchor_spl::token_2022::spl_token_2022::{
        self,
        extension::{group_pointer::GroupPointer, BaseStateWithExtensions, StateWithExtensions},
        state::Mint,
    },
    solana_signer::Signer,
};

#[test]
fn create_mint_with_group_pointer() {
    let (mut svm, payer) = setup();
    let (mint, _) = Pubkey::find_program_address(&[b"group"], &token_extensions::id());

    let ix = Instruction::new_with_bytes(
        token_extensions::id(),
        &token_extensions::instruction::InitializeGroup {}.data(),
        token_extensions::accounts::InitializeGroup {
            payer: payer.pubkey(),
            mint_account: mint,
            token_program: spl_token_2022::ID,
            system_program: system_program::ID,
        }
        .to_account_metas(None),
    );
    common::submit(&mut svm, &[ix], &payer, &[&payer]).unwrap();

    let account = svm.get_account(&mint).unwrap();
    assert_eq!(account.owner, spl_token_2022::ID);
    let state = StateWithExtensions::<Mint>::unpack(&account.data).unwrap();
    assert_eq!(state.base.decimals, 2);
    assert_eq!(Option::<Pubkey>::from(state.base.mint_authority), Some(mint));
    assert_eq!(Option::<Pubkey>::from(state.base.freeze_authority), Some(mint));
    let pointer = state.get_extension::<GroupPointer>().unwrap();
    assert_eq!(Option::<Pubkey>::from(pointer.authority), Some(mint));
    assert_eq!(Option::<Pubkey>::from(pointer.group_address), Some(mint));
}
