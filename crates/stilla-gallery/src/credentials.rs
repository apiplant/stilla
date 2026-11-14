use std::fs::{self, DirBuilder};
use std::io::ErrorKind;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use keyring::{Entry, Error as KeyringError};
use reqwest::Url;
use sha2::{Digest, Sha256};

const SERVICE: &str = "Stilla Gallery";

fn identity_file(origin: &Url) -> Option<PathBuf> {
    super::server_config_file("identity", origin)
}

fn entry(origin: &Url) -> Result<Entry> {
    let key = Sha256::digest(origin.origin().ascii_serialization().as_bytes());
    Entry::new(SERVICE, &format!("{key:x}")).context("Could not access the desktop password store")
}

pub fn exists(origin: &Url) -> bool {
    identity_file(origin).is_some_and(|path| path.is_file())
}

pub fn load(origin: &Url) -> Result<Option<(String, Option<String>)>> {
    let Some(path) = identity_file(origin) else {
        return Ok(None);
    };
    let file = match fs::File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context("Could not read the remembered account"),
    };
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && metadata.permissions().mode() & 0o077 == 0 && metadata.len() <= 1024,
        "The remembered account file must be private"
    );
    let email = std::io::read_to_string(file).context("Could not read the remembered account")?;
    match entry(origin)?.get_password() {
        Ok(password) => Ok(Some((email, Some(password)))),
        Err(KeyringError::NoEntry) => Ok(Some((email, None))),
        Err(error) => {
            Err(error).context("Could not read the password from the desktop password store")
        }
    }
}

pub fn save(origin: &Url, email: &str, password: &str) -> Result<()> {
    let path = identity_file(origin).context("No XDG configuration directory is available")?;
    let directory = path.parent().context("No account directory is available")?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)?;

    let mut temp = tempfile::NamedTempFile::new_in(directory)?;
    use std::io::Write;
    temp.write_all(email.as_bytes())?;
    temp.as_file()
        .set_permissions(fs::Permissions::from_mode(0o600))?;
    temp.as_file().sync_all()?;
    temp.persist(&path)?;

    if let Err(error) = entry(origin).and_then(|credential| {
        credential
            .set_password(password)
            .context("Could not save the password in the desktop password store")
    }) {
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

pub fn remove(origin: &Url) -> Result<()> {
    let path = identity_file(origin);
    if let Some(path) = &path {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error).context("Could not remove the remembered account"),
        }
    }

    match entry(origin)?.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(error) => {
            Err(error).context("Could not remove the password from the desktop password store")
        }
    }
}
