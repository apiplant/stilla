//! Workspaces, their members and who may see what (doc 12, doc 15):
//!
//! - `GET    /api/workspace/members` — everyone in the workspace, with their role
//! - `POST   /api/workspace/members {email, role}` — add an existing account (admins)
//! - `PATCH  /api/workspace/members/{user} {role}` — change a role (admins)
//! - `DELETE /api/workspace/members/{user}` — remove someone (admins), or leave
//! - `GET    /api/access?path=` — what the caller may do there
//! - `GET    /api/access/grants[?path=]` · `POST {path, subject, access}` ·
//!   `DELETE /api/access/grants/{id}` — path grants (admins)
//!
//! Roles: `admin` (everything, members and grants), `member` (read and
//! write), `viewer` (read), `guest` (only what a grant opens). A workspace
//! always keeps at least one admin.

use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_core::{Error, VfsPath};
use stilla_plugin_api::access::{self, Access, Who};
use stilla_plugin_api::{AppState, Caller, State, Workspace};
use uuid::Uuid;

use crate::fs::{fail, workspace};

pub const ROLES: &[&str] = &["admin", "member", "viewer", "guest"];

fn db() -> &'static stilla_plugin_api::StillaDb {
    &stilla_plugin_api::host().files.db
}

async fn admin_of(
    state: &AppState,
    req: &HttpRequest,
) -> Result<(Caller, std::sync::Arc<Workspace>), HttpResponse> {
    let (caller, ws) = workspace(state, req).await?;
    if !Who::of(&caller, ws.org).admin {
        return Err(fail(Error::Forbidden(
            "only workspace admins can do this".into(),
        )));
    }
    Ok((caller, ws))
}

async fn list_members(org: Uuid) -> stilla_core::Result<Vec<serde_json::Value>> {
    db().query(
        "SELECT u.id::text AS user_id, \
                coalesce(nullif(u.display_name, ''), split_part(u.email, '@', 1)) AS name, \
                u.email, u.avatar_url, coalesce(m.role, 'member') AS role \
         FROM apiplant_membership m JOIN apiplant_user u ON u.id = m.user_id \
         WHERE m.organization_id = $1::uuid ORDER BY name",
        &[json!(org)],
    )
    .await
}

async fn admins(org: Uuid) -> usize {
    db().query(
        "SELECT count(*)::int AS n FROM apiplant_membership WHERE organization_id = $1::uuid AND role = 'admin'",
        &[json!(org)],
    )
    .await
    .ok()
    .and_then(|r| r.first().and_then(|r| r["n"].as_i64()))
    .unwrap_or(0) as usize
}

async fn role_of(org: Uuid, user: Uuid) -> Option<String> {
    db().query(
        "SELECT coalesce(role, 'member') AS role FROM apiplant_membership WHERE organization_id = $1::uuid AND user_id = $2::uuid",
        &[json!(org), json!(user)],
    )
    .await
    .ok()?
    .first()
    .and_then(|r| r["role"].as_str().map(str::to_string))
}

async fn members(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let list = vfs!(list_members(ws.org).await);
    HttpResponse::Ok().json(&json!({
        "members": list,
        "roles": ROLES,
        "you": { "user_id": caller.user_id(), "admin": Who::of(&caller, ws.org).admin },
    }))
}

#[derive(Deserialize)]
struct AddBody {
    email: String,
    #[serde(default = "member")]
    role: String,
}

fn member() -> String {
    "member".into()
}

fn check_role(role: &str) -> Result<(), HttpResponse> {
    if ROLES.contains(&role) {
        Ok(())
    } else {
        Err(fail(Error::BadRequest(format!(
            "role is one of {}",
            ROLES.join(", ")
        ))))
    }
}

async fn add(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<AddBody>,
) -> HttpResponse {
    let (_, ws) = try_or!(admin_of(&state, &req).await);
    try_or!(check_role(&body.role));
    let users: Vec<serde_json::Value> = vfs!(
        db().query(
            "SELECT id::text AS id FROM apiplant_user WHERE lower(email) = lower($1)",
            &[json!(body.email.trim())],
        )
        .await
    );
    let Some(user) = users
        .first()
        .and_then(|r| r["id"].as_str())
        .and_then(|s| s.parse::<Uuid>().ok())
    else {
        return fail(Error::NotFound(format!(
            "no account with the email {}: ask them to sign up, then add them",
            body.email.trim()
        )));
    };
    if role_of(ws.org, user).await.is_some() {
        return fail(Error::AlreadyExists(format!(
            "{} is already a member",
            body.email.trim()
        )));
    }
    vfs!(
        db().execute(
            "INSERT INTO apiplant_membership (id, user_id, organization_id, role) VALUES ($1::uuid, $2::uuid, $3::uuid, $4)",
            &[json!(Uuid::new_v4()), json!(user), json!(ws.org), json!(body.role)],
        )
        .await
    );
    HttpResponse::Created().json(&json!({ "user_id": user, "role": body.role }))
}

