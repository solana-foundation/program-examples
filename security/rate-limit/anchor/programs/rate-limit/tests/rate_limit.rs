use anchor_lang::{
    solana_program::{clock::Clock, instruction::Instruction, program_pack::Pack, pubkey::Pubkey, system_program},
    AccountDeserialize, Discriminator, InstructionData, Space, ToAccountMetas,
};
use anchor_spl::{
    associated_token::{
        get_associated_token_address,
        spl_associated_token_account::instruction::create_associated_token_account_idempotent,
        ID as ASSOCIATED_TOKEN_PROGRAM_ID,
    },
    token::{spl_token, ID as TOKEN_PROGRAM_ID},
};
use litesvm::LiteSVM;
use rate_limit::{accounts, instruction, BucketKind, BucketLimit, Vault, BUCKET_COUNT};
use solana_keypair::Keypair;
use solana_message::{Message, VersionedMessage};
use solana_signer::Signer;
use solana_system_interface::instruction as system_instruction;
use solana_transaction::versioned::VersionedTransaction;

const ONE_SOL: u64 = 1_000_000_000;
const TOKEN_UNIT: u64 = 1_000_000; // 6 decimals
const BURST_CAP: u64 = 100 * TOKEN_UNIT;
const BURST_WINDOW: u64 = 60;
const DAILY_CAP: u64 = 300 * TOKEN_UNIT;
const DAILY_WINDOW: u64 = 3_600;
const VAULT_FUNDING: u64 = 1_000 * TOKEN_UNIT;
const START_TIME: i64 = 1_700_000_000;
const VAULT_SPACE: usize = Vault::DISCRIMINATOR.len() + Vault::INIT_SPACE;

const DEFAULT_LIMITS: [BucketLimit; BUCKET_COUNT] = [
    BucketLimit { kind: BucketKind::Amount, capacity: BURST_CAP, window_secs: BURST_WINDOW },
    BucketLimit { kind: BucketKind::Amount, capacity: DAILY_CAP, window_secs: DAILY_WINDOW },
];

struct Harness {
    svm: LiteSVM,
    admin: Keypair,
    mint: Pubkey,
    mint_authority: Keypair,
    vault: Pubkey,
    vault_ata: Pubkey,
}

fn vault_pda(admin: Pubkey, id: u64) -> (Pubkey, u8) {
    Pubkey::find_program_address(&[Vault::SEED_PREFIX, admin.as_ref(), &id.to_le_bytes()], &rate_limit::id())
}

