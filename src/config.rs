use serde::{Deserialize, Serialize};

use crate::cluster::{Cluster, DEVNET_RPC_URL, LOCKED_CLUSTER, ensure_locked_cluster};
use crate::error::{Error, Result};
use crate::fsutil::{ensure_dir, write_public_file};
use crate::paths::Paths;

pub const DEFAULT_KEY_NAME: &str = "default";

/// User configuration stored in `config.toml`. Private keys are never written here.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Config {
    #[serde(default = "default_key_name")]
    pub default_key: String,
    #[serde(default = "default_cluster")]
    pub cluster: Cluster,
    #[serde(default = "default_rpc_url")]
    pub rpc_url: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            default_key: default_key_name(),
            cluster: default_cluster(),
            rpc_url: default_rpc_url(),
        }
    }
}

impl Config {
    pub fn load(paths: &Paths) -> Result<Self> {
        let path = paths.config_file();
        let config = if !path.exists() {
            Self::default()
        } else {
            let raw = std::fs::read_to_string(path)?;
            if raw.trim().is_empty() {
                Self::default()
            } else {
                toml::from_str(&raw)?
            }
        };
        config.validate()?;
        Ok(config)
    }

    /// Load config and write `config.toml` if it does not exist yet.
    pub fn load_or_create(paths: &Paths) -> Result<Self> {
        let config = Self::load(paths)?;
        if !paths.config_file().exists() {
            config.save(paths)?;
        }
        Ok(config)
    }

    pub fn save(&self, paths: &Paths) -> Result<()> {
        self.validate()?;
        ensure_dir(paths.root(), true)?;
        let raw = toml::to_string_pretty(self)?;
        write_public_file(&paths.config_file(), raw.as_bytes())?;
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        ensure_locked_cluster(self.cluster)?;
        if self.rpc_url.trim().is_empty() {
            return Err(Error::Config("rpc_url must not be empty".to_string()));
        }
        Ok(())
    }
}

fn default_key_name() -> String {
    DEFAULT_KEY_NAME.to_string()
}

fn default_cluster() -> Cluster {
    LOCKED_CLUSTER
}

fn default_rpc_url() -> String {
    DEVNET_RPC_URL.to_string()
}
