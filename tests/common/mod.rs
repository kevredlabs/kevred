use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use base64::Engine;
use kevred::cluster::DEVNET_GENESIS_HASH;
use kevred::program::{
    ImageRecord, encode_record, program_id, record_address, register_discriminator,
};
use oci_client::client::{Client, ClientConfig, ClientProtocol};
use oci_client::manifest::{OciDescriptor, OciImageManifest};
use oci_client::secrets::RegistryAuth;
use oci_client::{Reference, RegistryOperation};
use sha2::{Digest, Sha256};
use solana_transaction::Transaction;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Clone, Default)]
struct ChainState {
    accounts: HashMap<String, Vec<u8>>,
}

pub async fn spawn_devnet_rpc() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let state = Arc::new(Mutex::new(ChainState::default()));
    tokio::spawn(async move {
        loop {
            let Ok((socket, _)) = listener.accept().await else {
                break;
            };
            let state = Arc::clone(&state);
            tokio::spawn(async move {
                let _ = handle_rpc(socket, state).await;
            });
        }
    });
    format!("http://{addr}")
}

pub fn write_config(home: &std::path::Path, rpc_url: &str) {
    std::fs::write(
        home.join("config.toml"),
        format!("default_key = \"default\"\ncluster = \"devnet\"\nrpc_url = \"{rpc_url}\"\n"),
    )
    .unwrap();
}

pub async fn push_minimal_image(image: &str) {
    let reference: Reference = image.parse().unwrap();
    let client = Client::new(ClientConfig {
        protocol: ClientProtocol::Http,
        ..Default::default()
    });
    let auth = RegistryAuth::Anonymous;
    client
        .auth(&reference, &auth, RegistryOperation::Push)
        .await
        .unwrap();

    let config =
        br#"{"architecture":"amd64","os":"linux","rootfs":{"type":"layers","diff_ids":[]}}"#;
    let layer = b"kevred-test-layer";
    let config_digest = sha256(config);
    let layer_digest = sha256(layer);

    client
        .push_blob(&reference, config.to_vec(), &config_digest)
        .await
        .unwrap();
    client
        .push_blob(&reference, layer.to_vec(), &layer_digest)
        .await
        .unwrap();

    let manifest = OciImageManifest {
        schema_version: 2,
        media_type: Some("application/vnd.oci.image.manifest.v1+json".into()),
        artifact_type: None,
        config: OciDescriptor {
            media_type: "application/vnd.oci.image.config.v1+json".into(),
            digest: config_digest,
            size: config.len() as i64,
            urls: None,
            annotations: None,
            artifact_type: None,
        },
        layers: vec![OciDescriptor {
            media_type: "application/vnd.oci.image.layer.v1.tar".into(),
            digest: layer_digest,
            size: layer.len() as i64,
            urls: None,
            annotations: None,
            artifact_type: None,
        }],
        subject: None,
        annotations: Some(BTreeMap::new()),
    };

    client
        .push_manifest(&reference, &manifest.into())
        .await
        .unwrap();
}

fn sha256(bytes: &[u8]) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(bytes)))
}

async fn handle_rpc(
    mut socket: tokio::net::TcpStream,
    state: Arc<Mutex<ChainState>>,
) -> std::io::Result<()> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    loop {
        let n = socket.read(&mut tmp).await?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(header_end) = find_header_end(&buf) {
            let headers = String::from_utf8_lossy(&buf[..header_end]);
            let length = content_length(&headers).unwrap_or(0);
            if buf.len() >= header_end + 4 + length {
                let body = &buf[header_end + 4..header_end + 4 + length];
                let response = rpc_response(body, &state);
                let http = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                    response.len()
                );
                socket.write_all(http.as_bytes()).await?;
                return Ok(());
            }
        }
    }
}