fn ata_address(owner: Pubkey, mint: Pubkey) -> Pubkey {
    get_associated_token_address(&owner, &mint)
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

fn warp_by(svm: &mut LiteSVM, delta_secs: i64) {
    let current = svm.get_sysvar::<Clock>().unix_timestamp;
    warp_to(svm, current + delta_secs);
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

fn create_mint(svm: &mut LiteSVM, payer: &Keypair, authority: Pubkey) -> Pubkey {
    let mint = Keypair::new();
    let space = spl_token::state::Mint::LEN;
    let rent = svm.minimum_balance_for_rent_exemption(space);
    send_many(
        svm,
        payer,
        &[payer, &mint],
        &[
            system_instruction::create_account(&payer.pubkey(), &mint.pubkey(), rent, space as u64, &TOKEN_PROGRAM_ID),
            spl_token::instruction::initialize_mint2(&TOKEN_PROGRAM_ID, &mint.pubkey(), &authority, None, 6).unwrap(),
        ],
    )
    .unwrap();
    mint.pubkey()
}

fn create_ata(svm: &mut LiteSVM, payer: &Keypair, owner: Pubkey, mint: Pubkey) -> Pubkey {
    let ata = ata_address(owner, mint);
    send(svm, payer, create_associated_token_account_idempotent(&payer.pubkey(), &owner, &mint, &TOKEN_PROGRAM_ID))
        .unwrap();
    ata
}

fn mint_to(svm: &mut LiteSVM, payer: &Keypair, authority: &Keypair, mint: Pubkey, dest: Pubkey, amount: u64) {
    let ix =
        spl_token::instruction::mint_to(&TOKEN_PROGRAM_ID, &mint, &dest, &authority.pubkey(), &[], amount).unwrap();
    let signers: Vec<&Keypair> =
        if payer.pubkey() == authority.pubkey() { vec![payer] } else { vec![payer, authority] };
    send_many(svm, payer, &signers, &[ix]).unwrap();
}

fn token_balance(svm: &LiteSVM, token_account: Pubkey) -> u64 {
    let account = svm.get_account(&token_account).expect("token account should exist");
    spl_token::state::Account::unpack(&account.data).unwrap().amount
}

fn read_vault(svm: &LiteSVM, vault: Pubkey) -> Vault {
    let account = svm.get_account(&vault).expect("vault account should exist");
    assert_eq!(account.owner, rate_limit::id());
    assert_eq!(account.data.len(), VAULT_SPACE);
    let mut bytes = account.data.as_slice();
    Vault::try_deserialize(&mut bytes).unwrap()
}

fn account_exists(svm: &LiteSVM, address: Pubkey) -> bool {
    svm.get_account(&address).is_some_and(|account| account.lamports > 0)
}

fn initialize_ix(
    admin: Pubkey,
    vault: Pubkey,
    mint: Pubkey,
    vault_token_account: Pubkey,
    id: u64,
    limits: [BucketLimit; BUCKET_COUNT],
) -> Instruction {
    Instruction::new_with_bytes(
        rate_limit::id(),
        &instruction::Initialize { id, limits }.data(),
        accounts::Initialize {
            admin,
            vault,
            mint,
            vault_token_account,
            token_program: TOKEN_PROGRAM_ID,
            associated_token_program: ASSOCIATED_TOKEN_PROGRAM_ID,
            system_program: system_program::ID,
        }
        .to_account_metas(None),
    )
}

fn withdraw_ix(
    admin: Pubkey,
    vault: Pubkey,
    vault_token_account: Pubkey,
    destination_token_account: Pubkey,
    amount: u64,
) -> Instruction {
    Instruction::new_with_bytes(
        rate_limit::id(),
        &instruction::Withdraw { amount }.data(),
        accounts::Withdraw {
            admin,
            vault,
            vault_token_account,
            destination_token_account,
            token_program: TOKEN_PROGRAM_ID,
        }
        .to_account_metas(None),
    )
}

fn strip_signer(mut ix: Instruction, target: Pubkey) -> Instruction {
    for meta in &mut ix.accounts {
        if meta.pubkey == target {
            meta.is_signer = false;
        }
    }
    ix
}

fn setup() -> Harness {
    let mut svm = LiteSVM::new();
    let bytes = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/deploy/rate_limit.so"));
    svm.add_program(rate_limit::id(), bytes).unwrap();
    warp_to(&mut svm, START_TIME);

    let admin = funded_signer(&mut svm, 20 * ONE_SOL);
    let mint_authority = funded_signer(&mut svm, 5 * ONE_SOL);
    let mint = create_mint(&mut svm, &admin, mint_authority.pubkey());

    let (vault, _) = vault_pda(admin.pubkey(), 0);
    let vault_ata = ata_address(vault, mint);
    send(&mut svm, &admin, initialize_ix(admin.pubkey(), vault, mint, vault_ata, 0, DEFAULT_LIMITS)).unwrap();
    mint_to(&mut svm, &admin, &mint_authority, mint, vault_ata, VAULT_FUNDING);

    Harness { svm, admin, mint, mint_authority, vault, vault_ata }
}

impl Harness {
    fn init_funded_vault(
        &mut self,
        id: u64,
        funding: u64,
        limits: [BucketLimit; BUCKET_COUNT],
        mint: Pubkey,
    ) -> (Pubkey, Pubkey) {
        let (vault, _) = vault_pda(self.admin.pubkey(), id);
        let ata = ata_address(vault, mint);
        send(&mut self.svm, &self.admin, initialize_ix(self.admin.pubkey(), vault, mint, ata, id, limits)).unwrap();
        if funding > 0 {
            mint_to(&mut self.svm, &self.admin, &self.mint_authority, mint, ata, funding);
        }
        (vault, ata)
    }
}

#[test]
fn initializes_vault_ata_and_both_inline_buckets_full() {
    let h = setup();
    let (_, expected_bump) = vault_pda(h.admin.pubkey(), 0);
    let state = read_vault(&h.svm, h.vault);

    assert_eq!(state.bump, expected_bump);
    assert_eq!(state.id, 0);
    assert_eq!(state.admin, h.admin.pubkey());
    assert_eq!(state.mint, h.mint);
    assert_eq!(state.last_update, START_TIME);
    assert_eq!(state.buckets[0].kind, BucketKind::Amount);
    assert_eq!(state.buckets[0].capacity, BURST_CAP);
    assert_eq!(state.buckets[0].window_secs, BURST_WINDOW);
    assert_eq!(state.buckets[0].available, BURST_CAP);
    assert_eq!(state.buckets[0].carry, 0);
    assert_eq!(state.buckets[1].kind, BucketKind::Amount);
    assert_eq!(state.buckets[1].capacity, DAILY_CAP);
    assert_eq!(state.buckets[1].window_secs, DAILY_WINDOW);
    assert_eq!(state.buckets[1].available, DAILY_CAP);
    assert_eq!(state.buckets[1].carry, 0);
    assert_eq!(token_balance(&h.svm, h.vault_ata), VAULT_FUNDING);
}

#[test]
fn initializes_prefunded_vault_and_precreated_ata_and_rejects_reinit() {
    let mut h = setup();
    let stranger = funded_signer(&mut h.svm, 10 * ONE_SOL);
    let (prefunded_vault, _) = vault_pda(h.admin.pubkey(), 42);
    let precreated_ata = create_ata(&mut h.svm, &stranger, prefunded_vault, h.mint);
    mint_to(&mut h.svm, &h.admin, &h.mint_authority, h.mint, precreated_ata, 50 * TOKEN_UNIT);

    let prefund = h.svm.minimum_balance_for_rent_exemption(0);
    send(&mut h.svm, &stranger, system_instruction::transfer(&stranger.pubkey(), &prefunded_vault, prefund)).unwrap();

    send(
        &mut h.svm,
        &h.admin,
        initialize_ix(h.admin.pubkey(), prefunded_vault, h.mint, precreated_ata, 42, DEFAULT_LIMITS),
    )
    .unwrap();
    assert_eq!(read_vault(&h.svm, prefunded_vault).id, 42);
    assert_eq!(token_balance(&h.svm, precreated_ata), 50 * TOKEN_UNIT);

    // Second initialize on an existing vault must fail.
    let reinit = send(
        &mut h.svm,
        &h.admin,
        initialize_ix(h.admin.pubkey(), prefunded_vault, h.mint, precreated_ata, 42, DEFAULT_LIMITS),
    );
    assert!(reinit.is_err());
}

#[test]
fn initialize_rejects_invalid_limits_missing_signature_wrong_pda_ata_mint_and_programs() {
    let mut h = setup();
    let fee_payer = funded_signer(&mut h.svm, 10 * ONE_SOL);

    let bad_limit_sets = [
        [BucketLimit { kind: BucketKind::Amount, capacity: 0, window_secs: BURST_WINDOW }, DEFAULT_LIMITS[1]],
        [BucketLimit { kind: BucketKind::Amount, capacity: BURST_CAP, window_secs: 0 }, DEFAULT_LIMITS[1]],
        [DEFAULT_LIMITS[0], BucketLimit { kind: BucketKind::Amount, capacity: 0, window_secs: DAILY_WINDOW }],
        [DEFAULT_LIMITS[0], BucketLimit { kind: BucketKind::Amount, capacity: DAILY_CAP, window_secs: 0 }],
    ];
    for (i, limits) in bad_limit_sets.into_iter().enumerate() {
        let id = 10 + i as u64;
        let (v, _) = vault_pda(h.admin.pubkey(), id);
        let ata = ata_address(v, h.mint);
        assert_failed_with(
            send(&mut h.svm, &h.admin, initialize_ix(h.admin.pubkey(), v, h.mint, ata, id, limits)),
            "InvalidLimits",
        );
        assert!(!account_exists(&h.svm, v));
    }

    // Missing admin signature.
    let (v, _) = vault_pda(h.admin.pubkey(), 99);
    let ata = ata_address(v, h.mint);
    assert_failed_with(
        send(
            &mut h.svm,
            &fee_payer,
            strip_signer(initialize_ix(h.admin.pubkey(), v, h.mint, ata, 99, DEFAULT_LIMITS), h.admin.pubkey()),
        ),
        "AccountNotSigner",
    );

    // Wrong PDA for id.
    let (wrong_v, _) = vault_pda(h.admin.pubkey(), 100);
    assert_failed_with(
        send(
            &mut h.svm,
            &h.admin,
            initialize_ix(h.admin.pubkey(), wrong_v, h.mint, ata_address(wrong_v, h.mint), 99, DEFAULT_LIMITS),
        ),
        "ConstraintSeeds",
    );

    // Wrong vault ATA (uninitialized wrong address and existing wrong-owner ATA).
    let wrong_ata = ata_address(Pubkey::new_unique(), h.mint);
    assert!(
        send(&mut h.svm, &h.admin, initialize_ix(h.admin.pubkey(), v, h.mint, wrong_ata, 99, DEFAULT_LIMITS)).is_err()
    );
    let other_ata = create_ata(&mut h.svm, &h.admin, Pubkey::new_unique(), h.mint);
    assert_failed_with(
        send(&mut h.svm, &h.admin, initialize_ix(h.admin.pubkey(), v, h.mint, other_ata, 99, DEFAULT_LIMITS)),
        "ConstraintTokenOwner",
    );

    // Uninitialized mint.
    let fake_mint = Pubkey::new_unique();
    assert_failed_with(
        send(
            &mut h.svm,
            &h.admin,
            initialize_ix(h.admin.pubkey(), v, fake_mint, ata_address(v, fake_mint), 99, DEFAULT_LIMITS),
        ),
        "AccountNotInitialized",
    );

    // Wrong program IDs (token, ATA, system).
    for idx in [4usize, 5, 6] {
        let mut ix = initialize_ix(h.admin.pubkey(), v, h.mint, ata, 99, DEFAULT_LIMITS);
        ix.accounts[idx].pubkey = Pubkey::new_unique();
        assert_failed_with(send(&mut h.svm, &h.admin, ix), "InvalidProgramId");
    }
}

#[test]
fn enforces_both_burst_and_sustained_buckets_on_every_withdrawal() {
    let mut h = setup();
    let dest = create_ata(&mut h.svm, &h.admin, Pubkey::new_unique(), h.mint);

    // Exhaust burst bucket (100 tokens).
    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, h.vault_ata, dest, BURST_CAP)).unwrap();
    let after_first = read_vault(&h.svm, h.vault);
    assert_eq!(after_first.buckets[0].available, 0);
    assert_eq!(after_first.buckets[1].available, 200 * TOKEN_UNIT);

    // Even 1 base unit over burst fails immediately.
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, h.vault_ata, dest, 1)),
        "RateLimited",
    );

    // Wait 60s -> burst refills to 100, sustained refills by 5 (to 205). Withdraw 100 -> sustained = 105.
    warp_by(&mut h.svm, BURST_WINDOW as i64);
    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, h.vault_ata, dest, BURST_CAP)).unwrap();
    assert_eq!(read_vault(&h.svm, h.vault).buckets[1].available, 105 * TOKEN_UNIT);

    // Wait 60s -> burst = 100, sustained = 110. Withdraw 100 -> sustained = 10.
    warp_by(&mut h.svm, BURST_WINDOW as i64);
    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, h.vault_ata, dest, BURST_CAP)).unwrap();
    assert_eq!(read_vault(&h.svm, h.vault).buckets[1].available, 10 * TOKEN_UNIT);

    // Wait 60s -> burst = 100, sustained = 15. Withdrawing 16 fails on sustained bucket.
    warp_by(&mut h.svm, BURST_WINDOW as i64);
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, h.vault_ata, dest, 16 * TOKEN_UNIT)),
        "RateLimited",
    );

    // Withdrawing exactly 15 succeeds and leaves burst at 85, sustained at 0.
    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, h.vault_ata, dest, 15 * TOKEN_UNIT)).unwrap();
    let final_state = read_vault(&h.svm, h.vault);
    assert_eq!(final_state.buckets[0].available, 85 * TOKEN_UNIT);
    assert_eq!(final_state.buckets[1].available, 0);
    assert_eq!(token_balance(&h.svm, dest), 315 * TOKEN_UNIT);
}

