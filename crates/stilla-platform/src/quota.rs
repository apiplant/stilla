//! Quotas (M4.5): a person's quota covers the live files of every workspace
//! they own, the one made for them at sign-up and any they created (the
//! owner is the workspace's first admin). History does not count (doc 16);
//! the trash does, until it is emptied. Writes that would go over are
//! refused with 507 and a message saying how much is left.
//!
//! Usage is measured on disk (a walk of the workspace directory) and cached
//! for a minute; writes adjust the cached figure, deletes drop it.
//!
//! Instance settings (`stilla_instance_settings`) hold whether anyone may
//! sign up and the default quota; `stilla_user_quota` one person's own.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::json;
use stilla_core::{Error, INTERNAL_DIR, Result};
use stilla_db::StillaDb;
use uuid::Uuid;

const FRESH: Duration = Duration::from_secs(60);

pub struct Quota {
    db: StillaDb,
    data_dir: PathBuf,
    usage: Mutex<HashMap<Uuid, (u64, Instant)>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Settings {
    pub signup_open: bool,
    /// Bytes; 0 = unlimited.
    pub default_quota_bytes: u64,
}

/// What one person may store and has stored.
#[derive(Debug, Clone, Serialize)]
pub struct Account {
    pub user_id: Uuid,
    /// Bytes; 0 = unlimited.
    pub quota_bytes: u64,
    /// Their own quota, not the default.
    pub own: bool,
    pub used_bytes: u64,
    pub workspaces: Vec<Uuid>,
}

/// Bytes under `root`, skipping Stilla's work in progress (temporary files
/// and unfinished uploads) but not the trash.
pub fn measure(root: &Path) -> u64 {
    fn walk(dir: &Path, top: bool) -> u64 {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return 0;
        };
        let mut n = 0;
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let name = e.file_name();
            if ft.is_dir() {
                if top && name == INTERNAL_DIR {
                    n += walk(&e.path().join("trash"), false);
                } else {
                    n += walk(&e.path(), false);
                }
            } else if ft.is_file() && !name.to_string_lossy().ends_with(".stilla-tmp") {
                n += e.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
        n
    }
    walk(root, true)
}

pub fn human(bytes: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", U[i])
    }
}

impl Quota {
    pub fn new(db: StillaDb, data_dir: PathBuf) -> Quota {
        Quota {
            db,
            data_dir,
            usage: Mutex::new(HashMap::new()),
        }
    }

    pub async fn settings(&self) -> Settings {
        let rows = self
            .db
            .query("SELECT key, value FROM stilla_instance_settings", &[])
            .await
            .unwrap_or_default();
        let get = |k: &str| {
            rows.iter()
                .find(|r| r["key"] == k)
                .map(|r| r["value"].clone())
        };
        Settings {
            signup_open: get("signup_open").and_then(|v| v.as_bool()).unwrap_or(true),
            default_quota_bytes: get("default_quota_bytes")
                .and_then(|v| v.as_u64())
                .unwrap_or(0),
        }
    }

    pub async fn set_setting(&self, key: &str, value: serde_json::Value) -> Result<()> {
        self.db
            .execute(
                "INSERT INTO stilla_instance_settings (key, value) VALUES ($1, $2::jsonb) \
                 ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
                &[json!(key), json!(value.to_string())],
            )
            .await?;
        Ok(())
    }

    /// `None` goes back to the default.
    pub async fn set_user_quota(&self, user: Uuid, bytes: Option<u64>) -> Result<()> {
        match bytes {
            Some(b) => self
                .db
                .execute(
                    "INSERT INTO stilla_user_quota (user_id, quota_bytes) VALUES ($1::uuid, $2::bigint) \
                     ON CONFLICT (user_id) DO UPDATE SET quota_bytes = EXCLUDED.quota_bytes",
                    &[json!(user), json!(b)],
                )
                .await?,
            None => self
                .db
                .execute("DELETE FROM stilla_user_quota WHERE user_id = $1::uuid", &[json!(user)])
                .await?,
        };
        Ok(())
    }

    /// Who owns a workspace: its first admin.
    pub async fn owner(&self, org: Uuid) -> Option<Uuid> {
        self.db
            .query(
                "SELECT user_id::text AS u FROM apiplant_membership \
                 WHERE organization_id = $1::uuid AND role = 'admin' ORDER BY created_at, id LIMIT 1",
                &[json!(org)],
            )
            .await
            .ok()?
            .first()
            .and_then(|r| r["u"].as_str()?.parse().ok())
    }

