use anchor_lang::{
    solana_program::{
        clock::Clock,
        instruction::{AccountMeta, Instruction},
        pubkey::Pubkey,
        system_program,
    },
    AccountDeserialize, Discriminator, InstructionData, Space, ToAccountMetas,
};
use litesvm::LiteSVM;
use solana_keypair::Keypair;
use solana_message::{Message, VersionedMessage};
use solana_signer::Signer;
use solana_system_interface::instruction as system_instruction;
use solana_transaction::versioned::VersionedTransaction;
use timelock::{accounts, instruction, Action, Proposal, Vault};

const ONE_SOL: u64 = 1_000_000_000;
const INITIAL_DELAY: i64 = 3600;
const MAX_DELAY: i64 = Vault::MAX_DELAY;
const VAULT_DEPOSIT: u64 = 5 * ONE_SOL;
const WITHDRAWAL_AMOUNT: u64 = ONE_SOL;
const START_TIME: i64 = 1_700_000_000;
const VAULT_SPACE: usize = Vault::DISCRIMINATOR.len() + Vault::INIT_SPACE;
const PROPOSAL_SPACE: usize = Proposal::DISCRIMINATOR.len() + Proposal::INIT_SPACE;

struct Harness {
    svm: LiteSVM,
    admin: Keypair,
    vault: Pubkey,
}

fn vault_pda(admin: Pubkey, id: u64) -> Pubkey {
    Pubkey::find_program_address(&[Vault::SEED_PREFIX, admin.as_ref(), &id.to_le_bytes()], &timelock::id()).0
}

fn proposal_pda(vault: Pubkey, index: u64) -> Pubkey {
    Pubkey::find_program_address(&[Proposal::SEED_PREFIX, vault.as_ref(), &index.to_le_bytes()], &timelock::id()).0
}

fn funded_signer(svm: &mut LiteSVM, lamports: u64) -> Keypair {
    let kp = Keypair::new();
    svm.airdrop(&kp.pubkey(), lamports).unwrap();
    kp
}

fn warp_to(svm: &mut LiteSVM, timestamp: i64) {
    let mut clock = svm.get_sysvar::<Clock>();
    clock.unix_timestamp = timestamp;
    svm.set_sysvar(&clock);
}

fn send_many(svm: &mut LiteSVM, payer: &Keypair, signers: &[&Keypair], ixs: &[Instruction]) -> Result<u64, String> {
    let msg = Message::new_with_blockhash(ixs, Some(&payer.pubkey()), &svm.latest_blockhash());
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), signers).unwrap();
    let result = svm.send_transaction(tx);
    svm.expire_blockhash();
    match result {
        Ok(meta) => Ok(meta.fee),
        Err(failure) => Err(format!("{:?} | logs: {:?}", failure.err, failure.meta.logs)),
    }
}

fn send(svm: &mut LiteSVM, payer: &Keypair, ix: Instruction) -> Result<u64, String> {
    send_many(svm, payer, &[payer], &[ix])
}

fn assert_failed_with(result: Result<u64, String>, expected: &str) {
    let err = result.expect_err(&format!("expected failure containing {expected}"));
    assert!(err.contains(expected), "expected {expected} in error: {err}");
}

fn initialize_ix(admin: Pubkey, vault: Pubkey, id: u64, delay: i64) -> Instruction {
    Instruction::new_with_bytes(
        timelock::id(),
        &instruction::Initialize { id, delay }.data(),
        accounts::Initialize { admin, vault, system_program: system_program::ID }.to_account_metas(None),
    )
}

fn propose_withdraw_ix(
    admin: Pubkey,
    vault: Pubkey,
    proposal: Pubkey,
    destination: Pubkey,
    amount: u64,
) -> Instruction {
    Instruction::new_with_bytes(
        timelock::id(),
        &instruction::ProposeWithdraw { amount }.data(),
        accounts::ProposeWithdraw { admin, vault, proposal, destination, system_program: system_program::ID }
            .to_account_metas(None),
    )
}