#[test]
fn enforces_count_buckets_call_cap_and_cooldown_alongside_amount_buckets() {
    let mut h = setup();
    let dest = create_ata(&mut h.svm, &h.admin, Pubkey::new_unique(), h.mint);

    // Mixed vault: Amount cap (100 tokens / 60s) + Count cap (2 withdrawals / 60s).
    let (counted_vault, counted_ata) = h.init_funded_vault(
        20,
        VAULT_FUNDING,
        [
            BucketLimit { kind: BucketKind::Amount, capacity: BURST_CAP, window_secs: 60 },
            BucketLimit { kind: BucketKind::Count, capacity: 2, window_secs: 60 },
        ],
        h.mint,
    );

    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), counted_vault, counted_ata, dest, TOKEN_UNIT)).unwrap();
    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), counted_vault, counted_ata, dest, TOKEN_UNIT)).unwrap();
    let state = read_vault(&h.svm, counted_vault);
    assert_eq!(state.buckets[0].available, BURST_CAP - 2 * TOKEN_UNIT);
    assert_eq!(state.buckets[1].available, 0);

    // Third withdrawal blocked until 30s pass (refilling 1 call).
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), counted_vault, counted_ata, dest, TOKEN_UNIT)),
        "RateLimited",
    );
    warp_by(&mut h.svm, 29);
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), counted_vault, counted_ata, dest, TOKEN_UNIT)),
        "RateLimited",
    );
    warp_by(&mut h.svm, 1);
    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), counted_vault, counted_ata, dest, TOKEN_UNIT)).unwrap();
    assert_eq!(read_vault(&h.svm, counted_vault).buckets[1].available, 0);

    // Cooldown vault: Amount cap (100 tokens / 60s) + Count(1, 60s) cooldown.
    let (cooldown_vault, cooldown_ata) = h.init_funded_vault(
        21,
        VAULT_FUNDING,
        [
            BucketLimit { kind: BucketKind::Amount, capacity: BURST_CAP, window_secs: 60 },
            BucketLimit { kind: BucketKind::Count, capacity: 1, window_secs: 60 },
        ],
        h.mint,
    );

    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), cooldown_vault, cooldown_ata, dest, TOKEN_UNIT)).unwrap();
    warp_by(&mut h.svm, 59);
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), cooldown_vault, cooldown_ata, dest, TOKEN_UNIT)),
        "RateLimited",
    );

    // Idle past cooldown caps Count at 1 with carry=0, so the next call still waits a full 60s.
    warp_by(&mut h.svm, 61);
    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), cooldown_vault, cooldown_ata, dest, TOKEN_UNIT)).unwrap();
    let cd = read_vault(&h.svm, cooldown_vault);
    assert_eq!(cd.buckets[1].available, 0);
    assert_eq!(cd.buckets[1].carry, 0);
    warp_by(&mut h.svm, 59);
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), cooldown_vault, cooldown_ata, dest, TOKEN_UNIT)),
        "RateLimited",
    );
}

