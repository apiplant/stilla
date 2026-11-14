//! The trash, stars and recent files.
//!
//! ```text
//! GET  /api/trash                       → {items: [...]}, newest first
//! POST /api/trash/restore {ids, to?}    → each restored to where it was (or `to`)
//! POST /api/trash/purge   {ids} | {all} → gone for good
//! GET  /api/starred                     → {entries: [FileMeta]}
//! POST /api/starred       {path, on}
//! GET  /api/recent                      → {entries: [FileMeta]}
//! POST /api/recent        {path}        → the shell calls this on open
//! ```

use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_core::{Error, FileMeta, VfsPath};
use stilla_plugin_api::{AppState, Caller, State, Workspace};
use uuid::Uuid;

use crate::fs::{actor, fail, files, workspace};

pub async fn trash_list(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let items = vfs!(files().db.trash_list(ws.org).await);
    let who = stilla_plugin_api::access::Who::of(&caller, ws.org);
    let grants = stilla_plugin_api::access::grants(ws.org).await;
    let check = vfs!(stilla_plugin_api::folder_passwords::Check::load(ws.org, Some(&caller)).await);
    let mut visible = Vec::new();
    for item in items {
        let Ok(path) = VfsPath::parse(&item.original_path) else {
            continue;
        };
        if stilla_plugin_api::access::decide(&grants, &who, path.as_str())
            >= stilla_plugin_api::access::Access::Write
            && check.require_tree(&path).await.is_ok()
        {
            visible.push(item);
        }
    }
    HttpResponse::Ok().json(&json!({ "items": visible }))
}

#[derive(Deserialize)]
pub struct RestoreBody {
    ids: Vec<Uuid>,
    to: Option<VfsPath>,
}

pub async fn trash_restore(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<RestoreBody>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    if body.to.is_some() && body.ids.len() != 1 {
        return fail(Error::BadRequest("`to` needs exactly one id".into()));
    }
    let _guard = stilla_plugin_api::lock_file(&ws, &VfsPath::root()).await;
    let check = vfs!(stilla_plugin_api::folder_passwords::Check::load(ws.org, Some(&caller)).await);
    let mut results = Vec::new();
    for id in &body.ids {
        let restore = async {
            let item = files().db.trash_get(ws.org, *id).await?;
            let original = VfsPath::parse(&item.original_path)?;
            let target = body.to.as_ref().unwrap_or(&original);
            let need = stilla_plugin_api::access::Access::Write;
            stilla_plugin_api::access::require(&caller, ws.org, &original, need).await?;
            stilla_plugin_api::access::require(&caller, ws.org, target, need).await?;
            check.require_tree(&original).await?;
            check.require_tree(target).await?;
            files()
                .untrash(&ws, *id, body.to.as_ref(), actor(&caller, "web"))
                .await
        };
        results.push(match restore.await {
            Ok(meta) => json!({ "id": id, "ok": true, "file": meta }),
            Err(e) => {
                json!({ "id": id, "ok": false, "status": e.status(), "error": e.to_string() })
            }
        });
    }
    HttpResponse::Ok().json(&json!({ "results": results }))
}

#[derive(Deserialize)]
pub struct PurgeBody {
    #[serde(default)]
    ids: Vec<Uuid>,
    #[serde(default)]
    all: bool,
}

pub async fn trash_purge(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<PurgeBody>,
) -> HttpResponse {
    let (_, ws) = try_or!(workspace(&state, &req).await);
    let ids: Vec<Uuid> = if body.all {
        vfs!(files().db.trash_list(ws.org).await)
            .into_iter()
            .map(|i| i.id)
            .collect()
    } else {
        body.ids.clone()
    };
    let mut purged = 0;
    for id in ids {
        vfs!(files().purge(&ws, id).await);
        purged += 1;
    }
    HttpResponse::Ok().json(&json!({ "purged": purged }))
}

fn user(caller: &Caller) -> Result<Uuid, HttpResponse> {
    caller.user_id().ok_or_else(|| fail(Error::Unauthorized))
}

/// The live files among `paths`, as metadata, skipping any gone since.
async fn metas(ws: &Workspace, paths: Vec<String>, starred: &[String]) -> Vec<FileMeta> {
    let mut out = Vec::with_capacity(paths.len());
    for p in paths {
        let Ok(path) = VfsPath::parse(&p) else {
            continue;
        };
        if let Ok(mut meta) = ws.fs.stat(&path).await {
            crate::registry().annotate(&mut meta);
            meta.starred = starred.contains(&p);
            out.push(meta);
        }
    }
    out
}

pub async fn starred(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let user = try_or!(user(&caller));
    let paths = vfs!(files().db.starred_paths(ws.org, user).await);
    let entries = metas(&ws, paths.clone(), &paths).await;
    let entries = stilla_plugin_api::access::visible(&caller, ws.org, entries).await;
    HttpResponse::Ok().json(&json!({ "entries": entries }))
}

#[derive(Deserialize)]
pub struct StarBody {
    path: VfsPath,
    on: bool,
}

