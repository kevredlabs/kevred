use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// The only cluster this release is allowed to use.
pub const LOCKED_CLUSTER: Cluster = Cluster::Devnet;

pub const DEVNET_RPC_URL: &str = "https://api.devnet.solana.com";
pub const DEVNET_GENESIS_HASH: &str = "EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG";
pub const TESTNET_GENESIS_HASH: &str = "4uhcVJyU9pJkvQyS88uRDiswHXSCkY3zQawwpjk2NsNY";
pub const MAINNET_GENESIS_HASH: &str = "5eykt4UsFv8P8NJdTREpY1vzqKqZKvdpKuc147dw2N9d";

/// Solana does not use a numeric chain id. A cluster is identified by genesis hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cluster {
    Devnet,
    Testnet,
    Mainnet,
}

impl Cluster {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Devnet => "devnet",
            Self::Testnet => "testnet",
            Self::Mainnet => "mainnet",
        }
    }

    pub fn genesis_hash(self) -> &'static str {
        match self {
            Self::Devnet => DEVNET_GENESIS_HASH,
            Self::Testnet => TESTNET_GENESIS_HASH,
            Self::Mainnet => MAINNET_GENESIS_HASH,
        }
    }
}

impl std::fmt::Display for Cluster {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for Cluster {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "devnet" => Ok(Self::Devnet),
            "testnet" => Ok(Self::Testnet),
            "mainnet" | "mainnet-beta" => Ok(Self::Mainnet),
            other => Err(Error::Config(format!(
                "unknown cluster '{other}': expected devnet, testnet, or mainnet"
            ))),
        }
    }
}

/// Map a genesis hash to a known public cluster.
pub fn cluster_from_genesis_hash(hash: &str) -> Option<Cluster> {
    match hash {
        DEVNET_GENESIS_HASH => Some(Cluster::Devnet),
        TESTNET_GENESIS_HASH => Some(Cluster::Testnet),
        MAINNET_GENESIS_HASH => Some(Cluster::Mainnet),
        _ => None,
    }
}

pub fn ensure_locked_cluster(cluster: Cluster) -> Result<()> {
    if cluster == LOCKED_CLUSTER {
        Ok(())
    } else {
        Err(Error::ClusterLocked {
            requested: cluster.to_string(),
            locked: LOCKED_CLUSTER.to_string(),
        })
    }
}

/// Ask the RPC which cluster it serves, then require the project lock.
pub async fn verify_rpc_cluster(rpc_url: &str) -> Result<String> {
    let genesis_hash = fetch_genesis_hash(rpc_url).await?;
    match cluster_from_genesis_hash(&genesis_hash) {
        Some(Cluster::Devnet) => Ok(genesis_hash),
        Some(other) => Err(Error::WrongCluster {
            rpc_url: rpc_url.to_string(),
            detected: other.to_string(),
            genesis_hash,
        }),
        None => Err(Error::UnknownGenesisHash {
            rpc_url: rpc_url.to_string(),
            genesis_hash,
        }),
    }
}

pub async fn fetch_genesis_hash(rpc_url: &str) -> Result<String> {
    let client = reqwest::Client::new();
    let response = client
        .post(rpc_url)
        .json(&serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "getGenesisHash"
        }))
        .send()
        .await
        .map_err(|err| Error::Rpc {
            rpc_url: rpc_url.to_string(),
            message: err.to_string(),
        })?;

    if !response.status().is_success() {
        return Err(Error::Rpc {
            rpc_url: rpc_url.to_string(),
            message: format!("HTTP {}", response.status()),
        });
    }

    let body: RpcResponse = response.json().await.map_err(|err| Error::Rpc {
        rpc_url: rpc_url.to_string(),
        message: err.to_string(),
    })?;

    if let Some(error) = body.error {
        return Err(Error::Rpc {
            rpc_url: rpc_url.to_string(),
            message: error.message,
        });
    }

    body.result.ok_or_else(|| Error::Rpc {
        rpc_url: rpc_url.to_string(),
        message: "getGenesisHash returned an empty result".to_string(),
    })
}

#[derive(Debug, Deserialize)]
struct RpcResponse {
    result: Option<String>,
    error: Option<RpcError>,
}

#[derive(Debug, Deserialize)]
struct RpcError {
    message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_known_genesis_hashes() {
        assert_eq!(
            cluster_from_genesis_hash(DEVNET_GENESIS_HASH),
            Some(Cluster::Devnet)
        );
        assert_eq!(
            cluster_from_genesis_hash(TESTNET_GENESIS_HASH),
            Some(Cluster::Testnet)
        );
        assert_eq!(
            cluster_from_genesis_hash(MAINNET_GENESIS_HASH),
            Some(Cluster::Mainnet)
        );
        assert_eq!(cluster_from_genesis_hash("not-a-cluster"), None);
    }

    #[test]
    fn lock_rejects_mainnet_and_testnet() {
        assert!(ensure_locked_cluster(Cluster::Devnet).is_ok());
        assert!(ensure_locked_cluster(Cluster::Testnet).is_err());
        assert!(ensure_locked_cluster(Cluster::Mainnet).is_err());
    }
}