#[test]
fn rejects_zero_withdrawals_and_withdrawing_to_vault_ata_itself() {
    let mut h = setup();
    let dest = create_ata(&mut h.svm, &h.admin, Pubkey::new_unique(), h.mint);
    let before = read_vault(&h.svm, h.vault);

    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, h.vault_ata, dest, 0)),
        "InvalidAmount",
    );
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, h.vault_ata, h.vault_ata, 1)),
        "ConstraintDuplicateMutableAccount",
    );
    let after = read_vault(&h.svm, h.vault);
    assert_eq!(after.buckets, before.buckets);
}

#[test]
fn refills_proportionally_and_keeps_fractional_carry_across_frequent_withdrawals() {
    let mut h = setup();
    let (cap0, win0) = (1_000_000_000u64, 3_600u64);
    let (cap1, win1) = (5_000_000_000u64, 7_200u64);
    let (v, ata) = h.init_funded_vault(
        5,
        10_000_000_000,
        [
            BucketLimit { kind: BucketKind::Amount, capacity: cap0, window_secs: win0 },
            BucketLimit { kind: BucketKind::Amount, capacity: cap1, window_secs: win1 },
        ],
        h.mint,
    );
    let dest = create_ata(&mut h.svm, &h.admin, Pubkey::new_unique(), h.mint);

    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), v, ata, dest, cap0)).unwrap();

    // 10 withdrawals spaced 1s apart; without carry, fractional refills would drift downward.
    for _ in 0..10 {
        warp_by(&mut h.svm, 1);
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), v, ata, dest, 1)).unwrap();
    }

    let state = read_vault(&h.svm, v);
    let expected0 = (cap0 as u128 * 10) / win0 as u128 - 10;
    let expected_carry0 = (cap0 as u128 * 10) % win0 as u128;
    let expected1 = (cap1 - cap0) as u128 + (cap1 as u128 * 10) / win1 as u128 - 10;
    let expected_carry1 = (cap1 as u128 * 10) % win1 as u128;

    assert_eq!(state.buckets[0].available as u128, expected0);
    assert_eq!(state.buckets[0].carry as u128, expected_carry0);
    assert_eq!(state.buckets[1].available as u128, expected1);
    assert_eq!(state.buckets[1].carry as u128, expected_carry1);

    warp_by(&mut h.svm, 2 * win1 as i64 + 1);
    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), v, ata, dest, 1)).unwrap();
    let refilled = read_vault(&h.svm, v);
    assert_eq!(refilled.buckets[0].available, cap0 - 1);
    assert_eq!(refilled.buckets[0].carry, 0);
    assert_eq!(refilled.buckets[1].available, cap1 - 1);
    assert_eq!(refilled.buckets[1].carry, 0);
}

