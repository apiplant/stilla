//! Small things every plugin route needs: query parameters, reading and
//! writing a workspace file through [`crate::host`] (so history, the index
//! and the event stream see it), and one writer at a time per file.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use ntex::web::HttpRequest;
use stilla_core::{Error, FileMeta, Result, VfsPath};
use stilla_platform::{Actor, Workspace};
use uuid::Uuid;

use crate::{Caller, host};

/// Decode `%XX` and `+` in a query value.
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                match std::str::from_utf8(&bytes[i + 1..i + 3])
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                {
                    Some(b) => {
                        out.push(b);
                        i += 3;
                    }
                    None => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A query parameter, decoded.
pub fn query_param(req: &HttpRequest, name: &str) -> Option<String> {
    req.query_string().split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (k == name).then(|| percent_decode(v))
    })
}

/// `?path=` as a workspace path.
pub fn path_param(req: &HttpRequest) -> Result<VfsPath> {
    let raw = query_param(req, "path").ok_or_else(|| Error::BadRequest("missing ?path=".into()))?;
    VfsPath::parse(&raw)
}

/// Who did it, for history: the caller, from this plugin.
pub fn actor(caller: &Caller, source: &'static str) -> Actor<'static> {
    Actor {
        user: caller.user_id(),
        source,
    }
}

/// A file's bytes and metadata.
pub async fn read_file(ws: &Workspace, path: &VfsPath) -> Result<(Vec<u8>, FileMeta)> {
    let meta = ws.fs.stat(path).await?;
    if meta.kind != stilla_core::FileKind::File {
        return Err(Error::BadRequest(format!("{path} is not a file")));
    }
    let host_path = ws.fs.host_path(path).await?;
    let bytes = tokio::fs::read(host_path).await.map_err(Error::Io)?;
    Ok((bytes, meta))
}

/// Write a whole file, versioned and announced.
pub async fn write_file(
    ws: &Workspace,
    path: &VfsPath,
    bytes: &[u8],
    actor: Actor<'_>,
) -> Result<FileMeta> {
    // As the person the plugin acts for (doc 12); background work has none.
    if let Some(user) = actor.user {
        crate::access::require_user(ws.org, user, path, crate::access::Access::Write).await?;
    }
    write_versioned(ws, path, bytes, actor).await
}

/// Write as an authenticated request, including its folder unlocks.
pub async fn write_file_as(
    ws: &Workspace,
    path: &VfsPath,
    bytes: &[u8],
    caller: &Caller,
    source: &'static str,
) -> Result<FileMeta> {
    crate::access::require(caller, ws.org, path, crate::access::Access::Write).await?;
    write_versioned(ws, path, bytes, actor(caller, source)).await
}

async fn write_versioned(
    ws: &Workspace,
    path: &VfsPath,
    bytes: &[u8],
    actor: Actor<'_>,
) -> Result<FileMeta> {
    host()
        .files
        .write_all(
            ws,
            path,
            bytes,
            stilla_platform::WriteOpts {
                create_parents: true,
                ..Default::default()
            },
            actor,
        )
        .await
}

type Locks = Mutex<HashMap<(Uuid, String), Arc<tokio::sync::Mutex<()>>>>;
static LOCKS: LazyLock<Locks> = LazyLock::new(Default::default);

/// Hold while reading, changing and writing back one file, so two requests
/// editing the same board or project never lose each other's change.
pub async fn lock_file(ws: &Workspace, path: &VfsPath) -> tokio::sync::OwnedMutexGuard<()> {
    let lock = {
        let mut map = LOCKS.lock().unwrap_or_else(|e| e.into_inner());
        // Forget locks nobody holds, so the map stays small.
        map.retain(|_, l| Arc::strong_count(l) > 1);
        map.entry((ws.org, path.as_str().to_string()))
            .or_default()
            .clone()
    };
    lock.lock_owned().await
}

/// A `stilla://f/<id>` link or a plain path, as a workspace path.
pub async fn resolve_ref(ws: &Workspace, reference: &str) -> Result<VfsPath> {
    if let Some(rest) = reference.strip_prefix("stilla://f/") {
        let id = rest.split(['/', '#']).next().unwrap_or("");
        let id = Uuid::parse_str(id).map_err(|_| Error::BadRequest("bad file link".into()))?;
        let path = host()
            .files
            .db
            .file_path(ws.org, id)
            .await?
            .ok_or_else(|| Error::NotFound(reference.to_string()))?;
        return VfsPath::parse(&path);
    }
    VfsPath::parse(reference)
}

/// How files name a person: `ana` for ana@example.com (what assignee
/// fields and activity hold, readable in any editor).
pub async fn user_handle(user: Option<Uuid>) -> Option<String> {
    let user = user?;
    let rows = host()
        .files
        .db
        .query(
            "SELECT split_part(email, '@', 1) AS handle FROM apiplant_user WHERE id = $1::uuid",
            &[serde_json::json!(user)],
        )
        .await
        .ok()?;
    rows.first()?.get("handle")?.as_str().map(str::to_string)
}

/// A file's versions, oldest first (doc 16).
pub async fn file_versions(ws: &Workspace, path: &VfsPath) -> Result<Vec<stilla_db::Version>> {
    let mut list = host().files.versions.list(ws.org, path).await?;
    list.sort_by_key(|v| v.seq);
    Ok(list)
}

/// What a version holds.
pub async fn version_bytes(ws: &Workspace, id: i64) -> Result<Vec<u8>> {
    let v = host().files.versions.get(ws.org, id).await?;
    stilla_versions::read_all(&host().files.versions, &ws.slug, &v).await
}