fn propose_set_delay_ix(admin: Pubkey, vault: Pubkey, proposal: Pubkey, delay: i64) -> Instruction {
    Instruction::new_with_bytes(
        timelock::id(),
        &instruction::ProposeSetDelay { delay }.data(),
        accounts::ProposeSetDelay { admin, vault, proposal, system_program: system_program::ID }.to_account_metas(None),
    )
}

fn execute_ix(vault: Pubkey, proposal: Pubkey, admin: Pubkey, destination: Option<Pubkey>) -> Instruction {
    Instruction::new_with_bytes(
        timelock::id(),
        &instruction::Execute {}.data(),
        accounts::Execute { vault, proposal, admin, destination }.to_account_metas(None),
    )
}

fn cancel_ix(admin: Pubkey, vault: Pubkey, proposal: Pubkey) -> Instruction {
    Instruction::new_with_bytes(
        timelock::id(),
        &instruction::Cancel {}.data(),
        accounts::Cancel { admin, vault, proposal }.to_account_metas(None),
    )
}

fn read_vault(svm: &LiteSVM, vault: Pubkey) -> Vault {
    let account = svm.get_account(&vault).expect("vault account should exist");
    assert_eq!(account.owner, timelock::id());
    assert_eq!(account.data.len(), VAULT_SPACE);
    let mut bytes = account.data.as_slice();
    Vault::try_deserialize(&mut bytes).unwrap()
}

fn read_proposal(svm: &LiteSVM, proposal: Pubkey) -> Proposal {
    let account = svm.get_account(&proposal).expect("proposal account should exist");
    assert_eq!(account.owner, timelock::id());
    assert_eq!(account.data.len(), PROPOSAL_SPACE);
    let mut bytes = account.data.as_slice();
    Proposal::try_deserialize(&mut bytes).unwrap()
}

fn balance_of(svm: &LiteSVM, address: Pubkey) -> u64 {
    svm.get_balance(&address).unwrap_or(0)
}

fn account_exists(svm: &LiteSVM, address: Pubkey) -> bool {
    svm.get_account(&address).is_some_and(|account| account.lamports > 0)
}

fn setup() -> Harness {
    let mut svm = LiteSVM::new();
    let bytes = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/deploy/timelock.so"));
    svm.add_program(timelock::id(), bytes).unwrap();
    warp_to(&mut svm, START_TIME);

    let admin = funded_signer(&mut svm, 20 * ONE_SOL);
    let vault = vault_pda(admin.pubkey(), 0);
    send(&mut svm, &admin, initialize_ix(admin.pubkey(), vault, 0, INITIAL_DELAY)).unwrap();
    send(&mut svm, &admin, system_instruction::transfer(&admin.pubkey(), &vault, VAULT_DEPOSIT)).unwrap();

    Harness { svm, admin, vault }
}

impl Harness {
    fn next_proposal(&self) -> Pubkey {
        let index = read_vault(&self.svm, self.vault).next_proposal;
        proposal_pda(self.vault, index)
    }

    fn propose_withdrawal(&mut self, destination: Pubkey, amount: u64) -> (Pubkey, i64) {
        let proposal = self.next_proposal();
        let vault_state = read_vault(&self.svm, self.vault);
        let eta = self.svm.get_sysvar::<Clock>().unix_timestamp + vault_state.delay;
        let ix = propose_withdraw_ix(self.admin.pubkey(), self.vault, proposal, destination, amount);
        send(&mut self.svm, &self.admin, ix).unwrap();
        let decoded = read_proposal(&self.svm, proposal);
        assert_eq!(decoded.vault, self.vault);
        assert_eq!(decoded.eta, eta);
        assert_eq!(decoded.action, Action::Withdraw { amount, destination });
        (proposal, eta)
    }

    fn propose_delay(&mut self, delay: i64) -> (Pubkey, i64) {
        let proposal = self.next_proposal();
        let vault_state = read_vault(&self.svm, self.vault);
        let eta = self.svm.get_sysvar::<Clock>().unix_timestamp + vault_state.delay;
        let ix = propose_set_delay_ix(self.admin.pubkey(), self.vault, proposal, delay);
        send(&mut self.svm, &self.admin, ix).unwrap();
        let decoded = read_proposal(&self.svm, proposal);
        assert_eq!(decoded.vault, self.vault);
        assert_eq!(decoded.eta, eta);
        assert_eq!(decoded.action, Action::SetDelay { delay });
        (proposal, eta)
    }
}