#[test]
fn caps_refill_at_capacity_and_ignores_backward_clocks() {
    let mut h = setup();
    let dest = create_ata(&mut h.svm, &h.admin, Pubkey::new_unique(), h.mint);

    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, h.vault_ata, dest, BURST_CAP)).unwrap();

    // Backward clock does not refill or move last_update backwards.
    warp_to(&mut h.svm, START_TIME - 500);
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, h.vault_ata, dest, 1)),
        "RateLimited",
    );
    assert_eq!(read_vault(&h.svm, h.vault).last_update, START_TIME);

    // Huge idle period caps both buckets at capacity with carry = 0.
    warp_to(&mut h.svm, START_TIME + 100_000);
    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, h.vault_ata, dest, 1)).unwrap();
    let state = read_vault(&h.svm, h.vault);
    assert_eq!(state.buckets[0].available, BURST_CAP - 1);
    assert_eq!(state.buckets[0].carry, 0);
    assert_eq!(state.buckets[1].available, DAILY_CAP - 1);
    assert_eq!(state.buckets[1].carry, 0);
}

#[test]
fn handles_u64_max_capacity_and_huge_elapsed_without_overflow() {
    let mut h = setup();
    let (v, ata) = h.init_funded_vault(
        6,
        10 * TOKEN_UNIT,
        [
            BucketLimit { kind: BucketKind::Amount, capacity: u64::MAX, window_secs: 60 },
            BucketLimit { kind: BucketKind::Amount, capacity: u64::MAX, window_secs: 3_600 },
        ],
        h.mint,
    );
    let dest = create_ata(&mut h.svm, &h.admin, Pubkey::new_unique(), h.mint);

    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), v, ata, dest, TOKEN_UNIT)).unwrap();
    warp_by(&mut h.svm, 1_000_000_000);
    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), v, ata, dest, TOKEN_UNIT)).unwrap();
    assert_eq!(read_vault(&h.svm, v).buckets[0].available, u64::MAX - TOKEN_UNIT);
}

