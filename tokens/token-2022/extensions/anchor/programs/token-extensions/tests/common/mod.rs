use anchor_lang::solana_program::instruction::Instruction;
use solana_message::{Message, VersionedMessage};
use solana_transaction::versioned::VersionedTransaction;

use litesvm::types::{FailedTransactionMetadata, TransactionMetadata};
use litesvm::LiteSVM;
use solana_keypair::Keypair;
use solana_signer::Signer;

pub fn setup() -> (LiteSVM, Keypair) {
    let mut svm = LiteSVM::new();
    let bytes = include_bytes!("../../../../target/deploy/token_extensions.so");
    svm.add_program(token_extensions::id(), bytes).unwrap();
    let payer = Keypair::new();
    svm.airdrop(&payer.pubkey(), 1_000_000_000).unwrap();
    (svm, payer)
}

pub fn transaction(svm: &LiteSVM, ixs: &[Instruction], payer: &Keypair, signers: &[&Keypair]) -> VersionedTransaction {
    let msg = Message::new_with_blockhash(ixs, Some(&payer.pubkey()), &svm.latest_blockhash());
    VersionedTransaction::try_new(VersionedMessage::Legacy(msg), signers).unwrap()
}

pub fn submit(
    svm: &mut LiteSVM,
    ixs: &[Instruction],
    payer: &Keypair,
    signers: &[&Keypair],
) -> Result<TransactionMetadata, Box<FailedTransactionMetadata>> {
    let tx = transaction(svm, ixs, payer, signers);
    let result = svm.send_transaction(tx);
    svm.expire_blockhash();
    result.map_err(Box::new)
}
