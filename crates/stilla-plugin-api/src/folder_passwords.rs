//! Folder passwords are an additional check after workspace authorization.
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use argon2::password_hash::{
    PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng,
};
use serde_json::json;
use stilla_core::{Error, Result, VfsPath};
use uuid::Uuid;

use crate::{Caller, Workspace, host};

type Session = (Uuid, blake3::Hash);
type Unlock = (Session, Uuid);
static UNLOCKED: LazyLock<Mutex<HashMap<Unlock, Instant>>> = LazyLock::new(Default::default);
const UNLOCK_FOR: Duration = Duration::from_secs(12 * 3600);
static ATTEMPTS: LazyLock<Mutex<HashMap<Uuid, Instant>>> = LazyLock::new(Default::default);

struct Lock {
    path: VfsPath,
    revision: Uuid,
}

async fn locks(org: Uuid) -> Result<Vec<Lock>> {
    let rows = host().files.db.query(
        "SELECT path, revision::text AS revision FROM stilla_folder_password WHERE org = $1::uuid",
        &[json!(org)],
    ).await?;
    rows.into_iter()
        .map(|row| {
            Ok(Lock {
                path: VfsPath::parse(row["path"].as_str().ok_or_else(invalid_record)?)?,
                revision: row["revision"]
                    .as_str()
                    .and_then(|id| id.parse().ok())
                    .ok_or_else(invalid_record)?,
            })
        })
        .collect()
}

fn invalid_record() -> Error {
    std::io::Error::other("invalid folder password record").into()
}

// Check symlink aliases as well as the path the client supplied. Resolve the
// deepest existing ancestor so new destinations inherit their parent's lock.
pub async fn canonical(ws: &Workspace, path: &VfsPath) -> Result<VfsPath> {
    let mut host_path = ws.fs.root().to_path_buf();
    host_path.extend(path.segments());
    let mut probe = host_path.as_path();
    loop {
        match tokio::fs::canonicalize(probe).await {
            Ok(resolved) => {
                let resolved = resolved.join(
                    host_path
                        .strip_prefix(probe)
                        .map_err(std::io::Error::other)?,
                );
                let relative = resolved.strip_prefix(ws.fs.root()).ok();
                return relative.map_or_else(
                    || Ok(path.clone()),
                    |p| VfsPath::parse(&p.to_string_lossy()),
                );
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                probe = probe
                    .parent()
                    .ok_or_else(|| Error::NotFound(path.to_string()))?;
            }
            Err(e) => return Err(e.into()),
        }
    }
}

pub struct Check {
    ws: Option<std::sync::Arc<Workspace>>,
    locks: Vec<Lock>,
    session: Option<Session>,
}

impl Check {
    pub async fn load(org: Uuid, caller: Option<&Caller>) -> Result<Self> {
        let locks = locks(org).await?;
        let ws = if locks.is_empty() {
            None
        } else {
            Some(host().workspaces.get_known(org).await?)
        };
        Ok(Self {
            ws,
            locks,
            session: caller.and_then(Caller::password_session),
        })
    }

    pub async fn require(&self, path: &VfsPath) -> Result<()> {
        self.check(path, false, false).await
    }

    pub async fn require_tree(&self, path: &VfsPath) -> Result<()> {
        self.check(path, true, false).await
    }

    /// Recursive moves and deletions would detach a path-based password record.
    pub async fn preserve_tree(&self, path: &VfsPath) -> Result<()> {
        self.check(path, true, true).await
    }

    pub async fn visible_entry(&self, path: &VfsPath, directory: bool) -> bool {
        match self.require(path).await {
            Ok(()) => true,
            Err(Error::FolderLocked(locked)) => directory && path.as_str() == locked,
            Err(_) => false,
        }
    }

