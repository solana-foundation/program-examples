use account_lifecycle::{accounts, instruction, Address, Profile};
use anchor_lang::{
    solana_program::{instruction::Instruction, pubkey::Pubkey, system_program},
    AccountDeserialize, InstructionData, ToAccountMetas,
};
use litesvm::LiteSVM;
use solana_keypair::Keypair;
use solana_message::{Message, VersionedMessage};
use solana_signer::Signer;
use solana_transaction::versioned::VersionedTransaction;

fn address() -> Address {
    Address { name: "Ada".into(), house_number: 7, street: "Oak St".into(), city: "Lima".into() }
}

fn send(svm: &mut LiteSVM, signer: &Keypair, ix: Instruction) -> Result<u64, Vec<String>> {
    let msg = Message::new_with_blockhash(&[ix], Some(&signer.pubkey()), &svm.latest_blockhash());
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &[signer]).unwrap();
    let result = svm.send_transaction(tx);
    svm.expire_blockhash();
    result.map(|meta| meta.fee).map_err(|failure| failure.meta.logs)
}

fn setup() -> (LiteSVM, Keypair, Pubkey) {
    let mut svm = LiteSVM::new();
    let bytes = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/deploy/account_lifecycle.so"));
    svm.add_program(account_lifecycle::id(), bytes).unwrap();
    let user = Keypair::new();
    svm.airdrop(&user.pubkey(), 1_000_000_000).unwrap();
    let (profile, _) = Pubkey::find_program_address(&[b"profile", user.pubkey().as_ref()], &account_lifecycle::id());
    let create = Instruction::new_with_bytes(
        account_lifecycle::id(),
        &instruction::Create { address: address(), message: "hello".into() }.data(),
        accounts::Create { user: user.pubkey(), profile, system_program: system_program::ID }.to_account_metas(None),
    );
    send(&mut svm, &user, create).unwrap();
    (svm, user, profile)
}

fn update(user: Pubkey, profile: Pubkey, message: &str) -> Instruction {
    Instruction::new_with_bytes(
        account_lifecycle::id(),
        &instruction::UpdateMessage { message: message.into() }.data(),
        accounts::UpdateMessage { user, profile, system_program: system_program::ID }.to_account_metas(None),
    )
}

fn close(user: Pubkey, profile: Pubkey) -> Instruction {
    Instruction::new_with_bytes(
        account_lifecycle::id(),
        &instruction::Close {}.data(),
        accounts::Close { user, profile }.to_account_metas(None),
    )
}

fn assert_profile(svm: &LiteSVM, user: Pubkey, profile: Pubkey, message: &str) {
    let account = svm.get_account(&profile).unwrap();
    assert_eq!(account.owner, account_lifecycle::id());
    let mut bytes = account.data.as_slice();
    let decoded = Profile::try_deserialize(&mut bytes).unwrap();
    assert_eq!(decoded.user, user);
    assert_eq!(decoded.address, address());
    assert_eq!(decoded.message, message);
    let len = 8 + 32 + 1 + 4 * 4 + "AdaOak StLima".len() + message.len();
    assert_eq!(account.data.len(), len);
    assert_eq!(account.lamports, svm.minimum_balance_for_rent_exemption(len));
}

#[test]
fn create_grow_shrink_and_close() {
    let (mut svm, user, profile) = setup();
    let key = user.pubkey();
    assert_profile(&svm, key, profile, "hello");
    for message in ["hello 🌍", "hi", "ok", ""] {
        let total = svm.get_balance(&key).unwrap() + svm.get_balance(&profile).unwrap();
        let fee = send(&mut svm, &user, update(key, profile, message)).unwrap();
        assert_profile(&svm, key, profile, message);
        assert_eq!(svm.get_balance(&key).unwrap() + svm.get_balance(&profile).unwrap(), total - fee);
    }

    let total = svm.get_balance(&key).unwrap() + svm.get_balance(&profile).unwrap();
    let fee = send(&mut svm, &user, close(key, profile)).unwrap();
    assert_eq!(svm.get_balance(&key).unwrap(), total - fee);
    assert!(svm.get_account(&profile).is_none());
}

#[test]
fn another_user_cannot_resize_or_close_the_profile() {
    let (mut svm, user, profile) = setup();
    let other = Keypair::new();
    svm.airdrop(&other.pubkey(), 1_000_000_000).unwrap();
    for ix in [update(other.pubkey(), profile, "x"), close(other.pubkey(), profile)] {
        let logs = send(&mut svm, &other, ix).unwrap_err();
        assert!(
            logs.iter().any(|line| line.contains("ConstraintSeeds") || line.contains("ConstraintHasOne")),
            "{logs:?}"
        );
        assert_profile(&svm, user.pubkey(), profile, "hello");
    }
}
