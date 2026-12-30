use std::fs;

use assert_cmd::Command;
use kevred::cluster::{DEVNET_GENESIS_HASH, MAINNET_GENESIS_HASH, verify_rpc_cluster};
use kevred::config::Config;
use kevred::paths::Paths;
use predicates::prelude::*;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn kevred(home: &TempDir) -> Command {
    let mut cmd = Command::cargo_bin("kevred").unwrap();
    cmd.env("KEVRED_HOME", home.path());
    cmd.env_remove("XDG_CONFIG_HOME");
    cmd
}

#[test]
fn generate_writes_devnet_locked_config() {
    let home = TempDir::new().unwrap();
    kevred(&home).args(["key", "generate"]).assert().success();

    let raw = fs::read_to_string(home.path().join("config.toml")).unwrap();
    assert!(raw.contains("cluster = \"devnet\""));
    assert!(raw.contains("rpc_url = \"https://api.devnet.solana.com\""));
}

#[test]
fn rejects_config_locked_to_mainnet() {
    let home = TempDir::new().unwrap();
    fs::write(
        home.path().join("config.toml"),
        "default_key = \"default\"\ncluster = \"mainnet\"\nrpc_url = \"https://api.mainnet.solana.com\"\n",
    )
    .unwrap();

    kevred(&home)
        .args(["key", "list"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("locked to devnet"));
}

#[tokio::test]
async fn verify_rpc_accepts_devnet_genesis_hash() {
    let rpc_url = spawn_rpc(DEVNET_GENESIS_HASH).await;
    let hash = verify_rpc_cluster(&rpc_url).await.unwrap();
    assert_eq!(hash, DEVNET_GENESIS_HASH);
}

#[tokio::test]
async fn verify_rpc_rejects_mainnet_genesis_hash() {
    let rpc_url = spawn_rpc(MAINNET_GENESIS_HASH).await;
    let err = verify_rpc_cluster(&rpc_url).await.unwrap_err();
    assert!(err.to_string().contains("mainnet"));
}

#[test]
fn load_or_create_writes_default_config() {
    let home = TempDir::new().unwrap();
    let paths = Paths::resolve(Some(home.path())).unwrap();
    let config = Config::load_or_create(&paths).unwrap();
    assert_eq!(config.cluster.to_string(), "devnet");
    assert!(home.path().join("config.toml").exists());
}

async fn spawn_rpc(genesis_hash: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let mut buf = vec![0_u8; 2048];
            let _ = socket.read(&mut buf).await;
            let body = format!(r#"{{"jsonrpc":"2.0","result":"{genesis_hash}","id":1}}"#);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
        }
    });
    format!("http://{addr}")
}
