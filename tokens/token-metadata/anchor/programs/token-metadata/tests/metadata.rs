use anchor_lang::{
    prelude::{Instructions, Rent},
    solana_program::{instruction::Instruction, pubkey::Pubkey, system_program, sysvar::SysvarId},
    AccountDeserialize, InstructionData, ToAccountMetas,
};
use anchor_spl::{
    associated_token::{get_associated_token_address, ID as ASSOCIATED_TOKEN_PROGRAM_ID},
    metadata::{MasterEditionAccount, MetadataAccount, ID as METADATA_PROGRAM_ID},
    token::{Mint, TokenAccount, ID as TOKEN_PROGRAM_ID},
};
use litesvm::LiteSVM;
use solana_keypair::Keypair;
use solana_message::{Message, VersionedMessage};
use solana_signer::Signer;
use solana_transaction::versioned::VersionedTransaction;
use std::{fs, path::Path, process::Command, sync::Once};
use token_metadata::{accounts, instruction, state::MintConfig, TokenInfo};

fn setup() -> (LiteSVM, Keypair) {
    let mut svm = LiteSVM::new();
    let bytes = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/deploy/token_metadata.so"));
    svm.add_program(token_metadata::id(), bytes).unwrap();

    // Cargo runs these tests in parallel. Fetch one Metaplex fixture on first use.
    static PREPARE: Once = Once::new();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/token_metadata.so");
    PREPARE.call_once(|| {
        if !fixture.is_file() {
            fs::create_dir_all(fixture.parent().unwrap()).unwrap();
            let status = Command::new("solana")
                .args(["program", "dump", "-u", "m", &METADATA_PROGRAM_ID.to_string()])
                .arg(&fixture)
                .status()
                .expect("Solana CLI is required to download the Metaplex program");
            assert!(status.success(), "Failed to fetch the Metaplex program");
        }
    });
    svm.add_program_from_file(METADATA_PROGRAM_ID, fixture).unwrap();
    let payer = Keypair::new();
    svm.airdrop(&payer.pubkey(), 10_000_000_000).unwrap();
    (svm, payer)
}

fn send(svm: &mut LiteSVM, ix: Instruction, signers: &[&Keypair]) -> Result<(), Vec<String>> {
    let msg = Message::new_with_blockhash(&[ix], Some(&signers[0].pubkey()), &svm.latest_blockhash());
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), signers).unwrap();
    let result = svm.send_transaction(tx);
    svm.expire_blockhash();
    result.map(|_| ()).map_err(|err| err.meta.logs)
}

fn ix(data: impl InstructionData, accounts: impl ToAccountMetas) -> Instruction {
    Instruction::new_with_bytes(token_metadata::id(), &data.data(), accounts.to_account_metas(None))
}

fn pda(seeds: &[&[u8]]) -> Pubkey {
    Pubkey::find_program_address(seeds, &token_metadata::id()).0
}

fn metadata_pda(mint: Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[b"metadata", METADATA_PROGRAM_ID.as_ref(), mint.as_ref()], &METADATA_PROGRAM_ID).0
}

fn master_edition_pda(mint: Pubkey) -> Pubkey {
    Pubkey::find_program_address(
        &[b"metadata", METADATA_PROGRAM_ID.as_ref(), mint.as_ref(), b"edition"],
        &METADATA_PROGRAM_ID,
    )
    .0
}

fn read<T: AccountDeserialize>(svm: &LiteSVM, key: Pubkey) -> T {
    let account = svm.get_account(&key).unwrap();
    T::try_deserialize(&mut account.data.as_slice()).unwrap()
}

fn info() -> TokenInfo {
    TokenInfo { name: "Solana Gold".into(), symbol: "GOLDSOL".into(), uri: "https://example.com/gold.json".into() }
}

fn assert_mint(svm: &LiteSVM, mint: Pubkey, decimals: u8, authority: Pubkey) {
    let state: Mint = read(svm, mint);
    assert_eq!(state.decimals, decimals);
    assert_eq!(state.mint_authority, Some(authority).into());
    let address = metadata_pda(mint);
    assert_eq!(svm.get_account(&address).unwrap().owner, METADATA_PROGRAM_ID);
    let meta: MetadataAccount = read(svm, address);
    assert_eq!(meta.mint, mint);
    assert_eq!(meta.update_authority, authority);
    assert_eq!(meta.name.trim_end_matches('\0'), info().name);
    assert_eq!(meta.symbol.trim_end_matches('\0'), info().symbol);
    assert_eq!(meta.uri.trim_end_matches('\0'), info().uri);
    assert!(!meta.is_mutable);
}

#[test]
fn wallet_controls_mints_with_zero_or_nine_decimals() {
    let (mut svm, payer) = setup();
    for decimals in [0, 9] {
        let mint = Keypair::new();
        let create = ix(
            instruction::CreateWalletMint { _decimals: decimals, info: info() },
            accounts::CreateWalletMint {
                payer: payer.pubkey(),
                metadata_account: metadata_pda(mint.pubkey()),
                mint_account: mint.pubkey(),
                token_metadata_program: METADATA_PROGRAM_ID,
                token_program: TOKEN_PROGRAM_ID,
                system_program: system_program::ID,
                rent: Rent::id(),
            },
        );
        send(&mut svm, create, &[&payer, &mint]).unwrap();
        assert_mint(&svm, mint.pubkey(), decimals, payer.pubkey());
    }
}