pub async fn star(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<StarBody>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let user = try_or!(user(&caller));
    vfs!(ws.fs.stat(&body.path).await);
    let file_id = vfs!(files().db.file_id(ws.org, &body.path).await);
    vfs!(files().db.star(ws.org, user, file_id, body.on).await);
    HttpResponse::Ok().json(&json!({ "path": body.path, "starred": body.on }))
}

pub async fn recent(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let user = try_or!(user(&caller));
    let paths = vfs!(files().db.recent_paths(ws.org, user, 50).await);
    let starred = files()
        .db
        .starred_paths(ws.org, user)
        .await
        .unwrap_or_default();
    let entries = metas(&ws, paths, &starred).await;
    let entries = stilla_plugin_api::access::visible(&caller, ws.org, entries).await;
    HttpResponse::Ok().json(&json!({ "entries": entries }))
}

#[derive(Deserialize)]
pub struct RecentBody {
    path: VfsPath,
}

pub async fn opened(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<RecentBody>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let user = try_or!(user(&caller));
    vfs!(ws.fs.stat(&body.path).await);
    let file_id = vfs!(files().db.file_id(ws.org, &body.path).await);
    vfs!(files().db.touch_recent(ws.org, user, file_id).await);
    HttpResponse::NoContent().build()
}

#[derive(Deserialize)]
pub struct PathQuery {
    #[serde(default)]
    path: String,
}

/// `GET /api/fs/id?path=`: a file's stable id (what `stilla://f/<id>`
/// links hold; it survives renames).
pub async fn file_id(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<PathQuery>,
) -> HttpResponse {
    let (_, ws) = try_or!(workspace(&state, &req).await);
    let path = vfs!(VfsPath::parse(&q.path));
    vfs!(ws.fs.stat(&path).await);
    let id = vfs!(files().db.file_id(ws.org, &path).await);
    HttpResponse::Ok().json(&json!({ "id": id, "path": path }))
}

#[derive(Deserialize)]
pub struct IdQuery {
    id: Uuid,
}

/// `GET /api/fs/resolve?id=`: where a file is now.
pub async fn resolve(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<IdQuery>,
) -> HttpResponse {
    let (_, ws) = try_or!(workspace(&state, &req).await);
    match vfs!(files().db.file_path(ws.org, q.id).await) {
        Some(path) if !path.starts_with('~') => {
            let Ok(path) = VfsPath::parse(&path) else {
                return fail(Error::NotFound(format!("file {}", q.id)));
            };
            let mut meta = vfs!(ws.fs.stat(&path).await);
            crate::registry().annotate(&mut meta);
            HttpResponse::Ok().json(&meta)
        }
        _ => fail(Error::NotFound(format!("file {}", q.id))),
    }
}

/// `GET /api/fs/backlinks?path=`: the files that link to this one.
pub async fn backlinks(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<PathQuery>,
) -> HttpResponse {
    let (_, ws) = try_or!(workspace(&state, &req).await);
    let path = vfs!(VfsPath::parse(&q.path));
    let Some(id) = vfs!(files().db.find_file(ws.org, &path).await) else {
        return HttpResponse::Ok().json(&json!({ "entries": [] }));
    };
    let paths = vfs!(files().db.backlinks(ws.org, id).await);
    let entries = metas(&ws, paths, &[]).await;
    HttpResponse::Ok().json(&json!({ "entries": entries }))
}

pub fn routes(cfg: &mut web::ServiceConfig<apiplant_server::Shared>) {
    cfg.route("/api/trash", web::get().to(trash_list))
        .route("/api/trash/restore", web::post().to(trash_restore))
        .route("/api/trash/purge", web::post().to(trash_purge))
        .route("/api/starred", web::get().to(starred))
        .route("/api/starred", web::post().to(star))
        .route("/api/recent", web::get().to(recent))
        .route("/api/recent", web::post().to(opened))
        .route("/api/fs/id", web::get().to(file_id))
        .route("/api/fs/resolve", web::get().to(resolve))
        .route("/api/fs/backlinks", web::get().to(backlinks))
        .route("/api/fs/diff", web::post().to(structural_diff));
}

#[derive(Deserialize)]
pub struct DiffBody {
    name: String,
    old: String,
    new: String,
}

/// `POST /api/fs/diff {name, old, new}`: what changed between two versions
/// of a file by its structure (cards, requirements, blocks), from the
/// plugin that owns its format; `{ changes: null }` when none does.
pub async fn structural_diff(
    state: State<AppState>,
    req: HttpRequest,
    body: ntex::util::Bytes,
) -> HttpResponse {
    let _ = try_or!(workspace(&state, &req).await);
    if body.len() > 16 * 1024 * 1024 {
        return fail(Error::TooLarge(
            "versions over 8 MB are compared by lines".into(),
        ));
    }
    let Ok(body) = serde_json::from_slice::<DiffBody>(&body) else {
        return fail(Error::BadRequest("expected { name, old, new }".into()));
    };
    let changes = crate::registry()
        .differ_for(&body.name)
        .and_then(|d| d.diff(body.old.as_bytes(), body.new.as_bytes()));
    HttpResponse::Ok().json(&json!({ "changes": changes }))
}
