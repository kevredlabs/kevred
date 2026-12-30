use std::time::{Duration, Instant};

use base64::Engine;
use serde::Deserialize;
use solana_hash::Hash;
use solana_keypair::{Keypair, Signer};
use solana_message::Message;
use solana_pubkey::Pubkey;
use solana_transaction::Transaction;

use crate::cluster::verify_rpc_cluster;
use crate::error::{Error, Result};
use crate::program::{
    ImageRecord, decode_record, digest_bytes, record_address, register_instruction,
};

const CONFIRM_TIMEOUT: Duration = Duration::from_secs(60);
const CONFIRM_POLL: Duration = Duration::from_millis(400);

/// Devnet RPC client for the Kevred index program.
pub struct ChainClient {
    rpc_url: String,
    http: reqwest::Client,
}

#[derive(Debug, Clone)]
pub struct RegisterOutcome {
    pub record: ImageRecord,
    pub address: Pubkey,
    pub signature: Option<String>,
    pub already_registered: bool,
}

impl ChainClient {
    pub async fn connect(rpc_url: &str) -> Result<Self> {
        verify_rpc_cluster(rpc_url).await?;
        Ok(Self {
            rpc_url: rpc_url.to_string(),
            http: reqwest::Client::new(),
        })
    }

    pub async fn fetch_record(&self, digest: &str) -> Result<Option<(Pubkey, ImageRecord)>> {
        let digest_bytes = digest_bytes(digest)?;
        let (address, _) = record_address(&digest_bytes);
        let Some(account) = self.get_account(&address).await? else {
            return Ok(None);
        };
        let owner = account.owner.parse().map_err(|_| Error::Rpc {
            rpc_url: self.rpc_url.clone(),
            message: format!("invalid account owner '{}'", account.owner),
        })?;
        let data = decode_account_data(&account)?;
        let record = decode_record(&owner, &data, &digest_bytes)?;
        Ok(Some((address, record)))
    }

    pub async fn require_record(&self, digest: &str) -> Result<(Pubkey, ImageRecord)> {
        self.fetch_record(digest)
            .await?
            .ok_or_else(|| Error::IndexNotFound(digest.to_string()))
    }

    pub async fn register(&self, keypair: &Keypair, digest: &str) -> Result<RegisterOutcome> {
        if let Some((address, record)) = self.fetch_record(digest).await? {
            return existing_record(digest, keypair.pubkey(), address, record);
        }

        let digest_bytes = digest_bytes(digest)?;
        let (address, _) = record_address(&digest_bytes);
        let instruction = register_instruction(&keypair.pubkey(), &digest_bytes);
        let blockhash = self.latest_blockhash().await?;
        let mut message = Message::new(&[instruction], Some(&keypair.pubkey()));
        message.recent_blockhash = blockhash;
        let signature = keypair.sign_message(&message.serialize());
        let mut transaction = Transaction::new_unsigned(message);
        transaction.signatures[0] = signature;
        let signature = match self.send_transaction(&transaction).await {
            Ok(signature) => signature,
            Err(err) => {
                if let Some((address, record)) = self.fetch_record(digest).await? {
                    return existing_record(digest, keypair.pubkey(), address, record);
                }
                return Err(err);
            }
        };
        self.confirm_signature(&signature).await?;

        let (_, record) = self.require_record(digest).await?;
        if record.signer != keypair.pubkey() {
            return Err(Error::AlreadyRegistered {
                digest: digest.to_string(),
                signer: record.signer.to_string(),
            });
        }

        Ok(RegisterOutcome {
            record,
            address,
            signature: Some(signature),
            already_registered: false,
        })
    }

    async fn get_account(&self, address: &Pubkey) -> Result<Option<RpcAccount>> {
        let response: RpcValue<Option<RpcAccount>> = self
            .rpc(
                "getAccountInfo",
                serde_json::json!([
                    address.to_string(),
                    { "encoding": "base64", "commitment": "confirmed" }
                ]),
            )
            .await?;
        Ok(response.value)
    }

    async fn latest_blockhash(&self) -> Result<Hash> {
        let response: RpcValue<RpcBlockhash> = self
            .rpc(
                "getLatestBlockhash",
                serde_json::json!([{ "commitment": "confirmed" }]),
            )
            .await?;
        response.value.blockhash.parse().map_err(|_| Error::Rpc {
            rpc_url: self.rpc_url.clone(),
            message: format!("invalid blockhash '{}'", response.value.blockhash),
        })
    }

