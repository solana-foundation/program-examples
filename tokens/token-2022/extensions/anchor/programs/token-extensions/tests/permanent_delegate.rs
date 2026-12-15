mod common;
use common::setup;
use {
    anchor_lang::{
        solana_program::{instruction::Instruction, pubkey::Pubkey, system_program},
        InstructionData, ToAccountMetas,
    },
    anchor_spl::{
        associated_token::{
            get_associated_token_address_with_program_id,
            spl_associated_token_account::instruction::create_associated_token_account,
        },
        token_2022::spl_token_2022::{
            self,
            extension::{permanent_delegate::PermanentDelegate, BaseStateWithExtensions, StateWithExtensions},
            state::{Account as TokenAccount, Mint},
        },
    },
    litesvm::LiteSVM,
    solana_keypair::Keypair,
    solana_signer::Signer,
};

fn send(svm: &mut LiteSVM, ixs: &[Instruction], payer: &Keypair, signers: &[&Keypair]) {
    common::submit(svm, ixs, payer, signers).unwrap();
}

fn balance(svm: &LiteSVM, token_account: &Pubkey) -> u64 {
    let account = svm.get_account(token_account).unwrap();
    StateWithExtensions::<TokenAccount>::unpack(&account.data).unwrap().base.amount
}

#[test]
fn permanent_delegate_burns_from_any_token_account() {
    let (mut svm, payer) = setup();
    let mint = Keypair::new();

    let initialize = Instruction::new_with_bytes(
        token_extensions::id(),
        &token_extensions::instruction::InitializePermanentDelegate {}.data(),
        token_extensions::accounts::InitializePermanentDelegate {
            payer: payer.pubkey(),
            mint_account: mint.pubkey(),
            token_program: spl_token_2022::ID,
            system_program: system_program::ID,
        }
        .to_account_metas(None),
    );
    send(&mut svm, &[initialize], &payer, &[&payer, &mint]);

    let mint_account = svm.get_account(&mint.pubkey()).unwrap();
    let mint_state = StateWithExtensions::<Mint>::unpack(&mint_account.data).unwrap();
    let extension = mint_state.get_extension::<PermanentDelegate>().unwrap();
    assert_eq!(Option::<Pubkey>::from(extension.delegate), Some(payer.pubkey()));

    let owner = Keypair::new();
    let token_account =
        get_associated_token_address_with_program_id(&owner.pubkey(), &mint.pubkey(), &spl_token_2022::ID);
    let amount = 100;
    let setup_ixs = [
        create_associated_token_account(&payer.pubkey(), &owner.pubkey(), &mint.pubkey(), &spl_token_2022::ID),
        spl_token_2022::instruction::mint_to(
            &spl_token_2022::ID,
            &mint.pubkey(),
            &token_account,
            &payer.pubkey(),
            &[],
            amount,
        )
        .unwrap(),
    ];
    send(&mut svm, &setup_ixs, &payer, &[&payer]);
    assert_eq!(balance(&svm, &token_account), amount);

    let burn = spl_token_2022::instruction::burn_checked(
        &spl_token_2022::ID,
        &token_account,
        &mint.pubkey(),
        &payer.pubkey(),
        &[],
        amount,
        2,
    )
    .unwrap();
    send(&mut svm, &[burn], &payer, &[&payer]);
    assert_eq!(balance(&svm, &token_account), 0);
}
