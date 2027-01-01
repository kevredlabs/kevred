use std::path::PathBuf;

use clap::{Parser, Subcommand};

use kevred::cluster::{LOCKED_CLUSTER, verify_rpc_cluster};
use kevred::config::{Config, DEFAULT_KEY_NAME};
use kevred::error::Result;
use kevred::keys;
use kevred::paths::Paths;
use kevred::registry::RegistryOptions;
use kevred::sign::{inspect_image, register_image, sign_image, verify_image};

use crate::output;

#[derive(Debug, Parser)]
#[command(
    name = "kevred",
    version,
    about = "Sign and verify OCI images with Solana keys"
)]
pub struct Cli {
    /// Override the configuration directory
    #[arg(long, global = true, env = "KEVRED_HOME")]
    config_dir: Option<PathBuf>,

    /// Use HTTP instead of HTTPS for the target registry
    #[arg(long, global = true)]
    plain_http: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Manage local signing keys
    Key {
        #[command(subcommand)]
        command: KeyCommand,
    },
    /// Sign an image digest, publish the signature artifact, and register the digest
    Sign {
        /// Image reference, for example registry.example/app:1.0
        image: String,
        /// Named key from the config directory
        #[arg(long)]
        key: Option<String>,
        /// Path to a Solana keypair JSON file
        #[arg(long)]
        keypair: Option<PathBuf>,
    },
    /// Register a signed image digest in the on-chain index
    Register {
        /// Image reference, for example registry.example/app:1.0
        image: String,
        /// Named key from the config directory
        #[arg(long)]
        key: Option<String>,
        /// Path to a Solana keypair JSON file
        #[arg(long)]
        keypair: Option<PathBuf>,
    },
    /// Verify the Kevred signature attached to an image
    Verify {
        /// Image reference, for example registry.example/app:1.0
        image: String,
        /// Require the signature to come from this Solana public key
        #[arg(long)]
        pubkey: Option<String>,
        /// Print the result as one JSON object on stdout
        #[arg(long)]
        json: bool,
    },
    /// Show the on-chain index entry for an image
    Inspect {
        /// Image reference, for example registry.example/app:1.0
        image: String,
        /// Print the result as one JSON object on stdout
        #[arg(long)]
        json: bool,
    },
    /// Show the locked cluster and verify the RPC genesis hash
    Cluster,
}

#[derive(Debug, Subcommand)]
enum KeyCommand {
    /// Generate a new keypair in the config directory
    Generate {
        /// Key name
        #[arg(long, default_value = DEFAULT_KEY_NAME)]
        name: String,
        /// Overwrite an existing key with the same name
        #[arg(long)]
        force: bool,
    },
    /// List keys stored in the config directory
    List,
    /// Print the public key for a stored keypair
    Pubkey {
        /// Key name (defaults to the configured default key)
        #[arg(long)]
        name: Option<String>,
    },
    /// Import a Solana keypair JSON file
    Import {
        /// Source keypair path
        path: PathBuf,
        /// Destination key name
        #[arg(long, default_value = DEFAULT_KEY_NAME)]
        name: String,
        /// Overwrite an existing key with the same name
        #[arg(long)]
        force: bool,
    },
    /// Set the default signing key
    Default {
        /// Key name
        name: String,
    },
    /// Print the configuration directory
    Path,
}

