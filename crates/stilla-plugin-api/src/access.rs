//! Who may see and change what inside a workspace (doc 12 "Authorization").
//!
//! The membership role gives the default on the whole workspace:
//! `admin` and `member` (or `editor`, or no role) read and write, `viewer`
//! reads, `guest` sees nothing until a grant says otherwise. Grants
//! (`stilla_acl_grant`) refine that under a path, for a person, a role or
//! everyone: the most specific path wins; on the same path a person's grant
//! beats a role's, which beats everyone's; and at the same level `none`
//! beats the rest. Admins always have everything, so a workspace can never
//! lock out the people who run it; so do instance administrators.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::json;
use stilla_core::{Error, FileMeta, Result, VfsPath};
use uuid::Uuid;

use crate::{Caller, host};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    None,
    Read,
    Write,
}

impl Access {
    pub fn parse(s: &str) -> Option<Access> {
        match s {
            "none" => Some(Access::None),
            "read" => Some(Access::Read),
            "write" => Some(Access::Write),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Grant {
    pub id: Uuid,
    pub path: String,
    /// `user:<uuid>`, `role:<name>` or `everyone`.
    pub subject: String,
    pub access: Access,
}

/// Who is asking: their user id and roles in the workspace.
#[derive(Debug, Clone, Default)]
pub struct Who {
    pub user: Option<Uuid>,
    pub roles: Vec<String>,
    /// Admin of the workspace, or of the instance.
    pub admin: bool,
    pub member: bool,
}

impl Who {
    pub fn of(caller: &Caller, org: Uuid) -> Who {
        let m = caller.principal.as_ref().and_then(|p| p.membership(org));
        let roles: Vec<String> = m
            .map(|m| {
                let mut r = m.roles.clone();
                if let Some(primary) = &m.role
                    && !r.contains(primary)
                {
                    r.push(primary.clone());
                }
                r
            })
            .unwrap_or_default();
        Who {
            user: caller.user_id(),
            admin: caller.global_admin || roles.iter().any(|r| r == "admin"),
            member: m.is_some(),
            roles,
        }
    }

    /// Without a request (a plugin writing as a user): read the roles.
    pub async fn of_user(org: Uuid, user: Uuid) -> Who {
        let rows = host()
            .files
            .db
            .query(
                "SELECT m.role, coalesce(array_agg(r.role) FILTER (WHERE r.role IS NOT NULL), '{}') AS roles \
                 FROM apiplant_membership m LEFT JOIN apiplant_membership_role r ON r.membership_id = m.id \
                 WHERE m.organization_id = $1::uuid AND m.user_id = $2::uuid GROUP BY m.role",
                &[json!(org), json!(user)],
            )
            .await
            .unwrap_or_default();
        let Some(row) = rows.first() else {
            return Who {
                user: Some(user),
                ..Default::default()
            };
        };
        let mut roles: Vec<String> = row["roles"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r.as_str().map(str::to_string))
            .collect();
        if let Some(r) = row["role"].as_str() {
            roles.push(r.to_string());
        }
        Who {
            user: Some(user),
            admin: roles.iter().any(|r| r == "admin"),
            member: true,
            roles,
        }
    }

    /// The default on the whole workspace, from the role.
    pub fn base(&self) -> Access {
        if self.admin {
            return Access::Write;
        }
        if !self.member {
            return Access::None;
        }
        if self.roles.iter().any(|r| r == "member" || r == "editor") || self.roles.is_empty() {
            return Access::Write;
        }
        if self.roles.iter().any(|r| r == "viewer") {
            return Access::Read;
        }
        if self.roles.iter().any(|r| r == "guest") {
            return Access::None;
        }
        // A custom role reads unless a grant says more.
        Access::Read
    }
}

fn under(path: &str, prefix: &str) -> bool {
    prefix == "/"
        || path == prefix
        || path.starts_with(&format!("{}/", prefix.trim_end_matches('/')))
}

/// What `who` may do at `path`, given the workspace's grants.
pub fn decide(grants: &[Grant], who: &Who, path: &str) -> Access {
    if who.admin {
        return Access::Write;
    }
    let level = |subject: &str| -> Option<u8> {
        if subject == "everyone" {
            return Some(1);
        }
        if let Some(role) = subject.strip_prefix("role:") {
            return who.roles.iter().any(|r| r == role).then_some(2);
        }
        if let Some(u) = subject.strip_prefix("user:") {
            return (Some(u) == who.user.map(|u| u.to_string()).as_deref()).then_some(3);
        }
        None
    };
    let mut best: Option<(usize, u8, Access)> = None;
    for g in grants {
        if !under(path, &g.path) {
            continue;
        }
        let Some(lvl) = level(&g.subject) else {
            continue;
        };
        let depth = if g.path == "/" {
            0
        } else {
            g.path.matches('/').count()
        };
        let candidate = (depth, lvl, g.access);
        best = Some(match best {
            None => candidate,
            Some(b) => {
                if (depth, lvl) > (b.0, b.1) {
                    candidate
                } else if (depth, lvl) == (b.0, b.1) && g.access < b.2 {
                    // Same place, same kind of subject: the stricter one.
                    candidate
                } else {
                    b
                }
            }
        });
    }
    best.map(|b| b.2).unwrap_or_else(|| who.base())
}

/// Whether anything under `dir` is visible to `who` even if `dir` itself is
/// not (so the path to a granted folder can be walked).
pub fn opens_below(grants: &[Grant], who: &Who, dir: &str) -> bool {
    grants.iter().any(|g| {
        g.path != dir
            && under(&g.path, dir)
            && g.access != Access::None
            && decide(grants, who, &g.path) != Access::None
    })
}

type Cached = HashMap<Uuid, (Instant, Vec<Grant>)>;
static CACHE: LazyLock<Mutex<Cached>> = LazyLock::new(Default::default);
const TTL: Duration = Duration::from_secs(30);

pub async fn grants(org: Uuid) -> Vec<Grant> {
    if let Some((at, g)) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).get(&org)
        && at.elapsed() < TTL
    {
        return g.clone();
    }
    let rows = host()
        .files
        .db
        .query(
            "SELECT id::text AS id, path, subject, access FROM stilla_acl_grant WHERE org = $1::uuid",
            &[json!(org)],
        )
        .await
        .unwrap_or_default();
    let list: Vec<Grant> = rows
        .iter()
        .filter_map(|r| {
            Some(Grant {
                id: r["id"].as_str()?.parse().ok()?,
                path: r["path"].as_str()?.to_string(),
                subject: r["subject"].as_str()?.to_string(),
                access: Access::parse(r["access"].as_str()?)?,
            })
        })
        .collect();
    CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(org, (Instant::now(), list.clone()));
    list
}

fn forget(org: Uuid) {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).remove(&org);
}

/// What the caller may do at `path` in workspace `org`.
pub async fn acl(caller: &Caller, org: Uuid, path: &VfsPath) -> Access {
    let who = Who::of(caller, org);
    if who.admin {
        return Access::Write;
    }
    decide(&grants(org).await, &who, path.as_str())
}

pub async fn access(caller: &Caller, org: Uuid, path: &VfsPath) -> Access {
    let have = acl(caller, org, path).await;
    if have == Access::None {
        return have;
    }
    match crate::folder_passwords::Check::load(org, Some(caller)).await {
        Ok(check) if check.require(path).await.is_ok() => have,
        _ => Access::None,
    }
}

fn refusal(need: Access, path: &VfsPath) -> Error {
    match need {
        Access::Write => Error::Forbidden(format!("you can look at {path} but not change it")),
        _ => Error::NotFound(path.to_string()),
    }
}

/// `Ok` when the caller may do `need` at `path`. A path they may not read
/// is "not found", so its existence is not given away.
pub async fn require(caller: &Caller, org: Uuid, path: &VfsPath, need: Access) -> Result<()> {
    let have = acl(caller, org, path).await;
    if have >= need {
        return crate::folder_passwords::Check::load(org, Some(caller))
            .await?
            .require(path)
            .await;
    }
    if need == Access::Write && have == Access::None {
        return Err(Error::NotFound(path.to_string()));
    }
    Err(refusal(need, path))
}

/// The same, for a user without a request (plugin writes through
/// [`crate::write_file`]).
pub async fn require_user(org: Uuid, user: Uuid, path: &VfsPath, need: Access) -> Result<()> {
    let who = Who::of_user(org, user).await;
    let have = decide(&grants(org).await, &who, path.as_str());
    if have >= need {
        crate::folder_passwords::Check::load(org, None)
            .await?
            .require(path)
            .await
    } else if have == Access::None {
        Err(Error::NotFound(path.to_string()))
    } else {
        Err(refusal(need, path))
    }
}

/// Keep what the caller may see (entries of one folder, search hits…).
pub async fn visible(caller: &Caller, org: Uuid, entries: Vec<FileMeta>) -> Vec<FileMeta> {
    let who = Who::of(caller, org);
    let g = grants(org).await;
    let Ok(check) = crate::folder_passwords::Check::load(org, Some(caller)).await else {
        return Vec::new();
    };
    let mut visible = Vec::new();
    for entry in entries {
        let dir = entry.kind == stilla_core::FileKind::Dir;
        if (decide(&g, &who, entry.path.as_str()) != Access::None
            || (dir && opens_below(&g, &who, entry.path.as_str())))
            && check.visible_entry(&entry.path, dir).await
        {
            visible.push(entry);
        }
    }
    visible
}

/// Whether the caller may list `dir` (read, or a granted folder below it).
pub async fn may_list_acl(caller: &Caller, org: Uuid, dir: &VfsPath) -> bool {
    let who = Who::of(caller, org);
    if who.admin {
        return true;
    }
    let g = grants(org).await;
    decide(&g, &who, dir.as_str()) != Access::None || opens_below(&g, &who, dir.as_str())
}

pub async fn may_list(caller: &Caller, org: Uuid, dir: &VfsPath) -> bool {
    if !may_list_acl(caller, org, dir).await {
        return false;
    }
    match crate::folder_passwords::Check::load(org, Some(caller)).await {
        Ok(check) => check.require(dir).await.is_ok(),
        Err(_) => false,
    }
}

// --- changing grants (workspace admins) ---------------------------------------

pub async fn set_grant(
    org: Uuid,
    by: Option<Uuid>,
    path: &VfsPath,
    subject: &str,
    access: Access,
) -> Result<Grant> {
    let ok_subject = subject == "everyone"
        || subject
            .strip_prefix("user:")
            .is_some_and(|u| u.parse::<Uuid>().is_ok())
        || subject.strip_prefix("role:").is_some_and(|r| {
            !r.is_empty()
                && r.len() <= 40
                && r.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        });
    if !ok_subject {
        return Err(Error::BadRequest(
            "subject is user:<id>, role:<name> or everyone".into(),
        ));
    }
    let id = Uuid::new_v4();
    let a = match access {
        Access::None => "none",
        Access::Read => "read",
        Access::Write => "write",
    };
    let rows = host()
        .files
        .db
        .query(
            "INSERT INTO stilla_acl_grant (id, org, path, subject, access, created_by) VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6::uuid) \
             ON CONFLICT (org, path, subject) DO UPDATE SET access = EXCLUDED.access RETURNING id::text AS id",
            &[json!(id), json!(org), json!(path.as_str()), json!(subject), json!(a), json!(by)],
        )
        .await?;
    forget(org);
    let id = rows
        .first()
        .and_then(|r| r["id"].as_str()?.parse().ok())
        .unwrap_or(id);
    Ok(Grant {
        id,
        path: path.as_str().to_string(),
        subject: subject.to_string(),
        access,
    })
}

pub async fn remove_grant(org: Uuid, id: Uuid) -> Result<()> {
    host()
        .files
        .db
        .execute(
            "DELETE FROM stilla_acl_grant WHERE org = $1::uuid AND id = $2::uuid",
            &[json!(org), json!(id)],
        )
        .await?;
    forget(org);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(path: &str, subject: &str, access: Access) -> Grant {
        Grant {
            id: Uuid::nil(),
            path: path.into(),
            subject: subject.into(),
            access,
        }
    }

    fn who(roles: &[&str], user: u128) -> Who {
        Who {
            user: Some(Uuid::from_u128(user)),
            roles: roles.iter().map(|r| r.to_string()).collect(),
            admin: roles.contains(&"admin"),
            member: true,
        }
    }

    #[test]
    fn roles_set_the_default() {
        assert_eq!(decide(&[], &who(&["member"], 1), "/a"), Access::Write);
        assert_eq!(decide(&[], &who(&["viewer"], 1), "/a"), Access::Read);
        assert_eq!(decide(&[], &who(&["guest"], 1), "/a"), Access::None);
        assert_eq!(
            decide(&[], &Who::default(), "/a"),
            Access::None,
            "not a member"
        );
    }

    #[test]
    fn the_most_specific_grant_wins() {
        let u = Uuid::from_u128(7);
        let grants = vec![
            g("/HR", "everyone", Access::None),
            g("/HR/Policies", "role:viewer", Access::Read),
            g("/HR", &format!("user:{u}"), Access::Write),
        ];
        let viewer = who(&["viewer"], 1);
        assert_eq!(
            decide(&grants, &viewer, "/HR/salaries.ssheet"),
            Access::None
        );
        assert_eq!(
            decide(&grants, &viewer, "/HR/Policies/leave.sdoc"),
            Access::Read
        );
        assert_eq!(decide(&grants, &viewer, "/Public"), Access::Read);
        assert_eq!(
            decide(&grants, &who(&["member"], 7), "/HR/x"),
            Access::Write,
            "a person beats everyone"
        );
        assert_eq!(
            decide(&grants, &who(&["admin"], 2), "/HR/x"),
            Access::Write,
            "admins always"
        );
        assert!(!under("/HRx", "/HR"));
        assert!(
            opens_below(&grants, &viewer, "/HR"),
            "the way to Policies stays open"
        );
    }

    #[test]
    fn deny_wins_at_the_same_level() {
        let grants = vec![
            g("/X", "role:a", Access::Write),
            g("/X", "role:b", Access::None),
        ];
        assert_eq!(decide(&grants, &who(&["a", "b"], 1), "/X/f"), Access::None);
    }
}
