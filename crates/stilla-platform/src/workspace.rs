//! Organisation → workspace directory (doc 15).
//!
//! Each organisation's files live in `<data_dir>/workspaces/<dir>/` and their
//! history in `<data_dir>/versions/<dir>/`, where `dir` is the
//! organisation's slug (its id when the slug is not a safe directory name).
//! `stilla_workspaces` records which directory is whose, so the
//! organisation hooks ([`crate::hooks`]) can rename it when the slug changes
//! and set it aside when the organisation is deleted.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use apiplant_server::AppState;
use stilla_core::{Error, Result};
use stilla_db::StillaDb;
use stilla_vfs::LocalFs;
use tokio::sync::Mutex;
use uuid::Uuid;

/// One organisation's files.
#[derive(Debug)]
pub struct Workspace {
    pub org: Uuid,
    /// The directory name under `workspaces/` and `versions/`.
    pub slug: String,
    pub fs: LocalFs,
}

type OpenHook = Arc<dyn Fn(Arc<Workspace>) + Send + Sync>;
type CloseHook = Arc<dyn Fn(Uuid, &str) + Send + Sync>;

/// Every workspace, opened on first use.
pub struct Workspaces {
    data_dir: PathBuf,
    db: StillaDb,
    open: Mutex<HashMap<Uuid, Arc<Workspace>>>,
    /// Told when a workspace is opened (the watcher starts) and closed
    /// (renamed or deleted: the watcher and index let go of it).
    on_open: std::sync::OnceLock<OpenHook>,
    on_close: std::sync::OnceLock<CloseHook>,
}

/// A slug that is safe as one directory name (doc 15): `[a-z0-9-]`, not
/// starting with `-`, at most 63 bytes.
pub fn is_safe_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 63
        && !slug.starts_with('-')
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The directory for an organisation: its slug, or its id.
fn dir_name(org: Uuid, slug: Option<&str>) -> String {
    match slug {
        Some(slug) if is_safe_slug(slug) => slug.to_string(),
        _ => org.to_string(),
    }
}

fn io(e: std::io::Error) -> Error {
    Error::Io(e)
}

/// Move `from` to `to` if `from` exists.
async fn move_if_present(from: &Path, to: &Path) -> Result<()> {
    if tokio::fs::try_exists(from).await.unwrap_or(false) {
        if let Some(parent) = to.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(io)?;
        }
        tokio::fs::rename(from, to).await.map_err(io)?;
    }
    Ok(())
}

impl Workspaces {
    pub fn new(data_dir: &Path, db: StillaDb) -> Workspaces {
        Workspaces {
            data_dir: data_dir.to_path_buf(),
            db,
            open: Mutex::new(HashMap::new()),
            on_open: std::sync::OnceLock::new(),
            on_close: std::sync::OnceLock::new(),
        }
    }

    pub fn on_open(&self, f: impl Fn(Arc<Workspace>) + Send + Sync + 'static) {
        let _ = self.on_open.set(Arc::new(f));
    }

    pub fn on_close(&self, f: impl Fn(Uuid, &str) + Send + Sync + 'static) {
        let _ = self.on_close.set(Arc::new(f));
    }

    fn closed(&self, org: Uuid, dir: &str) {
        if let Some(f) = self.on_close.get() {
            f(org, dir);
        }
    }

    /// The workspace of an organisation Stilla already knows (it has a
    /// directory), without asking the platform. For background work.
    pub async fn get_known(&self, org: Uuid) -> Result<Arc<Workspace>> {
        let mut open = self.open.lock().await;
        if let Some(ws) = open.get(&org) {
            return Ok(ws.clone());
        }
        let dir = self
            .db
            .workspace_dir(org)
            .await?
            .ok_or_else(|| Error::NotFound(format!("workspace of {org}")))?;
        self.open_locked(&mut open, org, dir).await
    }

    async fn open_locked(
        &self,
        open: &mut HashMap<Uuid, Arc<Workspace>>,
        org: Uuid,
        dir: String,
    ) -> Result<Arc<Workspace>> {
        let fs = LocalFs::open(self.workspace_path(&dir)).await?;
        tracing::info!(%org, dir, "workspace opened");
        let ws = Arc::new(Workspace { org, slug: dir, fs });
        open.insert(org, ws.clone());
        if let Some(f) = self.on_open.get() {
            f(ws.clone());
        }
        Ok(ws)
    }

    /// Every organisation that has a workspace directory.
    pub async fn known(&self) -> Result<Vec<Uuid>> {
        self.db.workspace_orgs().await
    }

    fn workspace_path(&self, dir: &str) -> PathBuf {
        self.data_dir.join("workspaces").join(dir)
    }