fn user_param(req: &HttpRequest) -> Result<Uuid, HttpResponse> {
    req.match_info()
        .get("user")
        .and_then(|u| u.parse().ok())
        .ok_or_else(|| fail(Error::BadRequest("bad user id".into())))
}

#[derive(Deserialize)]
struct RoleBody {
    role: String,
}

async fn set_role(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<RoleBody>,
) -> HttpResponse {
    let (_, ws) = try_or!(admin_of(&state, &req).await);
    let user = try_or!(user_param(&req));
    try_or!(check_role(&body.role));
    let Some(old) = role_of(ws.org, user).await else {
        return fail(Error::NotFound("not a member".into()));
    };
    if old == "admin" && body.role != "admin" && admins(ws.org).await <= 1 {
        return fail(Error::BadRequest(
            "a workspace keeps at least one admin".into(),
        ));
    }
    vfs!(
        db().execute(
            "UPDATE apiplant_membership SET role = $3 WHERE organization_id = $1::uuid AND user_id = $2::uuid",
            &[json!(ws.org), json!(user), json!(body.role)],
        )
        .await
    );
    HttpResponse::Ok().json(&json!({ "user_id": user, "role": body.role }))
}

async fn remove(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let user = try_or!(user_param(&req));
    // Anyone may leave; only admins remove others.
    if caller.user_id() != Some(user) && !Who::of(&caller, ws.org).admin {
        return fail(Error::Forbidden("only workspace admins can do this".into()));
    }
    let Some(old) = role_of(ws.org, user).await else {
        return fail(Error::NotFound("not a member".into()));
    };
    if old == "admin" && admins(ws.org).await <= 1 {
        return fail(Error::BadRequest(
            "a workspace keeps at least one admin".into(),
        ));
    }
    vfs!(
        db().execute(
            "DELETE FROM apiplant_membership WHERE organization_id = $1::uuid AND user_id = $2::uuid",
            &[json!(ws.org), json!(user)],
        )
        .await
    );
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

#[derive(Deserialize)]
struct PathQuery {
    #[serde(default)]
    path: Option<String>,
}

async fn my_access(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<PathQuery>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let path = vfs!(VfsPath::parse(q.path.as_deref().unwrap_or("/")));
    let who = Who::of(&caller, ws.org);
    HttpResponse::Ok().json(&json!({
        "path": path,
        "access": access::access(&caller, ws.org, &path).await,
        "admin": who.admin,
    }))
}

async fn list_grants(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<PathQuery>,
) -> HttpResponse {
    let (_, ws) = try_or!(admin_of(&state, &req).await);
    let mut list = access::grants(ws.org).await;
    if let Some(p) = &q.path {
        list.retain(|g| &g.path == p);
    }
    list.sort_by(|a, b| a.path.cmp(&b.path).then(a.subject.cmp(&b.subject)));
    HttpResponse::Ok().json(&json!({ "grants": list }))
}

#[derive(Deserialize)]
struct GrantBody {
    path: VfsPath,
    subject: String,
    access: Access,
}

async fn add_grant(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<GrantBody>,
) -> HttpResponse {
    let (caller, ws) = try_or!(admin_of(&state, &req).await);
    let g = vfs!(
        access::set_grant(
            ws.org,
            caller.user_id(),
            &body.path,
            &body.subject,
            body.access
        )
        .await
    );
    HttpResponse::Created().json(&g)
}

async fn remove_grant(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = try_or!(admin_of(&state, &req).await);
    let Some(id) = req.match_info().get("id").and_then(|i| i.parse().ok()) else {
        return fail(Error::BadRequest("bad grant id".into()));
    };
    vfs!(access::remove_grant(ws.org, id).await);
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

pub fn routes(cfg: &mut web::ServiceConfig<apiplant_server::Shared>) {
    cfg.route("/api/workspace/members", web::get().to(members))
        .route("/api/workspace/members", web::post().to(add))
        .route("/api/workspace/members/{user}", web::patch().to(set_role))
        .route("/api/workspace/members/{user}", web::delete().to(remove))
        .route("/api/access", web::get().to(my_access))
        .route("/api/access/grants", web::get().to(list_grants))
        .route("/api/access/grants", web::post().to(add_grant))
        .route("/api/access/grants/{id}", web::delete().to(remove_grant));
}