#[test]
fn initialize_rejects_invalid_delay_bounds() {
    let mut h = setup();
    let other_admin = funded_signer(&mut h.svm, 10 * ONE_SOL);
    for bad_delay in [-1, 0, MAX_DELAY + 1] {
        let v = vault_pda(other_admin.pubkey(), 0);
        assert_failed_with(
            send(&mut h.svm, &other_admin, initialize_ix(other_admin.pubkey(), v, 0, bad_delay)),
            "InvalidDelay",
        );
        assert!(!account_exists(&h.svm, v));
    }

    let min_vault = vault_pda(other_admin.pubkey(), 1);
    send(&mut h.svm, &other_admin, initialize_ix(other_admin.pubkey(), min_vault, 1, Vault::MIN_DELAY)).unwrap();
    assert_eq!(read_vault(&h.svm, min_vault).delay, Vault::MIN_DELAY);

    let max_vault = vault_pda(other_admin.pubkey(), 2);
    send(&mut h.svm, &other_admin, initialize_ix(other_admin.pubkey(), max_vault, 2, MAX_DELAY)).unwrap();
    assert_eq!(read_vault(&h.svm, max_vault).delay, MAX_DELAY);
}

#[test]
fn initialize_and_propose_work_when_pda_was_prefunded() {
    let mut h = setup();
    let other_admin = funded_signer(&mut h.svm, 10 * ONE_SOL);
    let stranger = funded_signer(&mut h.svm, 10 * ONE_SOL);

    let v = vault_pda(other_admin.pubkey(), 0);
    let prefund = h.svm.minimum_balance_for_rent_exemption(0);
    send(&mut h.svm, &stranger, system_instruction::transfer(&stranger.pubkey(), &v, prefund)).unwrap();
    send(&mut h.svm, &other_admin, initialize_ix(other_admin.pubkey(), v, 0, INITIAL_DELAY)).unwrap();
    assert_eq!(read_vault(&h.svm, v).admin, other_admin.pubkey());

    let p0 = proposal_pda(v, 0);
    send(&mut h.svm, &stranger, system_instruction::transfer(&stranger.pubkey(), &p0, prefund)).unwrap();
    send(&mut h.svm, &other_admin, propose_withdraw_ix(other_admin.pubkey(), v, p0, Pubkey::new_unique(), ONE_SOL))
        .unwrap();
    assert_eq!(read_proposal(&h.svm, p0).vault, v);

    let p1 = proposal_pda(v, 1);
    let overfund = h.svm.minimum_balance_for_rent_exemption(PROPOSAL_SPACE) + 50_000;
    send(&mut h.svm, &stranger, system_instruction::transfer(&stranger.pubkey(), &p1, overfund)).unwrap();
    send(&mut h.svm, &other_admin, propose_set_delay_ix(other_admin.pubkey(), v, p1, 7200)).unwrap();
    assert_eq!(balance_of(&h.svm, p1), overfund);
}

#[test]
fn initialize_cannot_run_again_on_existing_vault() {
    let mut h = setup();
    let result = send(&mut h.svm, &h.admin, initialize_ix(h.admin.pubkey(), h.vault, 0, 7200));
    assert!(result.is_err());
    assert_eq!(read_vault(&h.svm, h.vault).delay, INITIAL_DELAY);
}