#[test]
fn drains_to_zero_and_rejects_over_balance_wrong_ata_non_ata_wrong_mint_and_wrong_program() {
    let mut h = setup();
    let dest = create_ata(&mut h.svm, &h.admin, Pubkey::new_unique(), h.mint);

    let deposit = 25 * TOKEN_UNIT;
    let (small_vault, small_ata) = h.init_funded_vault(7, deposit, DEFAULT_LIMITS, h.mint);

    // Over-balance fails inside SPL Token (InsufficientFunds = custom error 1).
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), small_vault, small_ata, dest, deposit + 1)),
        "Custom(1)",
    );

    // Full drain to 0 succeeds cleanly.
    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), small_vault, small_ata, dest, deposit)).unwrap();
    assert_eq!(token_balance(&h.svm, small_ata), 0);
    assert_eq!(token_balance(&h.svm, dest), deposit);

    // Passing another vault's ATA is rejected.
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, small_ata, dest, 1)),
        "ConstraintTokenOwner",
    );

    // A non-ATA token account of the same mint owned by this vault PDA is also rejected.
    let non_ata = Keypair::new();
    let token_space = spl_token::state::Account::LEN;
    let token_rent = h.svm.minimum_balance_for_rent_exemption(token_space);
    send_many(
        &mut h.svm,
        &h.admin,
        &[&h.admin, &non_ata],
        &[
            system_instruction::create_account(
                &h.admin.pubkey(),
                &non_ata.pubkey(),
                token_rent,
                token_space as u64,
                &TOKEN_PROGRAM_ID,
            ),
            spl_token::instruction::initialize_account3(&TOKEN_PROGRAM_ID, &non_ata.pubkey(), &h.mint, &h.vault)
                .unwrap(),
        ],
    )
    .unwrap();
    mint_to(&mut h.svm, &h.admin, &h.mint_authority, h.mint, non_ata.pubkey(), 10 * TOKEN_UNIT);
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, non_ata.pubkey(), dest, 1)),
        "ConstraintAssociated",
    );

    // A token account for a different mint owned by this vault PDA is also rejected.
    let other_mint = create_mint(&mut h.svm, &h.admin, h.mint_authority.pubkey());
    let wrong_mint_vault_ata = create_ata(&mut h.svm, &h.admin, h.vault, other_mint);
    mint_to(&mut h.svm, &h.admin, &h.mint_authority, other_mint, wrong_mint_vault_ata, 10 * TOKEN_UNIT);
    let wrong_mint_dest = create_ata(&mut h.svm, &h.admin, Pubkey::new_unique(), other_mint);
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, wrong_mint_vault_ata, wrong_mint_dest, 1)),
        "ConstraintAssociated",
    );

    // Destination ATA for a different mint is rejected.
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, h.vault_ata, wrong_mint_dest, 1)),
        "ConstraintTokenMint",
    );

    // Wrong token program is rejected.
    let mut bad_prog_ix = withdraw_ix(h.admin.pubkey(), h.vault, h.vault_ata, dest, 1);
    bad_prog_ix.accounts[4].pubkey = Pubkey::new_unique();
    assert_failed_with(send(&mut h.svm, &h.admin, bad_prog_ix), "InvalidProgramId");
}