impl Cli {
    pub async fn run(self) -> Result<()> {
        let paths = Paths::resolve(self.config_dir.as_deref())?;
        let registry = RegistryOptions {
            plain_http: self.plain_http,
        };

        match self.command {
            Command::Key { command } => run_key(&paths, command),
            Command::Sign {
                image,
                key,
                keypair,
            } => {
                let config = Config::load_or_create(&paths)?;
                let loaded = keys::resolve_signing_key(&paths, key.as_deref(), keypair.as_deref())?;
                let result = sign_image(&image, &loaded, &registry, &config.rpc_url).await?;
                output::success(format!("Signed {}", result.image));
                output::note("The digest is signed, published, and indexed on devnet.");
                output::field("Digest", result.digest);
                output::field("Public key", result.public_key);
                output::field("Artifact", result.artifact_digest);
                output::field("Record", result.record);
                if result.already_registered {
                    output::field("Index", "already registered");
                } else if let Some(signature) = result.transaction {
                    output::field("Transaction", signature);
                }
                Ok(())
            }
            Command::Register {
                image,
                key,
                keypair,
            } => {
                let config = Config::load_or_create(&paths)?;
                let loaded = keys::resolve_signing_key(&paths, key.as_deref(), keypair.as_deref())?;
                let result = register_image(&image, &loaded, &registry, &config.rpc_url).await?;
                output::success(format!("Registered {}", result.image));
                output::note("The signed digest is now recorded in the on-chain index.");
                output::field("Digest", result.digest);
                output::field("Public key", result.public_key);
                output::field("Record", result.record);
                if result.already_registered {
                    output::field("Index", "already registered");
                } else if let Some(signature) = result.transaction {
                    output::field("Transaction", signature);
                }
                Ok(())
            }
            Command::Verify {
                image,
                pubkey,
                json,
            } => {
                let config = Config::load_or_create(&paths)?;
                let result =
                    verify_image(&image, pubkey.as_deref(), &registry, &config.rpc_url).await?;
                if json {
                    return output::json(&result);
                }
                output::success(format!("Verified {}", result.image));
                output::note("The signature is valid and matches the on-chain signer.");
                output::field("Digest", result.digest);
                output::field("Public key", result.public_key);
                output::field("Signed at", result.signed_at);
                output::field("Record", result.record);
                output::field("Indexed at", result.indexed_at);
                Ok(())
            }
            Command::Inspect { image, json } => {
                let config = Config::load_or_create(&paths)?;
                let result = inspect_image(&image, &registry, &config.rpc_url).await?;
                if json {
                    return output::json(&result);
                }
                output::info(format!("Index entry for {}", result.image));
                output::field("Digest", result.digest);
                output::field("Record", result.record);
                output::field("Signer", result.signer);
                output::field("Signed at", result.signed_at);
                Ok(())
            }
            Command::Cluster => {
                let config = Config::load_or_create(&paths)?;
                let genesis_hash = verify_rpc_cluster(&config.rpc_url).await?;
                output::success("Cluster lock confirmed");
                output::note("This build only talks to Solana devnet.");
                output::field("Cluster", LOCKED_CLUSTER);
                output::field("RPC URL", config.rpc_url);
                output::field("Genesis", genesis_hash);
                Ok(())
            }
        }
    }
}

fn run_key(paths: &Paths, command: KeyCommand) -> Result<()> {
    match command {
        KeyCommand::Generate { name, force } => {
            let info = keys::generate(paths, &name, force)?;
            output::success(format!("Generated key '{}'", info.name));
            output::note("Fund this public key on devnet before signing.");
            output::field("Public key", info.pubkey);
            output::field("Path", paths.key_file(&info.name).display());
            Ok(())
        }
        KeyCommand::List => {
            let keys = keys::list(paths)?;
            if keys.is_empty() {
                output::info(format!("No keys found in {}", paths.keys_dir().display()));
                return Ok(());
            }
            output::info("Stored signing keys");
            for key in keys {
                let marker = if key.default { " (default)" } else { "" };
                output::field(&key.name, format!("{}{marker}", key.pubkey));
            }
            Ok(())
        }
        KeyCommand::Pubkey { name } => {
            let info = keys::pubkey(paths, name.as_deref())?;
            println!("{}", info.pubkey);
            Ok(())
        }
        KeyCommand::Import { path, name, force } => {
            let info = keys::import(paths, &path, &name, force)?;
            output::success(format!("Imported key '{}'", info.name));
            output::field("Public key", info.pubkey);
            Ok(())
        }
        KeyCommand::Default { name } => {
            let info = keys::set_default(paths, &name)?;
            output::success(format!("Default key: {}", info.name));
            output::field("Public key", info.pubkey);
            Ok(())
        }
        KeyCommand::Path => {
            println!("{}", paths.root().display());
            Ok(())
        }
    }
}
