use std::env;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

const APP_DIR: &str = "kevred";
const CONFIG_FILE: &str = "config.toml";
const KEYS_DIR: &str = "keys";

/// Resolved on-disk locations for Kevred configuration and keys.
#[derive(Debug, Clone)]
pub struct Paths {
    root: PathBuf,
}

impl Paths {
    /// Resolve the config directory.
    ///
    /// Order:
    /// 1. explicit `--config-dir`
    /// 2. `KEVRED_HOME`
    /// 3. `$XDG_CONFIG_HOME/kevred` when `XDG_CONFIG_HOME` is absolute
    /// 4. `~/.config/kevred`
    pub fn resolve(explicit: Option<&Path>) -> Result<Self> {
        if let Some(path) = explicit {
            return Ok(Self {
                root: expand_tilde(path)?,
            });
        }

        if let Ok(home) = env::var("KEVRED_HOME")
            && !home.is_empty()
        {
            return Ok(Self {
                root: PathBuf::from(home),
            });
        }

        if let Ok(xdg) = env::var("XDG_CONFIG_HOME")
            && !xdg.is_empty()
        {
            let xdg_path = PathBuf::from(&xdg);
            if xdg_path.is_absolute() {
                return Ok(Self {
                    root: xdg_path.join(APP_DIR),
                });
            }
        }

        let home = env::var_os("HOME")
            .or_else(|| env::var_os("USERPROFILE"))
            .ok_or_else(|| Error::msg("could not determine the user home directory"))?;

        Ok(Self {
            root: PathBuf::from(home).join(".config").join(APP_DIR),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config_file(&self) -> PathBuf {
        self.root.join(CONFIG_FILE)
    }

    pub fn keys_dir(&self) -> PathBuf {
        self.root.join(KEYS_DIR)
    }

    pub fn key_file(&self, name: &str) -> PathBuf {
        self.keys_dir().join(format!("{name}.json"))
    }
}

pub fn expand_tilde(path: &Path) -> Result<PathBuf> {
    let raw = path.to_string_lossy();
    if raw == "~" {
        return home_dir();
    }
    if let Some(rest) = raw.strip_prefix("~/") {
        return Ok(home_dir()?.join(rest));
    }
    Ok(path.to_path_buf())
}

fn home_dir() -> Result<PathBuf> {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .ok_or_else(|| Error::msg("could not determine the user home directory"))
}