#[test]
fn every_admin_instruction_requires_admin_signature() {
    let mut h = setup();
    let fee_payer = funded_signer(&mut h.svm, 10 * ONE_SOL);
    let (proposal, _) = h.propose_withdrawal(Pubkey::new_unique(), WITHDRAWAL_AMOUNT);

    let strip_signer = |mut ix: Instruction, target: Pubkey| -> Instruction {
        for meta in &mut ix.accounts {
            if meta.pubkey == target {
                meta.is_signer = false;
            }
        }
        ix
    };

    let fresh_vault = vault_pda(h.admin.pubkey(), 9);
    let next_p = h.next_proposal();
    for ix in [
        strip_signer(initialize_ix(h.admin.pubkey(), fresh_vault, 9, INITIAL_DELAY), h.admin.pubkey()),
        strip_signer(
            propose_withdraw_ix(h.admin.pubkey(), h.vault, next_p, Pubkey::new_unique(), WITHDRAWAL_AMOUNT),
            h.admin.pubkey(),
        ),
        strip_signer(propose_set_delay_ix(h.admin.pubkey(), h.vault, next_p, 7200), h.admin.pubkey()),
        strip_signer(cancel_ix(h.admin.pubkey(), h.vault, proposal), h.admin.pubkey()),
    ] {
        assert_failed_with(send(&mut h.svm, &fee_payer, ix), "AccountNotSigner");
    }

    assert!(!account_exists(&h.svm, fresh_vault));
    assert!(account_exists(&h.svm, proposal));
}

#[test]
fn only_the_admin_can_propose_or_cancel() {
    let mut h = setup();
    let attacker = funded_signer(&mut h.svm, 10 * ONE_SOL);
    let (proposal, _) = h.propose_withdrawal(Pubkey::new_unique(), WITHDRAWAL_AMOUNT);
    let next_p = h.next_proposal();

    assert_failed_with(
        send(
            &mut h.svm,
            &attacker,
            propose_withdraw_ix(attacker.pubkey(), h.vault, next_p, attacker.pubkey(), WITHDRAWAL_AMOUNT),
        ),
        "Unauthorized",
    );
    assert_failed_with(
        send(&mut h.svm, &attacker, propose_set_delay_ix(attacker.pubkey(), h.vault, next_p, 7200)),
        "Unauthorized",
    );
    assert_failed_with(send(&mut h.svm, &attacker, cancel_ix(attacker.pubkey(), h.vault, proposal)), "Unauthorized");

    assert!(!account_exists(&h.svm, next_p));
    assert!(account_exists(&h.svm, proposal));
}

#[test]
fn propose_rejects_zero_amount_and_vault_or_proposal_as_destination() {
    let mut h = setup();
    let p = h.next_proposal();

    assert_failed_with(
        send(&mut h.svm, &h.admin, propose_withdraw_ix(h.admin.pubkey(), h.vault, p, Pubkey::new_unique(), 0)),
        "InvalidAmount",
    );
    assert_failed_with(
        send(&mut h.svm, &h.admin, propose_withdraw_ix(h.admin.pubkey(), h.vault, p, h.vault, WITHDRAWAL_AMOUNT)),
        "InvalidDestination",
    );
    assert_failed_with(
        send(&mut h.svm, &h.admin, propose_withdraw_ix(h.admin.pubkey(), h.vault, p, p, WITHDRAWAL_AMOUNT)),
        "InvalidDestination",
    );
    assert!(!account_exists(&h.svm, p));
}

#[test]
fn propose_fails_cleanly_when_eta_would_overflow() {
    let mut h = setup();
    warp_to(&mut h.svm, i64::MAX - INITIAL_DELAY + 1);
    let p = h.next_proposal();
    assert_failed_with(
        send(
            &mut h.svm,
            &h.admin,
            propose_withdraw_ix(h.admin.pubkey(), h.vault, p, Pubkey::new_unique(), WITHDRAWAL_AMOUNT),
        ),
        "ArithmeticOverflow",
    );
    assert!(!account_exists(&h.svm, p));
}

#[test]
fn execute_fails_with_not_ready_one_second_before_eta() {
    let mut h = setup();
    let dest = Pubkey::new_unique();
    let (proposal, eta) = h.propose_withdrawal(dest, WITHDRAWAL_AMOUNT);
    let executor = funded_signer(&mut h.svm, ONE_SOL);

    warp_to(&mut h.svm, eta - 1);
    assert_failed_with(
        send(&mut h.svm, &executor, execute_ix(h.vault, proposal, h.admin.pubkey(), Some(dest))),
        "NotReady",
    );
    assert_eq!(balance_of(&h.svm, dest), 0);
    assert!(account_exists(&h.svm, proposal));
}

