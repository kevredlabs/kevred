use std::path::PathBuf;

use anchor_lang::{
    prelude::Pubkey,
    solana_program::{instruction::Instruction, system_program},
    AccountDeserialize, InstructionData, ToAccountMetas,
};
use kevred_program::{accounts, instruction, ImageRecord, IMAGE_SEED};
use litesvm::LiteSVM;
use solana_clock::Clock;
use solana_keypair::Keypair;
use solana_message::{Message, VersionedMessage};
use solana_signer::Signer;
use solana_transaction::versioned::VersionedTransaction;

const SIGNED_AT: i64 = 1_700_000_000;

#[test]
fn register_stores_digest_signer_and_bump() {
    let mut env = TestEnv::new();
    let digest = [7u8; 32];
    let record = env.record_address(&digest);

    env.register(&env.payer.insecure_clone(), digest)
        .expect("register");

    let state = env.load_record(&record);
    let (_, bump) = Pubkey::find_program_address(&[IMAGE_SEED, &digest], &kevred_program::ID);

    assert_eq!(state.digest, digest);
    assert_eq!(state.signer, env.payer.pubkey());
    assert_eq!(state.bump, bump);
    assert_eq!(state.signed_at, SIGNED_AT);
}

#[test]
fn register_accepts_a_second_digest() {
    let mut env = TestEnv::new();
    let first = [1u8; 32];
    let second = [2u8; 32];

    env.register(&env.payer.insecure_clone(), first)
        .expect("first digest");
    env.register(&env.payer.insecure_clone(), second)
        .expect("second digest");

    assert_eq!(env.load_record(&env.record_address(&first)).digest, first);
    assert_eq!(env.load_record(&env.record_address(&second)).digest, second);
}

#[test]
fn register_rejects_a_second_writer() {
    let mut env = TestEnv::new();
    let digest = [9u8; 32];

    env.register(&env.payer.insecure_clone(), digest)
        .expect("first register");

    let other = Keypair::new();
    env.svm.airdrop(&other.pubkey(), 1_000_000_000).unwrap();
    let err = env
        .register(&other, digest)
        .expect_err("second register must fail");
    assert!(
        err.contains("already in use") || err.contains("custom program error"),
        "unexpected error: {err}"
    );

    let state = env.load_record(&env.record_address(&digest));
    assert_eq!(state.signer, env.payer.pubkey());
}

#[test]
fn register_rejects_zero_digest() {
    let mut env = TestEnv::new();
    let err = env
        .register(&env.payer.insecure_clone(), [0u8; 32])
        .expect_err("zero digest must fail");
    assert!(
        err.contains("InvalidDigest") || err.contains("custom program error: 0x1770"),
        "unexpected error: {err}"
    );
}

struct TestEnv {
    svm: LiteSVM,
    payer: Keypair,
}

impl TestEnv {
    fn new() -> Self {
        let mut svm = LiteSVM::new();
        svm.add_program(kevred_program::ID, &program_bytes())
            .expect("load kevred program");
        let mut clock = svm.get_sysvar::<Clock>();
        clock.unix_timestamp = SIGNED_AT;
        svm.set_sysvar(&clock);

        let payer = Keypair::new();
        svm.airdrop(&payer.pubkey(), 2_000_000_000).unwrap();
        Self { svm, payer }
    }

    fn record_address(&self, digest: &[u8; 32]) -> Pubkey {
        Pubkey::find_program_address(&[IMAGE_SEED, digest], &kevred_program::ID).0
    }

    fn load_record(&self, record: &Pubkey) -> ImageRecord {
        let account = self.svm.get_account(record).expect("record account");
        let mut data: &[u8] = &account.data;
        ImageRecord::try_deserialize(&mut data).unwrap()
    }

    fn register(&mut self, signer: &Keypair, digest: [u8; 32]) -> Result<(), String> {
        let record = self.record_address(&digest);
        let ix = Instruction::new_with_bytes(
            kevred_program::ID,
            &instruction::Register { digest }.data(),
            accounts::Register {
                signer: signer.pubkey(),
                record,
                system_program: system_program::ID,
            }
            .to_account_metas(None),
        );
        let blockhash = self.svm.latest_blockhash();
        let message = Message::new_with_blockhash(&[ix], Some(&signer.pubkey()), &blockhash);
        let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(message), &[signer])
            .map_err(|err| err.to_string())?;
        self.svm
            .send_transaction(tx)
            .map(|_| ())
            .map_err(|err| format!("{err:?}"))
    }
}

fn program_bytes() -> Vec<u8> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/deploy/kevred_program.so");
    std::fs::read(&path).unwrap_or_else(|err| {
        panic!(
            "build the program first with `anchor build` ({}): {err}",
            path.display()
        )
    })
}