#[test]
fn only_admin_can_request_pda_minting() {
    let (mut svm, payer) = setup();
    let mint_account = pda(&[b"mint"]);
    let mint_config = pda(&[b"mint_config"]);
    let create = ix(
        instruction::CreatePdaMint { info: info() },
        accounts::CreatePdaMint {
            payer: payer.pubkey(),
            mint_account,
            metadata_account: metadata_pda(mint_account),
            mint_config,
            token_program: TOKEN_PROGRAM_ID,
            token_metadata_program: METADATA_PROGRAM_ID,
            system_program: system_program::ID,
            rent: Rent::id(),
        },
    );
    send(&mut svm, create, &[&payer]).unwrap();
    assert_mint(&svm, mint_account, 9, mint_account);
    assert_eq!(read::<MintConfig>(&svm, mint_config).admin, payer.pubkey());

    let mint = |payer: Pubkey| {
        ix(
            instruction::MintToken { amount: 100 },
            accounts::MintToken {
                payer,
                mint_account,
                mint_config,
                associated_token_account: get_associated_token_address(&payer, &mint_account),
                token_program: TOKEN_PROGRAM_ID,
                associated_token_program: ASSOCIATED_TOKEN_PROGRAM_ID,
                system_program: system_program::ID,
            },
        )
    };
    let other = Keypair::new();
    svm.airdrop(&other.pubkey(), 1_000_000_000).unwrap();
    let logs = send(&mut svm, mint(other.pubkey()), &[&other]).unwrap_err();
    assert!(logs.iter().any(|log| log.contains("Error Code: Unauthorized")), "{logs:?}");
    assert_eq!(read::<Mint>(&svm, mint_account).supply, 0);

    send(&mut svm, mint(payer.pubkey()), &[&payer]).unwrap();
    let ata = get_associated_token_address(&payer.pubkey(), &mint_account);
    assert_eq!(read::<TokenAccount>(&svm, ata).amount, 100 * 10u64.pow(9));
}

#[test]
fn collection_authority_verifies_membership() {
    let (mut svm, payer) = setup();
    let user = payer.pubkey();
    let mint_authority = pda(&[b"authority", user.as_ref()]);
    let collection = Keypair::new();
    let nft = Keypair::new();
    let asset = |mint: Pubkey| accounts::CreateNft {
        user,
        mint,
        mint_authority,
        metadata: metadata_pda(mint),
        master_edition: master_edition_pda(mint),
        destination: get_associated_token_address(&user, &mint),
        system_program: system_program::ID,
        token_program: TOKEN_PROGRAM_ID,
        associated_token_program: ASSOCIATED_TOKEN_PROGRAM_ID,
        token_metadata_program: METADATA_PROGRAM_ID,
    };

    let create = ix(instruction::CreateCollection {}, asset(collection.pubkey()));
    send(&mut svm, create, &[&payer, &collection]).unwrap();
    let collection_mint = collection.pubkey();
    let collection_metadata = metadata_pda(collection_mint);
    let meta: MetadataAccount = read(&svm, collection_metadata);
    assert_eq!(meta.name.trim_end_matches('\0'), "DummyCollection");
    assert!(meta.collection_details.is_some());
    assert_eq!(meta.update_authority, mint_authority);

    let mint = ix(instruction::MintNft {}, accounts::MintNft { asset: asset(nft.pubkey()), collection_mint });
    send(&mut svm, mint, &[&payer, &nft]).unwrap();
    for key in [collection_mint, nft.pubkey()] {
        let destination = get_associated_token_address(&user, &key);
        assert_eq!(read::<TokenAccount>(&svm, destination).amount, 1);
        read::<MasterEditionAccount>(&svm, master_edition_pda(key));
    }
    let metadata = metadata_pda(nft.pubkey());
    let membership = |svm: &LiteSVM| read::<MetadataAccount>(svm, metadata).collection.clone().unwrap();
    assert_eq!(membership(&svm).key, collection_mint);
    assert!(!membership(&svm).verified);

    let verify = |authority| {
        ix(
            instruction::VerifyCollection {},
            accounts::VerifyCollectionMint {
                authority,
                metadata,
                mint_authority,
                collection_mint,
                collection_metadata,
                collection_master_edition: master_edition_pda(collection_mint),
                system_program: system_program::ID,
                sysvar_instruction: Instructions::id(),
                token_metadata_program: METADATA_PROGRAM_ID,
            },
        )
    };
    let other = Keypair::new();
    svm.airdrop(&other.pubkey(), 1_000_000_000).unwrap();
    let logs = send(&mut svm, verify(other.pubkey()), &[&other]).unwrap_err();
    assert!(logs.iter().any(|log| log.contains("ConstraintSeeds")), "{logs:?}");
    assert!(!membership(&svm).verified);
    send(&mut svm, verify(user), &[&payer]).unwrap();
    assert!(membership(&svm).verified);
}