#[test]
fn anyone_can_execute_at_eta_and_admin_gets_rent_refund() {
    let mut h = setup();
    let dest = Pubkey::new_unique();
    let (proposal, eta) = h.propose_withdrawal(dest, WITHDRAWAL_AMOUNT);
    let executor = funded_signer(&mut h.svm, ONE_SOL);

    let vault_before = balance_of(&h.svm, h.vault);
    let admin_before = balance_of(&h.svm, h.admin.pubkey());
    let proposal_rent = balance_of(&h.svm, proposal);

    warp_to(&mut h.svm, eta);
    send(&mut h.svm, &executor, execute_ix(h.vault, proposal, h.admin.pubkey(), Some(dest))).unwrap();

    assert_eq!(balance_of(&h.svm, dest), WITHDRAWAL_AMOUNT);
    assert_eq!(balance_of(&h.svm, h.vault), vault_before - WITHDRAWAL_AMOUNT);
    assert_eq!(balance_of(&h.svm, h.admin.pubkey()), admin_before + proposal_rent);
    assert!(!account_exists(&h.svm, proposal));

    assert_failed_with(
        send(&mut h.svm, &executor, execute_ix(h.vault, proposal, h.admin.pubkey(), Some(dest))),
        "AccountNotInitialized",
    );
}

#[test]
fn execute_refuses_to_send_proposal_rent_anywhere_but_vault_admin() {
    let mut h = setup();
    let dest = Pubkey::new_unique();
    let (proposal, eta) = h.propose_withdrawal(dest, WITHDRAWAL_AMOUNT);
    let executor = funded_signer(&mut h.svm, ONE_SOL);

    warp_to(&mut h.svm, eta);
    assert_failed_with(
        send(&mut h.svm, &executor, execute_ix(h.vault, proposal, executor.pubkey(), Some(dest))),
        "Unauthorized",
    );
    assert_eq!(balance_of(&h.svm, dest), 0);
    assert!(account_exists(&h.svm, proposal));
}

#[test]
fn withdrawal_to_admin_pays_both_amount_and_proposal_rent() {
    let mut h = setup();
    let (proposal, eta) = h.propose_withdrawal(h.admin.pubkey(), WITHDRAWAL_AMOUNT);
    let executor = funded_signer(&mut h.svm, ONE_SOL);

    let admin_before = balance_of(&h.svm, h.admin.pubkey());
    let proposal_rent = balance_of(&h.svm, proposal);

    warp_to(&mut h.svm, eta);
    send(&mut h.svm, &executor, execute_ix(h.vault, proposal, h.admin.pubkey(), Some(h.admin.pubkey()))).unwrap();

    assert_eq!(balance_of(&h.svm, h.admin.pubkey()), admin_before + WITHDRAWAL_AMOUNT + proposal_rent);
    assert!(!account_exists(&h.svm, proposal));
}

#[test]
fn vault_holds_several_proposals_and_executes_in_any_order() {
    let mut h = setup();
    let first_dest = Pubkey::new_unique();
    let second_dest = Pubkey::new_unique();

    let (first, first_eta) = h.propose_withdrawal(first_dest, ONE_SOL);
    warp_to(&mut h.svm, START_TIME + 100);
    let (second, second_eta) = h.propose_withdrawal(second_dest, 2 * ONE_SOL);
    assert_ne!(first, second);

    let executor = funded_signer(&mut h.svm, ONE_SOL);
    warp_to(&mut h.svm, second_eta);

    send(&mut h.svm, &executor, execute_ix(h.vault, second, h.admin.pubkey(), Some(second_dest))).unwrap();
    assert_eq!(balance_of(&h.svm, second_dest), 2 * ONE_SOL);
    assert!(account_exists(&h.svm, first));

    warp_to(&mut h.svm, first_eta.max(second_eta));
    send(&mut h.svm, &executor, execute_ix(h.vault, first, h.admin.pubkey(), Some(first_dest))).unwrap();
    assert_eq!(balance_of(&h.svm, first_dest), ONE_SOL);
    assert!(!account_exists(&h.svm, first));
}