    async fn owned(&self, user: Uuid) -> Vec<Uuid> {
        self.db
            .query(
                "SELECT m.organization_id::text AS o FROM apiplant_membership m \
                 WHERE m.user_id = $1::uuid AND m.role = 'admin' AND NOT EXISTS ( \
                   SELECT 1 FROM apiplant_membership e WHERE e.organization_id = m.organization_id \
                   AND e.role = 'admin' AND (e.created_at, e.id) < (m.created_at, m.id))",
                &[json!(user)],
            )
            .await
            .unwrap_or_default()
            .iter()
            .filter_map(|r| r["o"].as_str()?.parse().ok())
            .collect()
    }

    /// Bytes stored in a workspace.
    pub async fn usage(&self, org: Uuid) -> u64 {
        if let Some((n, at)) = self
            .usage
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&org)
            && at.elapsed() < FRESH
        {
            return *n;
        }
        let Some(dir) = self.db.workspace_dir(org).await.ok().flatten() else {
            return 0;
        };
        let root = self.data_dir.join("workspaces").join(dir);
        let n = tokio::task::spawn_blocking(move || measure(&root))
            .await
            .unwrap_or(0);
        self.usage
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(org, (n, Instant::now()));
        n
    }

    /// A write changed a workspace by `delta` bytes.
    pub fn adjust(&self, org: Uuid, delta: i64) {
        if let Some((n, _)) = self
            .usage
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_mut(&org)
        {
            *n = n.saturating_add_signed(delta);
        }
    }

    /// Something left (or came back): measure again next time.
    pub fn forget(&self, org: Uuid) {
        self.usage
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&org);
    }

    pub async fn account(&self, user: Uuid) -> Account {
        let own = self
            .db
            .query(
                "SELECT quota_bytes FROM stilla_user_quota WHERE user_id = $1::uuid",
                &[json!(user)],
            )
            .await
            .ok()
            .and_then(|r| r.first().and_then(|r| r["quota_bytes"].as_u64()));
        let quota_bytes = match own {
            Some(q) => q,
            None => self.settings().await.default_quota_bytes,
        };
        let workspaces = self.owned(user).await;
        let mut used_bytes = 0;
        for org in &workspaces {
            used_bytes += self.usage(*org).await;
        }
        Account {
            user_id: user,
            quota_bytes,
            own: own.is_some(),
            used_bytes,
            workspaces,
        }
    }

    /// Refuse a write that would add `growth` bytes to `org` beyond its
    /// owner's quota.
    pub async fn check(&self, org: Uuid, growth: i64) -> Result<()> {
        if growth <= 0 {
            return Ok(());
        }
        let Some(owner) = self.owner(org).await else {
            return Ok(());
        };
        let a = self.account(owner).await;
        if a.quota_bytes == 0 || a.used_bytes.saturating_add(growth as u64) <= a.quota_bytes {
            return Ok(());
        }
        let left = a.quota_bytes.saturating_sub(a.used_bytes);
        Err(Error::QuotaExceeded(format!(
            "this needs {} but only {} of {} is left; free some space (and empty the trash) or ask the instance admin for more",
            human(growth as u64),
            human(left),
            human(a.quota_bytes)
        )))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn measures_live_files_and_the_trash_not_work_in_progress() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        std::fs::create_dir_all(r.join("a/b")).unwrap();
        std::fs::write(r.join("a/b/f"), vec![0u8; 100]).unwrap();
        std::fs::write(r.join("a/half.stilla-tmp"), vec![0u8; 1000]).unwrap();
        std::fs::create_dir_all(r.join(".stilla/trash/x")).unwrap();
        std::fs::write(r.join(".stilla/trash/x/old"), vec![0u8; 10]).unwrap();
        std::fs::create_dir_all(r.join(".stilla/uploads")).unwrap();
        std::fs::write(r.join(".stilla/uploads/part"), vec![0u8; 5000]).unwrap();
        assert_eq!(super::measure(r), 110);
    }

    #[test]
    fn sizes_read_well() {
        assert_eq!(super::human(512), "512 B");
        assert_eq!(super::human(10 * 1024 * 1024 * 1024), "10.0 GB");
    }
}