#[test]
fn rejects_withdraw_without_admin_signature_or_from_wrong_authority() {
    let mut h = setup();
    let fee_payer = funded_signer(&mut h.svm, 10 * ONE_SOL);
    let impostor = funded_signer(&mut h.svm, 10 * ONE_SOL);
    let dest = create_ata(&mut h.svm, &h.admin, Pubkey::new_unique(), h.mint);
    let before = read_vault(&h.svm, h.vault);

    assert_failed_with(
        send(&mut h.svm, &impostor, withdraw_ix(impostor.pubkey(), h.vault, h.vault_ata, dest, 1)),
        "Unauthorized",
    );
    assert_failed_with(
        send(
            &mut h.svm,
            &fee_payer,
            strip_signer(withdraw_ix(h.admin.pubkey(), h.vault, h.vault_ata, dest, 1), h.admin.pubkey()),
        ),
        "AccountNotSigner",
    );
    assert_eq!(read_vault(&h.svm, h.vault).buckets, before.buckets);
}

#[test]
fn admin_can_run_several_vaults_with_independent_limits_and_mints() {
    let mut h = setup();
    let other_mint = create_mint(&mut h.svm, &h.admin, h.mint_authority.pubkey());
    let second_limits = [
        BucketLimit { kind: BucketKind::Amount, capacity: 50 * TOKEN_UNIT, window_secs: BURST_WINDOW },
        BucketLimit { kind: BucketKind::Amount, capacity: 150 * TOKEN_UNIT, window_secs: DAILY_WINDOW },
    ];
    let (second_vault, second_ata) = h.init_funded_vault(1, VAULT_FUNDING, second_limits, other_mint);
    let dest_a = create_ata(&mut h.svm, &h.admin, Pubkey::new_unique(), h.mint);
    let dest_b = create_ata(&mut h.svm, &h.admin, Pubkey::new_unique(), other_mint);

    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), second_vault, second_ata, dest_b, 50 * TOKEN_UNIT))
        .unwrap();
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), second_vault, second_ata, dest_b, 1)),
        "RateLimited",
    );

    // First vault is completely unaffected.
    send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), h.vault, h.vault_ata, dest_a, BURST_CAP)).unwrap();
    assert_eq!(token_balance(&h.svm, dest_a), BURST_CAP);
    assert_eq!(token_balance(&h.svm, dest_b), 50 * TOKEN_UNIT);
}

