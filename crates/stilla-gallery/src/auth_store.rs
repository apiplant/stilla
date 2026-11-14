use std::fs::{self, DirBuilder};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use reqwest::Url;

fn file(origin: &Url) -> Option<PathBuf> {
    super::server_config_file("auth", origin)
}

pub fn exists(origin: &Url) -> bool {
    file(origin).is_some_and(|path| path.is_file())
}

pub fn load(origin: &Url) -> Result<Option<String>> {
    let Some(path) = file(origin) else {
        return Ok(None);
    };
    let file = match fs::File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context("Could not read the saved session"),
    };
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file()
            && metadata.permissions().mode() & 0o077 == 0
            && metadata.len() <= 16_384,
        "The saved session must be a private file"
    );
    std::io::read_to_string(file)
        .map(Some)
        .context("Could not read the saved session")
}

pub fn save(origin: &Url, token: &str) -> Result<()> {
    let path = file(origin).context("No XDG configuration directory is available")?;
    let directory = path.parent().context("No session directory is available")?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)?;
    let mut temp = tempfile::NamedTempFile::new_in(directory)?;
    temp.write_all(token.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

pub fn remove(origin: &Url) -> Result<()> {
    if let Some(path) = file(origin) {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error).context("Could not remove the saved session"),
        }
    }
    Ok(())
}
