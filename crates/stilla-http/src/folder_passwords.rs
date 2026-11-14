use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_core::{Error, FileKind, VfsPath};
use stilla_plugin_api::{
    AppState, State,
    access::{self, Access, Who},
    folder_passwords, resolve_workspace,
};

use crate::fs::fail;

#[derive(Deserialize)]
struct Password {
    path: VfsPath,
    password: Option<String>,
}

async fn configure(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<Password>,
) -> HttpResponse {
    let (caller, ws) = try_or!(resolve_workspace(&state, &req).await);
    if !Who::of(&caller, ws.org).admin {
        return fail(Error::Forbidden(
            "Only workspace admins can manage folder passwords.".into(),
        ));
    }
    let _guard = stilla_plugin_api::lock_file(&ws, &VfsPath::root()).await;
    if body.path == VfsPath::root()
        || vfs!(folder_passwords::canonical(&ws, &body.path).await) != body.path
        || vfs!(ws.fs.stat(&body.path).await).kind != FileKind::Dir
    {
        return fail(Error::BadRequest(
            "Select a folder inside the workspace.".into(),
        ));
    }
    vfs!(folder_passwords::set(&ws, &body.path, body.password.clone()).await);
    HttpResponse::Ok().json(&json!({ "protected": body.password.is_some() }))
}

async fn unlock(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<Password>,
) -> HttpResponse {
    let (caller, ws) = try_or!(resolve_workspace(&state, &req).await);
    if access::acl(&caller, ws.org, &body.path).await < Access::Read {
        return fail(Error::NotFound(body.path.to_string()));
    }
    let Some(password) = body.password.clone() else {
        return fail(Error::BadRequest("Enter the folder password.".into()));
    };
    vfs!(folder_passwords::unlock(&caller, &ws, &body.path, password).await);
    HttpResponse::Ok().json(&json!({ "unlocked": true }))
}

pub fn routes(cfg: &mut web::ServiceConfig<stilla_plugin_api::Shared>) {
    cfg.route("/api/folder-password", web::put().to(configure));
    cfg.route("/api/folder-password/unlock", web::post().to(unlock));
}