fn rpc_response(body: &[u8], state: &Arc<Mutex<ChainState>>) -> String {
    let request: serde_json::Value = serde_json::from_slice(body).unwrap_or(serde_json::json!({}));
    let method = request.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let params = request
        .get("params")
        .cloned()
        .unwrap_or(serde_json::json!([]));
    let result = match method {
        "getGenesisHash" => serde_json::json!(DEVNET_GENESIS_HASH),
        "getAccountInfo" => get_account_info(&params, state),
        "getLatestBlockhash" => serde_json::json!({
            "context": { "slot": 1 },
            "value": {
                "blockhash": "11111111111111111111111111111111",
                "lastValidBlockHeight": 100
            }
        }),
        "sendTransaction" => send_transaction(&params, state),
        "getSignatureStatuses" => serde_json::json!({
            "context": { "slot": 1 },
            "value": [{
                "slot": 1,
                "confirmations": 1,
                "err": null,
                "confirmationStatus": "confirmed"
            }]
        }),
        other => {
            return serde_json::json!({
                "jsonrpc": "2.0",
                "id": 1,
                "error": { "code": -32601, "message": format!("unknown method {other}") }
            })
            .to_string();
        }
    };

    if let Some(error) = result.get("error") {
        return serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "error": error
        })
        .to_string();
    }

    serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "result": result
    })
    .to_string()
}

fn get_account_info(
    params: &serde_json::Value,
    state: &Arc<Mutex<ChainState>>,
) -> serde_json::Value {
    let address = params.get(0).and_then(|v| v.as_str()).unwrap_or_default();
    let accounts = state.lock().unwrap();
    match accounts.accounts.get(address) {
        Some(data) => serde_json::json!({
            "context": { "slot": 1 },
            "value": {
                "data": [base64::engine::general_purpose::STANDARD.encode(data), "base64"],
                "executable": false,
                "lamports": 1_000_000,
                "owner": program_id().to_string(),
                "rentEpoch": 0,
                "space": data.len()
            }
        }),
        None => serde_json::json!({
            "context": { "slot": 1 },
            "value": null
        }),
    }
}

fn send_transaction(
    params: &serde_json::Value,
    state: &Arc<Mutex<ChainState>>,
) -> serde_json::Value {
    let encoded = params.get(0).and_then(|v| v.as_str()).unwrap_or("");
    let bytes = match base64::engine::general_purpose::STANDARD.decode(encoded) {
        Ok(bytes) => bytes,
        Err(err) => {
            return serde_json::json!({
                "error": { "code": -32003, "message": format!("invalid transaction encoding: {err}") }
            });
        }
    };
    let transaction: Transaction = match wincode::deserialize(&bytes) {
        Ok(transaction) => transaction,
        Err(err) => {
            return serde_json::json!({
                "error": { "code": -32003, "message": format!("invalid transaction: {err}") }
            });
        }
    };

    let message = transaction.message();
    let Some(instruction) = message.instructions.first() else {
        return serde_json::json!({
            "error": { "code": -32003, "message": "missing instruction" }
        });
    };
    if instruction.data.len() != 40 || instruction.data[..8] != register_discriminator() {
        return serde_json::json!({
            "error": { "code": -32003, "message": "unexpected instruction" }
        });
    }

    let mut digest = [0u8; 32];
    digest.copy_from_slice(&instruction.data[8..]);
    let (address, bump) = record_address(&digest);
    let signer = message.account_keys[0];
    let record = ImageRecord {
        digest,
        signer,
        signed_at: 1_704_067_200,
        bump,
    };

    let mut accounts = state.lock().unwrap();
    if accounts.accounts.contains_key(&address.to_string()) {
        return serde_json::json!({
            "error": { "code": -32003, "message": "account already in use" }
        });
    }
    accounts
        .accounts
        .insert(address.to_string(), encode_record(&record));

    serde_json::json!("5".repeat(64))
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|window| window == b"\r\n\r\n")
}

fn content_length(headers: &str) -> Option<usize> {
    headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.eq_ignore_ascii_case("content-length") {
            value.trim().parse().ok()
        } else {
            None
        }
    })
}
