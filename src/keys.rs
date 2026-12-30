use std::fs;
use std::path::{Path, PathBuf};

use solana_keypair::{Keypair, Signer, read_keypair_file};
use solana_pubkey::Pubkey;

use crate::config::{Config, DEFAULT_KEY_NAME};
use crate::error::{Error, Result};
use crate::fsutil::{check_secret_file, ensure_dir, write_secret_file};
use crate::paths::{Paths, expand_tilde};

/// A named or file-backed signing key.
#[derive(Debug)]
pub struct LoadedKey {
    pub name: Option<String>,
    pub path: PathBuf,
    pub keypair: Keypair,
}

impl LoadedKey {
    pub fn pubkey(&self) -> Pubkey {
        self.keypair.pubkey()
    }
}

#[derive(Debug, Clone)]
pub struct KeyInfo {
    pub name: String,
    pub pubkey: Pubkey,
    pub default: bool,
}

pub fn validate_key_name(name: &str) -> Result<()> {
    let valid = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric());
    if valid {
        Ok(())
    } else {
        Err(Error::InvalidKeyName(name.to_string()))
    }
}

pub fn generate(paths: &Paths, name: &str, force: bool) -> Result<KeyInfo> {
    validate_key_name(name)?;
    prepare_store(paths)?;

    let path = paths.key_file(name);
    if path.exists() && !force {
        return Err(Error::KeyExists(name.to_string()));
    }

    let keypair = Keypair::new();
    write_keypair(&path, &keypair)?;

    let mut config = Config::load_or_create(paths)?;
    if name == DEFAULT_KEY_NAME || !paths.key_file(&config.default_key).exists() {
        config.default_key = name.to_string();
        config.save(paths)?;
    }

    Ok(KeyInfo {
        name: name.to_string(),
        pubkey: keypair.pubkey(),
        default: config.default_key == name,
    })
}

pub fn import(paths: &Paths, source: &Path, name: &str, force: bool) -> Result<KeyInfo> {
    validate_key_name(name)?;
    prepare_store(paths)?;

    let source = expand_tilde(source)?;
    let keypair = load_keypair_file(&source)?;
    let dest = paths.key_file(name);
    if dest.exists() && !force {
        return Err(Error::KeyExists(name.to_string()));
    }

    write_keypair(&dest, &keypair)?;

    let mut config = Config::load_or_create(paths)?;
    if !paths.key_file(&config.default_key).exists() {
        config.default_key = name.to_string();
        config.save(paths)?;
    }

    Ok(KeyInfo {
        name: name.to_string(),
        pubkey: keypair.pubkey(),
        default: Config::load(paths)?.default_key == name,
    })
}

pub fn list(paths: &Paths) -> Result<Vec<KeyInfo>> {
    let config = Config::load(paths)?;
    let dir = paths.keys_dir();
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut keys = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if validate_key_name(name).is_err() {
            continue;
        }
        let keypair = load_keypair_file(&path)?;
        keys.push(KeyInfo {
            name: name.to_string(),
            pubkey: keypair.pubkey(),
            default: config.default_key == name,
        });
    }
    keys.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(keys)
}

pub fn pubkey(paths: &Paths, name: Option<&str>) -> Result<KeyInfo> {
    let config = Config::load(paths)?;
    let name = name.unwrap_or(&config.default_key);
    validate_key_name(name)?;
    let path = paths.key_file(name);
    if !path.exists() {
        return Err(Error::KeyNotFound(name.to_string()));
    }
    let keypair = load_keypair_file(&path)?;
    Ok(KeyInfo {
        name: name.to_string(),
        pubkey: keypair.pubkey(),
        default: config.default_key == name,
    })
}

pub fn set_default(paths: &Paths, name: &str) -> Result<KeyInfo> {
    validate_key_name(name)?;
    let path = paths.key_file(name);
    if !path.exists() {
        return Err(Error::KeyNotFound(name.to_string()));
    }
    let mut config = Config::load_or_create(paths)?;
    config.default_key = name.to_string();
    config.save(paths)?;
    pubkey(paths, Some(name))
}

pub fn resolve_signing_key(
    paths: &Paths,
    key_name: Option<&str>,
    keypair_path: Option<&Path>,
) -> Result<LoadedKey> {
    if let Some(path) = keypair_path {
        let path = expand_tilde(path)?;
        let keypair = load_keypair_file(&path)?;
        return Ok(LoadedKey {
            name: None,
            path,
            keypair,
        });
    }

    let config = Config::load(paths)?;
    let name = key_name.unwrap_or(&config.default_key);
    validate_key_name(name)?;
    let path = paths.key_file(name);
    if !path.exists() {
        return Err(if key_name.is_some() {
            Error::KeyNotFound(name.to_string())
        } else {
            Error::NoSigningKey
        });
    }
    let keypair = load_keypair_file(&path)?;
    Ok(LoadedKey {
        name: Some(name.to_string()),
        path,
        keypair,
    })
}

fn prepare_store(paths: &Paths) -> Result<()> {
    ensure_dir(paths.root(), true)?;
    ensure_dir(&paths.keys_dir(), true)?;
    Ok(())
}

fn write_keypair(path: &Path, keypair: &Keypair) -> Result<()> {
    let bytes = keypair.to_bytes();
    let json = serde_json::to_vec(&bytes.to_vec())?;
    write_secret_file(path, &json)?;
    Ok(())
}

fn load_keypair_file(path: &Path) -> Result<Keypair> {
    if !path.exists() {
        return Err(Error::msg(format!(
            "keypair file {} was not found",
            path.display()
        )));
    }
    check_secret_file(path)?;
    read_keypair_file(path).map_err(|source| Error::KeypairRead {
        path: path.to_path_buf(),
        message: source.to_string(),
    })
}