#[test]
fn cancel_closes_before_or_after_eta_refunds_exact_rent_and_prevents_execution() {
    let mut h = setup();
    let dest = Pubkey::new_unique();
    let (before_eta, _) = h.propose_withdrawal(dest, WITHDRAWAL_AMOUNT);
    let (after_eta, eta) = h.propose_withdrawal(dest, WITHDRAWAL_AMOUNT);
    let fee_payer = funded_signer(&mut h.svm, ONE_SOL);

    let admin_before = balance_of(&h.svm, h.admin.pubkey());
    let rent1 = balance_of(&h.svm, before_eta);
    send_many(&mut h.svm, &fee_payer, &[&fee_payer, &h.admin], &[cancel_ix(h.admin.pubkey(), h.vault, before_eta)])
        .unwrap();
    assert_eq!(balance_of(&h.svm, h.admin.pubkey()), admin_before + rent1);
    assert!(!account_exists(&h.svm, before_eta));

    warp_to(&mut h.svm, eta + 10);
    let admin_before_2 = balance_of(&h.svm, h.admin.pubkey());
    let rent2 = balance_of(&h.svm, after_eta);
    send_many(&mut h.svm, &fee_payer, &[&fee_payer, &h.admin], &[cancel_ix(h.admin.pubkey(), h.vault, after_eta)])
        .unwrap();
    assert_eq!(balance_of(&h.svm, h.admin.pubkey()), admin_before_2 + rent2);
    assert!(!account_exists(&h.svm, after_eta));

    assert_failed_with(
        send(&mut h.svm, &fee_payer, execute_ix(h.vault, after_eta, h.admin.pubkey(), Some(dest))),
        "AccountNotInitialized",
    );
}

#[test]
fn execute_pays_only_the_proposed_destination() {
    let mut h = setup();
    let real_dest = Pubkey::new_unique();
    let attacker = funded_signer(&mut h.svm, ONE_SOL);
    let (proposal, eta) = h.propose_withdrawal(real_dest, WITHDRAWAL_AMOUNT);

    warp_to(&mut h.svm, eta);
    assert_failed_with(
        send(&mut h.svm, &attacker, execute_ix(h.vault, proposal, h.admin.pubkey(), Some(attacker.pubkey()))),
        "WrongDestination",
    );
    assert_eq!(balance_of(&h.svm, real_dest), 0);
    assert!(account_exists(&h.svm, proposal));
}

#[test]
fn execute_enforces_rent_exemption_and_balance_boundaries() {
    let mut h = setup();
    let dest = Pubkey::new_unique();
    let executor = funded_signer(&mut h.svm, ONE_SOL);
    let rent_min = h.svm.minimum_balance_for_rent_exemption(VAULT_SPACE);
    let vault_bal = balance_of(&h.svm, h.vault);
    let max_withdrawable = vault_bal - rent_min;

    let (too_much, eta1) = h.propose_withdrawal(dest, max_withdrawable + 1);
    let (above_balance, eta2) = h.propose_withdrawal(dest, vault_bal + 1);
    let (exact, eta3) = h.propose_withdrawal(dest, max_withdrawable);

    warp_to(&mut h.svm, eta1.max(eta2).max(eta3));
    assert_failed_with(
        send(&mut h.svm, &executor, execute_ix(h.vault, too_much, h.admin.pubkey(), Some(dest))),
        "BelowRentExemption",
    );
    assert_failed_with(
        send(&mut h.svm, &executor, execute_ix(h.vault, above_balance, h.admin.pubkey(), Some(dest))),
        "BelowRentExemption",
    );

    send(&mut h.svm, &executor, execute_ix(h.vault, exact, h.admin.pubkey(), Some(dest))).unwrap();
    assert_eq!(balance_of(&h.svm, dest), max_withdrawable);
    assert_eq!(balance_of(&h.svm, h.vault), rent_min);
}

