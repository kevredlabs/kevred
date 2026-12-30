use std::path::PathBuf;

/// Application error type for the Kevred CLI.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Message(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("invalid config: {0}")]
    Config(String),

    #[error("cluster is locked to {locked}; refusing {requested}")]
    ClusterLocked { requested: String, locked: String },

    #[error("RPC {rpc_url} is on {detected} ({genesis_hash}); this build is locked to devnet")]
    WrongCluster {
        rpc_url: String,
        detected: String,
        genesis_hash: String,
    },

    #[error("RPC {rpc_url} returned unknown genesis hash {genesis_hash}; expected devnet")]
    UnknownGenesisHash {
        rpc_url: String,
        genesis_hash: String,
    },

    #[error("RPC {rpc_url}: {message}")]
    Rpc { rpc_url: String, message: String },

    #[error("invalid key name '{0}': use letters, digits, '.', '_' or '-'")]
    InvalidKeyName(String),

    #[error("key '{0}' already exists (pass --force to overwrite)")]
    KeyExists(String),

    #[error("key '{0}' was not found")]
    KeyNotFound(String),

    #[error("no signing key available: run `kevred key generate` or pass --keypair")]
    NoSigningKey,

    #[error("keypair file {path} is accessible by group or others")]
    InsecureKeyPermissions { path: PathBuf },

    #[error("failed to read keypair {path}: {message}")]
    KeypairRead { path: PathBuf, message: String },

    #[error("invalid image reference '{reference}': {source}")]
    InvalidReference {
        reference: String,
        source: oci_client::ParseError,
    },

    #[error("registry error: {0}")]
    Registry(#[from] oci_client::errors::OciDistributionError),

    #[error("no Kevred signature found for {0}")]
    SignatureNotFound(String),

    #[error("no on-chain index entry found for {0}")]
    IndexNotFound(String),

    #[error("digest {digest} is already registered by {signer}")]
    AlreadyRegistered { digest: String, signer: String },

    #[error("on-chain signer {onchain} does not match signature public key {artifact}")]
    IndexMismatch { onchain: String, artifact: String },

    #[error("signature verification failed for {0}")]
    VerificationFailed(String),

    #[error("artifact digest {artifact} does not match image digest {image}")]
    DigestMismatch { artifact: String, image: String },

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("TOML decode error: {0}")]
    TomlDe(#[from] toml::de::Error),

    #[error("TOML encode error: {0}")]
    TomlSer(#[from] toml::ser::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn msg(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }
}