#[test]
fn rejects_uninitialized_program_owned_accounts_and_wrong_owner() {
    let mut h = setup();
    let dest = create_ata(&mut h.svm, &h.admin, Pubkey::new_unique(), h.mint);

    // Program-owned zeroed account fails discriminator check.
    let fake_vault = Keypair::new();
    let rent = h.svm.minimum_balance_for_rent_exemption(VAULT_SPACE);
    send_many(
        &mut h.svm,
        &h.admin,
        &[&h.admin, &fake_vault],
        &[system_instruction::create_account(
            &h.admin.pubkey(),
            &fake_vault.pubkey(),
            rent,
            VAULT_SPACE as u64,
            &rate_limit::id(),
        )],
    )
    .unwrap();
    let fake_ata = create_ata(&mut h.svm, &h.admin, fake_vault.pubkey(), h.mint);
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), fake_vault.pubkey(), fake_ata, dest, 1)),
        "AccountDiscriminatorMismatch",
    );

    // System-owned account fails owner check.
    let stranger = funded_signer(&mut h.svm, ONE_SOL);
    let stranger_ata = create_ata(&mut h.svm, &h.admin, stranger.pubkey(), h.mint);
    assert_failed_with(
        send(&mut h.svm, &h.admin, withdraw_ix(h.admin.pubkey(), stranger.pubkey(), stranger_ata, dest, 1)),
        "AccountOwnedByWrongProgram",
    );
}