#[test]
fn admin_can_run_several_vaults_and_proposal_only_acts_on_its_own_vault() {
    let mut h = setup();
    let second_vault = vault_pda(h.admin.pubkey(), 1);
    send(&mut h.svm, &h.admin, initialize_ix(h.admin.pubkey(), second_vault, 1, INITIAL_DELAY)).unwrap();
    send(&mut h.svm, &h.admin, system_instruction::transfer(&h.admin.pubkey(), &second_vault, VAULT_DEPOSIT)).unwrap();

    let dest = Pubkey::new_unique();
    let (proposal, eta) = h.propose_withdrawal(dest, WITHDRAWAL_AMOUNT);
    let executor = funded_signer(&mut h.svm, ONE_SOL);

    warp_to(&mut h.svm, eta);
    assert_failed_with(
        send(&mut h.svm, &executor, execute_ix(second_vault, proposal, h.admin.pubkey(), Some(dest))),
        "WrongVault",
    );
    assert_failed_with(send(&mut h.svm, &h.admin, cancel_ix(h.admin.pubkey(), second_vault, proposal)), "WrongVault");
    assert_eq!(balance_of(&h.svm, dest), 0);
    assert!(account_exists(&h.svm, proposal));
}

#[test]
fn delay_change_waits_out_current_delay_and_applies_to_next_proposal_only() {
    let mut h = setup();
    let dest_before = Pubkey::new_unique();
    let dest_after = Pubkey::new_unique();
    let new_delay = 7200;

    let (delay_proposal, delay_eta) = h.propose_delay(new_delay);
    let (earlier_withdrawal, earlier_eta) = h.propose_withdrawal(dest_before, WITHDRAWAL_AMOUNT);

    let executor = funded_signer(&mut h.svm, ONE_SOL);
    warp_to(&mut h.svm, delay_eta - 1);
    assert_failed_with(
        send(&mut h.svm, &executor, execute_ix(h.vault, delay_proposal, h.admin.pubkey(), None)),
        "NotReady",
    );

    warp_to(&mut h.svm, delay_eta);
    send(&mut h.svm, &executor, execute_ix(h.vault, delay_proposal, h.admin.pubkey(), None)).unwrap();
    assert_eq!(read_vault(&h.svm, h.vault).delay, new_delay);
    assert_eq!(read_proposal(&h.svm, earlier_withdrawal).eta, earlier_eta);

    let (later_withdrawal, later_eta) = h.propose_withdrawal(dest_after, WITHDRAWAL_AMOUNT);
    assert_eq!(later_eta, delay_eta + new_delay);
    assert_eq!(read_proposal(&h.svm, later_withdrawal).eta, later_eta);
}

#[test]
fn delay_change_must_stay_within_bounds() {
    let mut h = setup();
    let p = h.next_proposal();
    for bad_delay in [-1, 0, MAX_DELAY + 1] {
        assert_failed_with(
            send(&mut h.svm, &h.admin, propose_set_delay_ix(h.admin.pubkey(), h.vault, p, bad_delay)),
            "InvalidDelay",
        );
    }
    assert!(!account_exists(&h.svm, p));
}

#[test]
fn closed_proposal_cannot_be_revived_and_reexecuted_in_same_transaction() {
    let mut h = setup();
    let dest = Pubkey::new_unique();
    let (proposal, eta) = h.propose_withdrawal(dest, WITHDRAWAL_AMOUNT);
    let executor = funded_signer(&mut h.svm, 2 * ONE_SOL);
    let rent = h.svm.minimum_balance_for_rent_exemption(PROPOSAL_SPACE);

    warp_to(&mut h.svm, eta);
    let result = send_many(
        &mut h.svm,
        &executor,
        &[&executor],
        &[
            execute_ix(h.vault, proposal, h.admin.pubkey(), Some(dest)),
            system_instruction::transfer(&executor.pubkey(), &proposal, rent),
            execute_ix(h.vault, proposal, h.admin.pubkey(), Some(dest)),
        ],
    );
    assert!(result.is_err(), "same-tx revival must fail");
    assert_eq!(balance_of(&h.svm, dest), 0);
}