    async fn send_transaction(&self, transaction: &Transaction) -> Result<String> {
        let bytes = wincode::serialize(transaction).map_err(|err| {
            Error::msg(format!("failed to serialize register transaction: {err}"))
        })?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
        self.rpc(
            "sendTransaction",
            serde_json::json!([
                encoded,
                { "encoding": "base64", "preflightCommitment": "confirmed" }
            ]),
        )
        .await
    }

    async fn confirm_signature(&self, signature: &str) -> Result<()> {
        let started = Instant::now();
        loop {
            let response: RpcValue<Vec<Option<RpcSignatureStatus>>> = self
                .rpc(
                    "getSignatureStatuses",
                    serde_json::json!([[signature], { "searchTransactionHistory": true }]),
                )
                .await?;
            if let Some(Some(status)) = response.value.first() {
                if let Some(err) = &status.err {
                    return Err(Error::Rpc {
                        rpc_url: self.rpc_url.clone(),
                        message: format!("register transaction {signature} failed: {err}"),
                    });
                }
                if matches!(
                    status.confirmation_status.as_deref(),
                    Some("confirmed" | "finalized")
                ) {
                    return Ok(());
                }
            }
            if started.elapsed() > CONFIRM_TIMEOUT {
                return Err(Error::Rpc {
                    rpc_url: self.rpc_url.clone(),
                    message: format!("timed out confirming transaction {signature}"),
                });
            }
            tokio::time::sleep(CONFIRM_POLL).await;
        }
    }

    async fn rpc<T: for<'de> Deserialize<'de>>(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<T> {
        let response = self
            .http
            .post(&self.rpc_url)
            .json(&serde_json::json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": method,
                "params": params
            }))
            .send()
            .await
            .map_err(|err| Error::Rpc {
                rpc_url: self.rpc_url.clone(),
                message: err.to_string(),
            })?;

        if !response.status().is_success() {
            return Err(Error::Rpc {
                rpc_url: self.rpc_url.clone(),
                message: format!("HTTP {}", response.status()),
            });
        }

        let body: RpcResponse<T> = response.json().await.map_err(|err| Error::Rpc {
            rpc_url: self.rpc_url.clone(),
            message: err.to_string(),
        })?;

        if let Some(error) = body.error {
            return Err(Error::Rpc {
                rpc_url: self.rpc_url.clone(),
                message: error.message,
            });
        }

        body.result.ok_or_else(|| Error::Rpc {
            rpc_url: self.rpc_url.clone(),
            message: format!("{method} returned an empty result"),
        })
    }
}

fn existing_record(
    digest: &str,
    signer: Pubkey,
    address: Pubkey,
    record: ImageRecord,
) -> Result<RegisterOutcome> {
    if record.signer != signer {
        return Err(Error::AlreadyRegistered {
            digest: digest.to_string(),
            signer: record.signer.to_string(),
        });
    }
    Ok(RegisterOutcome {
        record,
        address,
        signature: None,
        already_registered: true,
    })
}

fn decode_account_data(account: &RpcAccount) -> Result<Vec<u8>> {
    let encoded = account
        .data
        .first()
        .ok_or_else(|| Error::msg("index account data is missing"))?;
    base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|err| Error::msg(format!("invalid index account encoding: {err}")))
}

#[derive(Debug, Deserialize)]
struct RpcResponse<T> {
    result: Option<T>,
    error: Option<RpcError>,
}

#[derive(Debug, Deserialize)]
struct RpcError {
    message: String,
}

#[derive(Debug, Deserialize)]
struct RpcValue<T> {
    value: T,
}

#[derive(Debug, Deserialize)]
struct RpcAccount {
    data: Vec<String>,
    owner: String,
}

#[derive(Debug, Deserialize)]
struct RpcBlockhash {
    blockhash: String,
}

#[derive(Debug, Deserialize)]
struct RpcSignatureStatus {
    err: Option<serde_json::Value>,
    #[serde(rename = "confirmationStatus")]
    confirmation_status: Option<String>,
}