    fn versions_path(&self, dir: &str) -> PathBuf {
        self.data_dir.join("versions").join(dir)
    }

    /// The workspace of organisation `org`, creating its directory the first
    /// time it is used (an organisation created before Stilla knew about it,
    /// or by a path that skips the hooks, such as registration).
    pub async fn get(&self, state: &AppState, org: Uuid) -> Result<Arc<Workspace>> {
        let mut open = self.open.lock().await;
        if let Some(ws) = open.get(&org) {
            return Ok(ws.clone());
        }
        let dir = match self.db.workspace_dir(org).await? {
            Some(dir) => dir,
            None => {
                let dir = dir_name(org, org_slug(state, org).await?.as_deref());
                self.db.set_workspace_dir(org, &dir).await?;
                dir
            }
        };
        self.open_locked(&mut open, org, dir).await
    }

    /// A new organisation: give it its directory now.
    pub async fn provision(&self, org: Uuid, slug: Option<&str>) -> Result<()> {
        if self.db.workspace_dir(org).await?.is_some() {
            return Ok(());
        }
        let dir = dir_name(org, slug);
        LocalFs::open(self.workspace_path(&dir)).await?;
        self.db.set_workspace_dir(org, &dir).await?;
        tracing::info!(%org, dir, "workspace provisioned");
        Ok(())
    }

    /// The organisation's slug may have changed: follow it on disk, moving
    /// the files and their history together.
    pub async fn renamed(&self, org: Uuid, slug: Option<&str>) -> Result<()> {
        let mut open = self.open.lock().await;
        let Some(old) = self.db.workspace_dir(org).await? else {
            drop(open);
            return self.provision(org, slug).await;
        };
        let new = dir_name(org, slug);
        if new == old {
            return Ok(());
        }
        if tokio::fs::try_exists(self.workspace_path(&new))
            .await
            .unwrap_or(false)
        {
            return Err(Error::AlreadyExists(format!("workspace directory {new}")));
        }
        move_if_present(&self.workspace_path(&old), &self.workspace_path(&new)).await?;
        if let Err(e) = move_if_present(&self.versions_path(&old), &self.versions_path(&new)).await
        {
            // Put the files back rather than leave them split from their history.
            let _ = move_if_present(&self.workspace_path(&new), &self.workspace_path(&old)).await;
            return Err(e);
        }
        self.db.set_workspace_dir(org, &new).await?;
        open.remove(&org);
        self.closed(org, &old);
        tracing::info!(%org, from = old, to = new, "workspace renamed");
        Ok(())
    }

    /// A deleted organisation: set its files and history aside under
    /// `<data_dir>/deleted/` rather than destroying them (doc 15: a grace
    /// period; purging is a later job).
    pub async fn removed(&self, org: Uuid) -> Result<()> {
        let mut open = self.open.lock().await;
        open.remove(&org);
        let Some(dir) = self.db.workspace_dir(org).await? else {
            return Ok(());
        };
        self.closed(org, &dir);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default();
        let aside = self.data_dir.join("deleted").join(format!("{dir}-{stamp}"));
        move_if_present(&self.workspace_path(&dir), &aside.join("files")).await?;
        move_if_present(&self.versions_path(&dir), &aside.join("versions")).await?;
        self.db.forget_workspace(org).await?;
        tracing::info!(%org, dir, aside = %aside.display(), "workspace set aside");
        Ok(())
    }
}

async fn org_slug(state: &AppState, org: Uuid) -> Result<Option<String>> {
    let table = state
        .app
        .resources
        .get("organization")
        .map(|r| r.table_name())
        .ok_or_else(|| Error::Forbidden("organisations are not enabled".into()))?;
    let sql = format!("SELECT slug FROM \"{table}\" WHERE id = $1::uuid");
    let rows = state
        .db
        .raw_json(&sql, &[serde_json::Value::String(org.to_string())])
        .await
        .map_err(|e| Error::Io(std::io::Error::other(e.to_string())))?;
    let row = rows
        .as_array()
        .and_then(|rows| rows.first())
        .ok_or_else(|| Error::NotFound(format!("organisation {org}")))?;
    Ok(row.get("slug").and_then(|s| s.as_str()).map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::{dir_name, is_safe_slug};

    #[test]
    fn slugs() {
        assert!(is_safe_slug("acme-2"));
        for bad in ["", "-x", "Acme", "a/b", "..", "a.b", &"x".repeat(64)] {
            assert!(!is_safe_slug(bad), "{bad:?}");
        }
        let id = uuid::Uuid::nil();
        assert_eq!(dir_name(id, Some("acme")), "acme");
        assert_eq!(dir_name(id, Some("../etc")), id.to_string());
        assert_eq!(dir_name(id, None), id.to_string());
    }
}
