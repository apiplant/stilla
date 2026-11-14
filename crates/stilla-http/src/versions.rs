//! File history over HTTP (doc 16).
//!
//! ```text
//! GET  /api/fs/versions?path=          → {versions: [...]}, newest first
//! GET  /api/fs/versions/raw?id=        → the version's bytes
//! POST /api/fs/versions/restore {id, to?}
//! ```

use futures_util::stream;
use ntex::util::Bytes;
use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_core::VfsPath;
use stilla_plugin_api::{AppState, State};

use crate::fs::{actor, workspace};

#[derive(Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    path: String,
}

pub async fn list(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<ListQuery>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let path = vfs!(VfsPath::parse(&q.path));
    try_or!(crate::fs::allowed(&caller, &ws, &path, stilla_plugin_api::access::Access::Read).await);
    let versions = vfs!(
        stilla_plugin_api::host()
            .files
            .versions
            .list(ws.org, &path)
            .await
    );
    HttpResponse::Ok().json(&json!({ "path": path, "versions": versions }))
}

#[derive(Deserialize)]
pub struct IdQuery {
    id: i64,
}

pub async fn raw(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<IdQuery>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let versions = stilla_plugin_api::host().files.versions.clone();
    let version = vfs!(versions.get(ws.org, q.id).await);
    let of = vfs!(VfsPath::parse(&version.path));
    try_or!(crate::fs::allowed(&caller, &ws, &of, stilla_plugin_api::access::Access::Read).await);
    let name = version
        .path
        .rsplit('/')
        .next()
        .unwrap_or("file")
        .to_string();
    let slug = ws.slug.clone();
    let chunks = version.chunks.clone();
    let body = stream::unfold(0usize, move |i| {
        let (versions, slug, chunks) = (versions.clone(), slug.clone(), chunks.clone());
        async move {
            let chunk = chunks.get(i)?;
            Some((
                versions
                    .chunk(&slug, &chunk.hash)
                    .await
                    .map(Bytes::from)
                    .map_err(|e| std::io::Error::other(e.to_string())),
                i + 1,
            ))
        }
    });
    let ascii: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || ".-_ ".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    HttpResponse::Ok()
        .header("content-type", "application/octet-stream")
        .header("cache-control", "private, no-store")
        .header("x-content-type-options", "nosniff")
        .header(
            "content-disposition",
            format!("attachment; filename=\"v{}-{ascii}\"", version.seq),
        )
        .streaming(Box::pin(body))
}

#[derive(Deserialize)]
pub struct RestoreBody {
    id: i64,
    to: Option<VfsPath>,
}

pub async fn restore(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<RestoreBody>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let files = &stilla_plugin_api::host().files;
    let version = vfs!(files.versions.get(ws.org, body.id).await);
    let of = vfs!(VfsPath::parse(&version.path));
    try_or!(
        crate::fs::allowed(
            &caller,
            &ws,
            body.to.as_ref().unwrap_or(&of),
            stilla_plugin_api::access::Access::Write
        )
        .await
    );
    try_or!(crate::fs::allowed(&caller, &ws, &of, stilla_plugin_api::access::Access::Read).await);
    let meta = vfs!(
        files
            .restore(&ws, &version, body.to.as_ref(), actor(&caller, "restore"))
            .await
    );
    HttpResponse::Ok().json(&meta)
}

#[derive(Deserialize)]
pub struct MetaBody {
    /// A name for the version ("Sent to client"); empty clears it.
    label: Option<String>,
    /// Kept forever, whatever the retention rules say.
    pinned: Option<bool>,
}

/// `PATCH /api/fs/versions/{id} {label, pinned}`
pub async fn set_meta(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<MetaBody>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let Some(id) = req
        .match_info()
        .get("id")
        .and_then(|s| s.parse::<i64>().ok())
    else {
        return crate::fs::fail(stilla_core::Error::NotFound("version".into()));
    };
    let db = &stilla_plugin_api::host().files.db;
    let existing = vfs!(db.get_version(ws.org, id).await);
    let path = vfs!(VfsPath::parse(&existing.path));
    try_or!(
        crate::fs::allowed(
            &caller,
            &ws,
            &path,
            stilla_plugin_api::access::Access::Write
        )
        .await
    );
    let version = vfs!(
        db.set_version_meta(ws.org, id, body.label.as_deref(), body.pinned)
            .await
    );
    HttpResponse::Ok().json(&version)
}

#[derive(Deserialize)]
pub struct AsOfQuery {
    #[serde(default)]
    path: String,
    /// RFC 3339 (`2026-11-01T12:00:00Z`).
    at: String,
}

/// `GET /api/fs/asof?path=&at=`: what a folder held at a past moment, from
/// history: `{files: [{name, path, version}], dirs: [name]}`. Files never
/// versioned (git repositories, very large files) are not in it.
pub async fn as_of(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<AsOfQuery>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let dir = vfs!(VfsPath::parse(&q.path));
    try_or!(crate::fs::may_see(&caller, &ws, &dir).await);
    let db = &stilla_plugin_api::host().files.db;
    let versions = vfs!(db.versions_as_of(ws.org, &q.at).await);
    let mut files = Vec::new();
    let mut dirs = std::collections::BTreeSet::new();
    let check = vfs!(stilla_plugin_api::folder_passwords::Check::load(ws.org, Some(&caller)).await);
    let who = stilla_plugin_api::access::Who::of(&caller, ws.org);
    let grants = stilla_plugin_api::access::grants(ws.org).await;
    for v in versions {
        let Ok(path) = VfsPath::parse(&v.path) else {
            continue;
        };
        if !path.starts_with(&dir)
            || stilla_plugin_api::access::decide(&grants, &who, path.as_str())
                == stilla_plugin_api::access::Access::None
            || check.require(&path).await.is_err()
        {
            continue;
        }
        if path.parent().as_ref() == Some(&dir) {
            files.push(json!({ "name": path.name(), "path": path, "version": v }));
        } else if path.starts_with(&dir) && path != dir {
            // A file deeper down: its first folder below `dir` existed.
            if let Some(first) = path.segments().nth(dir.segments().count()) {
                dirs.insert(first.to_string());
            }
        }
    }
    files.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    HttpResponse::Ok().json(&json!({ "path": dir, "at": q.at, "files": files, "dirs": dirs }))
}

pub fn routes(cfg: &mut web::ServiceConfig<apiplant_server::Shared>) {
    cfg.route("/api/fs/versions", web::get().to(list))
        .route("/api/fs/versions/raw", web::get().to(raw))
        .route("/api/fs/versions/restore", web::post().to(restore))
        .route("/api/fs/versions/{id}", web::patch().to(set_meta))
        .route("/api/fs/asof", web::get().to(as_of));
}
