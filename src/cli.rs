use std::path::PathBuf;

use clap::{Parser, Subcommand};

use kevred::cluster::{LOCKED_CLUSTER, verify_rpc_cluster};
use kevred::config::{Config, DEFAULT_KEY_NAME};
use kevred::error::Result;
use kevred::keys;
use kevred::paths::Paths;
use kevred::registry::RegistryOptions;
use kevred::sign::{sign_image, verify_image};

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
    /// Sign an image digest and publish the signature artifact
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
    /// Verify the Kevred signature attached to an image
    Verify {
        /// Image reference, for example registry.example/app:1.0
        image: String,
        /// Require the signature to come from this Solana public key
        #[arg(long)]
        pubkey: Option<String>,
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
                let loaded = keys::resolve_signing_key(&paths, key.as_deref(), keypair.as_deref())?;
                let result = sign_image(&image, &loaded, &registry).await?;
                println!("Signed {}", result.image);
                println!("Digest: {}", result.digest);
                println!("Public key: {}", result.public_key);
                println!("Artifact: {}", result.artifact_digest);
                Ok(())
            }
            Command::Verify { image, pubkey } => {
                let result = verify_image(&image, pubkey.as_deref(), &registry).await?;
                println!("Verified {}", result.image);
                println!("Digest: {}", result.digest);
                println!("Public key: {}", result.public_key);
                println!("Signed at: {}", result.signed_at);
                Ok(())
            }
            Command::Cluster => {
                let config = Config::load_or_create(&paths)?;
                let genesis_hash = verify_rpc_cluster(&config.rpc_url).await?;
                println!("Cluster: {}", LOCKED_CLUSTER);
                println!("RPC URL: {}", config.rpc_url);
                println!("Genesis hash: {genesis_hash}");
                println!("Lock: devnet only");
                Ok(())
            }
        }
    }
}

fn run_key(paths: &Paths, command: KeyCommand) -> Result<()> {
    match command {
        KeyCommand::Generate { name, force } => {
            let info = keys::generate(paths, &name, force)?;
            println!("Generated key '{}'", info.name);
            println!("Public key: {}", info.pubkey);
            println!("Path: {}", paths.key_file(&info.name).display());
            Ok(())
        }
        KeyCommand::List => {
            let keys = keys::list(paths)?;
            if keys.is_empty() {
                println!("No keys found in {}", paths.keys_dir().display());
                return Ok(());
            }
            for key in keys {
                let marker = if key.default { " (default)" } else { "" };
                println!("{}\t{}{marker}", key.name, key.pubkey);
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
            println!("Imported key '{}'", info.name);
            println!("Public key: {}", info.pubkey);
            Ok(())
        }
        KeyCommand::Default { name } => {
            let info = keys::set_default(paths, &name)?;
            println!("Default key: {}", info.name);
            println!("Public key: {}", info.pubkey);
            Ok(())
        }
        KeyCommand::Path => {
            println!("{}", paths.root().display());
            Ok(())
        }
    }
}