#[test]
fn vault_and_proposal_cannot_be_swapped_and_uninitialized_accounts_are_rejected() {
    let mut h = setup();
    let dest = Pubkey::new_unique();
    let (proposal, eta) = h.propose_withdrawal(dest, WITHDRAWAL_AMOUNT);
    let attacker = funded_signer(&mut h.svm, 2 * ONE_SOL);

    warp_to(&mut h.svm, eta);
    assert_failed_with(
        send(&mut h.svm, &attacker, execute_ix(proposal, h.vault, h.admin.pubkey(), Some(dest))),
        "AccountDiscriminatorMismatch",
    );
    assert_failed_with(
        send(&mut h.svm, &h.admin, cancel_ix(h.admin.pubkey(), proposal, h.vault)),
        "AccountDiscriminatorMismatch",
    );

    let fake_vault = Keypair::new();
    let fake_proposal = Keypair::new();
    let vault_rent = h.svm.minimum_balance_for_rent_exemption(VAULT_SPACE);
    let proposal_rent = h.svm.minimum_balance_for_rent_exemption(PROPOSAL_SPACE);
    send_many(
        &mut h.svm,
        &attacker,
        &[&attacker, &fake_vault, &fake_proposal],
        &[
            system_instruction::create_account(
                &attacker.pubkey(),
                &fake_vault.pubkey(),
                vault_rent,
                VAULT_SPACE as u64,
                &timelock::id(),
            ),
            system_instruction::create_account(
                &attacker.pubkey(),
                &fake_proposal.pubkey(),
                proposal_rent,
                PROPOSAL_SPACE as u64,
                &timelock::id(),
            ),
        ],
    )
    .unwrap();

    let bad_p = proposal_pda(fake_vault.pubkey(), 0);
    assert_failed_with(
        send(&mut h.svm, &h.admin, propose_withdraw_ix(h.admin.pubkey(), fake_vault.pubkey(), bad_p, dest, ONE_SOL)),
        "AccountDiscriminatorMismatch",
    );
    assert_failed_with(
        send(&mut h.svm, &attacker, execute_ix(h.vault, fake_proposal.pubkey(), h.admin.pubkey(), Some(dest))),
        "AccountDiscriminatorMismatch",
    );
    assert_failed_with(
        send(&mut h.svm, &h.admin, cancel_ix(h.admin.pubkey(), h.vault, fake_proposal.pubkey())),
        "AccountDiscriminatorMismatch",
    );
}

#[test]
fn execute_rejects_missing_destination_and_unexpected_or_trailing_accounts() {
    let mut h = setup();
    let dest = Pubkey::new_unique();
    let (withdraw_p, eta1) = h.propose_withdrawal(dest, WITHDRAWAL_AMOUNT);
    let (delay_p, eta2) = h.propose_delay(7200);
    let executor = funded_signer(&mut h.svm, ONE_SOL);

    warp_to(&mut h.svm, eta1.max(eta2));

    assert_failed_with(
        send(&mut h.svm, &executor, execute_ix(h.vault, withdraw_p, h.admin.pubkey(), None)),
        "WrongDestination",
    );
    assert_failed_with(
        send(&mut h.svm, &executor, execute_ix(h.vault, delay_p, h.admin.pubkey(), Some(dest))),
        "UnexpectedAccount",
    );

    let mut trailing = execute_ix(h.vault, withdraw_p, h.admin.pubkey(), Some(dest));
    trailing.accounts.push(AccountMeta::new_readonly(Pubkey::new_unique(), false));
    assert_failed_with(send(&mut h.svm, &executor, trailing), "UnexpectedAccount");

    let mut delay_trailing = execute_ix(h.vault, delay_p, h.admin.pubkey(), None);
    delay_trailing.accounts.push(AccountMeta::new_readonly(Pubkey::new_unique(), false));
    assert_failed_with(send(&mut h.svm, &executor, delay_trailing), "UnexpectedAccount");
}