    async fn check(&self, path: &VfsPath, tree: bool, preserve: bool) -> Result<()> {
        let Some(ws) = &self.ws else {
            return Ok(());
        };
        let target = canonical(ws, path).await?;
        let mut matching: Vec<_> = self
            .locks
            .iter()
            .filter(|lock| {
                let affected =
                    |p: &VfsPath| p.starts_with(&lock.path) || (tree && lock.path.starts_with(p));
                affected(path) || affected(&target)
            })
            .collect();
        matching.sort_by_key(|lock| lock.path.as_str().len());
        let unlocked = UNLOCKED.lock().unwrap_or_else(|e| e.into_inner());
        for lock in matching {
            if preserve && (lock.path.starts_with(path) || lock.path.starts_with(&target)) {
                return Err(Error::Forbidden("remove folder password protection before moving, copying, or deleting this folder".into()));
            }
            if !self
                .session
                .and_then(|session| unlocked.get(&(session, lock.revision)))
                .is_some_and(|until| *until > Instant::now())
            {
                return Err(Error::FolderLocked(lock.path.to_string()));
            }
        }
        Ok(())
    }
}

pub async fn set(ws: &Workspace, path: &VfsPath, password: Option<String>) -> Result<()> {
    let db = &host().files.db;
    if let Some(password) = password {
        if password.is_empty() || password.len() > 256 {
            return Err(Error::BadRequest(
                "Folder passwords must be between 1 and 256 bytes.".into(),
            ));
        }
        let hash = tokio::task::spawn_blocking(move || {
            let salt = SaltString::generate(&mut OsRng);
            argon2::Argon2::default()
                .hash_password(password.as_bytes(), &salt)
                .map(|hash| hash.to_string())
                .map_err(|e| std::io::Error::other(e.to_string()))
        })
        .await
        .map_err(std::io::Error::other)??;
        db.execute(
            "INSERT INTO stilla_folder_password (org, path, revision, password_hash) VALUES ($1::uuid, $2, $3::uuid, $4)
             ON CONFLICT (org, path) DO UPDATE SET revision = excluded.revision, password_hash = excluded.password_hash",
            &[json!(ws.org), json!(path.as_str()), json!(Uuid::new_v4()), json!(hash)],
        ).await?;
    } else {
        db.execute(
            "DELETE FROM stilla_folder_password WHERE org = $1::uuid AND path = $2",
            &[json!(ws.org), json!(path.as_str())],
        )
        .await?;
    }
    Ok(())
}

pub async fn unlock(
    caller: &Caller,
    ws: &Workspace,
    path: &VfsPath,
    password: String,
) -> Result<()> {
    let session = caller.password_session().ok_or(Error::Unauthorized)?;
    if password.len() > 256 {
        return Err(Error::BadRequest("Password is too long.".into()));
    }
    let rows = host().files.db.query(
        "SELECT revision::text AS revision, password_hash FROM stilla_folder_password WHERE org = $1::uuid AND path = $2",
        &[json!(ws.org), json!(path.as_str())],
    ).await?;
    let Some(row) = rows.first() else {
        return Ok(());
    };
    let revision = row["revision"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .ok_or_else(invalid_record)?;
    let hash = row["password_hash"]
        .as_str()
        .ok_or_else(invalid_record)?
        .to_owned();
    {
        let now = Instant::now();
        let mut attempts = ATTEMPTS.lock().unwrap_or_else(|e| e.into_inner());
        attempts.retain(|_, until| *until > now);
        if attempts.contains_key(&session.0) {
            return Err(Error::BadRequest(
                "Wait a moment before trying again.".into(),
            ));
        }
        attempts.insert(session.0, now + Duration::from_secs(2));
    }
    let valid = tokio::task::spawn_blocking(move || {
        PasswordHash::new(&hash).is_ok_and(|hash| {
            argon2::Argon2::default()
                .verify_password(password.as_bytes(), &hash)
                .is_ok()
        })
    })
    .await
    .map_err(std::io::Error::other)?;
    if !valid {
        return Err(Error::Forbidden("Incorrect folder password.".into()));
    }
    ATTEMPTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&session.0);
    let now = Instant::now();
    let mut unlocked = UNLOCKED.lock().unwrap_or_else(|e| e.into_inner());
    unlocked.retain(|_, until| *until > now);
    unlocked.insert((session, revision), now + UNLOCK_FOR);
    Ok(())
}
