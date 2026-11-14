//! Accounts and quotas (M4.5), for the instance admin and for everyone:
//!
//! - `GET  /api/instance` → `{ settings, users }` (instance admins): whether
//!   anyone may sign up, the default quota, and each person's quota and use
//! - `POST /api/instance/settings {signup_open?, default_quota_bytes?}`
//! - `POST /api/instance/users/{user}/quota {quota_bytes}` (`null`: the default)
//! - `GET  /api/instance/signup` → `{ open }` (anyone: the sign-in page asks)
//! - `GET  /api/me/storage` → the caller's `{ quota_bytes, used_bytes }`
//!
//! A quota is in bytes, 0 for unlimited; it covers the live files of every
//! workspace the person owns (`stilla_platform::quota`).

use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_core::Error;
use stilla_plugin_api::{AppState, Caller, State};
use uuid::Uuid;

use crate::fs::fail;

fn quota() -> &'static stilla_platform::quota::Quota {
    &stilla_plugin_api::host().files.quota
}

async fn admin(state: &AppState, req: &HttpRequest) -> Result<Caller, HttpResponse> {
    let caller = Caller::resolve(state, req).await;
    if caller.principal.is_none() {
        return Err(fail(Error::Unauthorized));
    }
    if !caller.global_admin {
        return Err(fail(Error::Forbidden(
            "only instance administrators manage accounts".into(),
        )));
    }
    Ok(caller)
}

async fn overview(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    try_or!(admin(&state, &req).await);
    let users = vfs!(
        stilla_plugin_api::host()
            .files
            .db
            .query(
                "SELECT id::text AS user_id, email, \
                        coalesce(nullif(display_name, ''), split_part(email, '@', 1)) AS name, \
                        (extract(epoch from created_at) * 1000)::bigint AS created \
                 FROM apiplant_user ORDER BY created_at",
                &[],
            )
            .await
    );
    let mut out = Vec::with_capacity(users.len());
    for mut u in users {
        let Some(id) = u["user_id"].as_str().and_then(|s| s.parse::<Uuid>().ok()) else {
            continue;
        };
        let a = quota().account(id).await;
        u["quota_bytes"] = json!(a.quota_bytes);
        u["own_quota"] = json!(a.own);
        u["used_bytes"] = json!(a.used_bytes);
        u["workspaces"] = json!(a.workspaces.len());
        out.push(u);
    }
    HttpResponse::Ok().json(&json!({ "settings": quota().settings().await, "users": out }))
}

#[derive(Deserialize)]
struct SettingsBody {
    #[serde(default)]
    signup_open: Option<bool>,
    #[serde(default)]
    default_quota_bytes: Option<u64>,
}

async fn settings(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<SettingsBody>,
) -> HttpResponse {
    try_or!(admin(&state, &req).await);
    if let Some(open) = body.signup_open {
        vfs!(quota().set_setting("signup_open", json!(open)).await);
    }
    if let Some(q) = body.default_quota_bytes {
        vfs!(quota().set_setting("default_quota_bytes", json!(q)).await);
    }
    HttpResponse::Ok().json(&quota().settings().await)
}

#[derive(Deserialize)]
struct QuotaBody {
    quota_bytes: Option<u64>,
}

async fn user_quota(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<QuotaBody>,
) -> HttpResponse {
    try_or!(admin(&state, &req).await);
    let Some(user) = req
        .match_info()
        .get("user")
        .and_then(|u| u.parse::<Uuid>().ok())
    else {
        return fail(Error::BadRequest("bad user id".into()));
    };
    vfs!(quota().set_user_quota(user, body.quota_bytes).await);
    HttpResponse::Ok().json(&quota().account(user).await)
}

async fn signup(_: State<AppState>) -> HttpResponse {
    HttpResponse::Ok().json(&json!({ "open": quota().settings().await.signup_open }))
}

async fn my_storage(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let caller = Caller::resolve(&state, &req).await;
    let Some(user) = caller.user_id() else {
        return fail(Error::Unauthorized);
    };
    let a = quota().account(user).await;
    HttpResponse::Ok().json(&json!({ "quota_bytes": a.quota_bytes, "used_bytes": a.used_bytes }))
}

pub fn routes(cfg: &mut web::ServiceConfig<stilla_plugin_api::Shared>) {
    cfg.route("/api/instance", web::get().to(overview))
        .route("/api/instance/settings", web::post().to(settings))
        .route(
            "/api/instance/users/{user}/quota",
            web::post().to(user_quota),
        )
        .route("/api/instance/signup", web::get().to(signup))
        .route("/api/me/storage", web::get().to(my_storage));
}
