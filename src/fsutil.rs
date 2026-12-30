use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write;
use std::path::Path;

use crate::error::{Error, Result};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};

const DIR_MODE: u32 = 0o700;
const SECRET_MODE: u32 = 0o600;
const PUBLIC_MODE: u32 = 0o644;

pub fn ensure_dir(path: &Path, secret: bool) -> Result<()> {
    if path.exists() {
        if secret {
            tighten_dir_permissions(path)?;
        }
        return Ok(());
    }

    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    if secret {
        builder.mode(DIR_MODE);
    }
    builder.create(path)?;

    #[cfg(unix)]
    if secret {
        fs::set_permissions(path, fs::Permissions::from_mode(DIR_MODE))?;
    }

    Ok(())
}

pub fn write_secret_file(path: &Path, contents: &[u8]) -> Result<()> {
    atomic_write(path, contents, SECRET_MODE)
}

pub fn write_public_file(path: &Path, contents: &[u8]) -> Result<()> {
    atomic_write(path, contents, PUBLIC_MODE)
}

pub fn check_secret_file(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        let metadata = fs::metadata(path)?;
        let mode = metadata.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(Error::InsecureKeyPermissions {
                path: path.to_path_buf(),
            });
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

fn tighten_dir_permissions(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        fs::set_permissions(path, fs::Permissions::from_mode(DIR_MODE))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

fn atomic_write(path: &Path, contents: &[u8], mode: u32) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let tmp = path.with_extension("tmp");
    {
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        options.mode(mode);
        let mut file = options.open(&tmp)?;
        file.write_all(contents)?;
        file.sync_all()?;
    }

    #[cfg(unix)]
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))?;

    fs::rename(&tmp, path)?;
    Ok(())
}
