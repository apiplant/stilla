//! Installed plugins and mount providers (doc 03, doc 02):
//!
//! - `GET  /api/admin/plugins` — built-in and installed plugins (instance admins)
//! - `POST /api/admin/plugins/install` — a `.tar.gz` body; loads at the next start
//! - `POST /api/admin/plugins/{id}/enable {on}` — at once
//! - `POST /api/admin/plugins/{id}/uninstall`
//! - `GET  /api/mounts/providers` — what "New mount…" offers (any member)

use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_core::Error;
use stilla_plugin_api::{AppState, Caller, State, mounts, native};

use crate::fs::{fail, workspace};

const MAX_ARCHIVE: usize = 512 << 20;

fn data_dir() -> &'static std::path::Path {
    &stilla_plugin_api::host().data_dir
}

async fn admin(state: &AppState, req: &HttpRequest) -> Result<Caller, HttpResponse> {
    let (caller, _) = workspace(state, req).await?;
    if !caller.global_admin {
        return Err(fail(Error::Forbidden(
            "only instance administrators manage plugins".into(),
        )));
    }
    Ok(caller)
}

async fn list(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    try_or!(admin(&state, &req).await);
    let builtin: Vec<_> = crate::registry()
        .plugins()
        .map(|p| json!({ "id": p.manifest.id, "name": p.manifest.name, "version": p.manifest.version }))
        .collect();
    let installed = native::installed(data_dir());
    let builtin: Vec<_> = builtin
        .into_iter()
        .filter(|b| {
            !installed
                .iter()
                .any(|i| Some(i.id.as_str()) == b["id"].as_str())
        })
        .collect();
    HttpResponse::Ok().json(&json!({
        "builtin": builtin,
        "installed": installed,
        "abi": native::ABI,
        "dir": native::plugins_dir(data_dir()),
    }))
}

async fn install(
    state: State<AppState>,
    req: HttpRequest,
    mut payload: web::types::Payload,
) -> HttpResponse {
    try_or!(admin(&state, &req).await);
    let mut body = Vec::new();
    while let Some(chunk) = payload.recv().await {
        let Ok(chunk) = chunk else {
            return fail(Error::BadRequest("the upload was interrupted".into()));
        };
        if body.len() + chunk.len() > MAX_ARCHIVE {
            return fail(Error::TooLarge("plugins are at most 512 MB".into()));
        }
        body.extend_from_slice(&chunk);
    }
    let dir = data_dir().to_path_buf();
    let t = match tokio::task::spawn_blocking(move || native::install_archive(&dir, &body)).await {
        Ok(r) => vfs!(r),
        Err(e) => return fail(Error::Io(std::io::Error::other(e.to_string()))),
    };
    tracing::info!(plugin = %t.id, version = %t.version, "plugin installed");
    HttpResponse::Created()
        .json(&json!({ "id": t.id, "name": t.name, "version": t.version, "restart": true }))
}

#[derive(Deserialize)]
struct EnableBody {
    on: bool,
}

async fn enable(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<EnableBody>,
) -> HttpResponse {
    try_or!(admin(&state, &req).await);
    let id = req.match_info().get("id").unwrap_or("").to_string();
    vfs!(native::set_enabled(data_dir(), &id, body.on));
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

async fn uninstall(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    try_or!(admin(&state, &req).await);
    let id = req.match_info().get("id").unwrap_or("").to_string();
    vfs!(native::uninstall(data_dir(), &id));
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

async fn providers(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    try_or!(workspace(&state, &req).await);
    let list: Vec<_> = mounts::providers().iter().map(|p| p.info()).collect();
    HttpResponse::Ok().json(&json!({ "providers": list }))
}

// --- the workspace's mount table (workspace admins) ----------------------------

async fn ws_admin(
    state: &AppState,
    req: &HttpRequest,
) -> Result<std::sync::Arc<stilla_plugin_api::Workspace>, HttpResponse> {
    let (caller, ws) = workspace(state, req).await?;
    if !stilla_plugin_api::access::Who::of(&caller, ws.org).admin {
        return Err(fail(Error::Forbidden(
            "only workspace admins change mounts".into(),
        )));
    }
    Ok(ws)
}

/// `GET /api/mounts`: the table, and the `.mount` files the index knows.
async fn get_mounts(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let ws = try_or!(ws_admin(&state, &req).await);
    let list = mounts::table(&ws).await;
    let rows = stilla_plugin_api::host()
        .files
        .db
        .query(
            "SELECT path FROM stilla_files WHERE organization_id = $1::uuid AND path LIKE '%.mount' AND deleted_at IS NULL ORDER BY path LIMIT 500",
            &[json!(ws.org)],
        )
        .await
        .unwrap_or_default();
    let files: Vec<_> = rows.iter().filter_map(|r| r["path"].as_str()).collect();
    HttpResponse::Ok().json(&json!({ "mounts": list, "files": files }))
}

#[derive(Deserialize)]
struct MountBody {
    path: String,
    provider: String,
    /// The provider's settings, as TOML (`feeds = ["…"]`).
    #[serde(default)]
    settings: String,
}

async fn add_mount(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<MountBody>,
) -> HttpResponse {
    let ws = try_or!(ws_admin(&state, &req).await);
    if mounts::provider(&body.provider).is_none() {
        return fail(Error::BadRequest(format!(
            "no mount provider {} (is its plugin installed?)",
            body.provider
        )));
    }
    let path = vfs!(stilla_core::VfsPath::parse(&body.path));
    if path.is_root() {
        return fail(Error::BadRequest("pick a folder for the mount".into()));
    }
    if vfs!(ws.fs.exists(&path).await) {
        return fail(Error::AlreadyExists(format!(
            "{path} is already a folder or file"
        )));
    }
    let settings: toml::Table = match toml::from_str(&body.settings) {
        Ok(t) => t,
        Err(e) => return fail(Error::BadRequest(format!("settings: {e}"))),
    };
    let mut list = mounts::table(&ws).await;
    list.retain(|m| m.path != path);
    list.push(mounts::TableMount {
        path: path.clone(),
        provider: body.provider.clone(),
        config: serde_json::to_value(settings).unwrap_or_default(),
    });
    list.sort_by(|a, b| a.path.as_str().cmp(b.path.as_str()));
    vfs!(mounts::save_table(&ws, &list).await);
    HttpResponse::Created().json(&json!({ "path": path }))
}

#[derive(Deserialize)]
struct PathQuery {
    path: String,
}

async fn remove_mount(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<PathQuery>,
) -> HttpResponse {
    let ws = try_or!(ws_admin(&state, &req).await);
    let mut list = mounts::table(&ws).await;
    let before = list.len();
    list.retain(|m| m.path.as_str() != q.path);
    if list.len() == before {
        return fail(Error::NotFound(format!("no mount at {}", q.path)));
    }
    vfs!(mounts::save_table(&ws, &list).await);
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

pub fn routes(cfg: &mut web::ServiceConfig<apiplant_server::Shared>) {
    cfg.route("/api/admin/plugins", web::get().to(list))
        .route("/api/admin/plugins/install", web::post().to(install))
        .route("/api/admin/plugins/{id}/enable", web::post().to(enable))
        .route(
            "/api/admin/plugins/{id}/uninstall",
            web::post().to(uninstall),
        )
        .route("/api/mounts/providers", web::get().to(providers))
        .route("/api/mounts", web::get().to(get_mounts))
        .route("/api/mounts", web::post().to(add_mount))
        .route("/api/mounts", web::delete().to(remove_mount));
}
