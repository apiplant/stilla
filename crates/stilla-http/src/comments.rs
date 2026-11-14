//! Comments and page chrome (doc 07).
//!
//! ```text
//! GET    /api/comments?path=      → {comments: [...]}
//! POST   /api/comments            {path, body, block_id?, quote?}
//! PATCH  /api/comments/{id}       {body?, resolved?}
//! DELETE /api/comments/{id}
//! GET    /api/fs/meta?path=       → {icon, cover}
//! POST   /api/fs/meta             {path, icon, cover}
//! GET    /api/members             → {members: [{id, name, email, avatar_url}]}
//! ```
//!
//! Comments and page icons/covers live in Stilla's tables, never in the file:
//! a co-edited save must not race them.

use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_core::{Error, VfsPath};
use stilla_plugin_api::{AppState, Caller, State, Workspace};
use uuid::Uuid;

use crate::fs::{fail, workspace};

const MAX_BODY: usize = 20_000;
const MAX_QUOTE: usize = 1_000;
const MAX_ICON: usize = 64;
const MAX_COVER: usize = 1_024;

#[derive(Deserialize)]
pub struct PathQuery {
    #[serde(default)]
    path: String,
}

async fn file_of(
    caller: &stilla_plugin_api::Caller,
    ws: &Workspace,
    raw: &str,
    need: stilla_plugin_api::access::Access,
) -> Result<(VfsPath, Uuid), HttpResponse> {
    let path = VfsPath::parse(raw).map_err(fail)?;
    crate::fs::allowed(caller, ws, &path, need).await?;
    ws.fs.stat(&path).await.map_err(fail)?;
    let db = &stilla_plugin_api::host().files.db;
    let id = db.file_id(ws.org, &path).await.map_err(fail)?;
    Ok((path, id))
}

fn too_long(what: &str, limit: usize) -> HttpResponse {
    fail(Error::BadRequest(format!(
        "{what} is over {limit} characters"
    )))
}

/// `GET /api/comments?path=`
pub async fn list(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<PathQuery>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let (_, file_id) = try_or!(
        file_of(
            &caller,
            &ws,
            &q.path,
            stilla_plugin_api::access::Access::Read
        )
        .await
    );
    let db = &stilla_plugin_api::host().files.db;
    let comments = vfs!(db.comments(ws.org, file_id).await);
    HttpResponse::Ok().json(&json!({ "comments": comments }))
}

#[derive(Deserialize)]
pub struct NewComment {
    path: String,
    body: String,
    #[serde(default)]
    block_id: Option<String>,
    #[serde(default)]
    quote: Option<String>,
}

/// `POST /api/comments {path, body, block_id?, quote?}`
pub async fn add(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<NewComment>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let Some(user) = caller.user_id() else {
        return fail(Error::Unauthorized);
    };
    let text = body.body.trim();
    if text.is_empty() {
        return fail(Error::BadRequest("a comment needs a body".into()));
    }
    if text.chars().count() > MAX_BODY {
        return too_long("comment", MAX_BODY);
    }
    let quote = body.quote.as_deref().unwrap_or("").trim();
    if quote.chars().count() > MAX_QUOTE {
        return too_long("quote", MAX_QUOTE);
    }
    let block_id = body
        .block_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.chars().count() <= 100);
    let (_, file_id) = try_or!(
        file_of(
            &caller,
            &ws,
            &body.path,
            stilla_plugin_api::access::Access::Read
        )
        .await
    );
    let db = &stilla_plugin_api::host().files.db;
    let author_name = vfs!(db.user_name(user).await);
    let comment = vfs!(
        db.comment_add(
            ws.org,
            file_id,
            Some(user),
            &author_name,
            block_id,
            quote,
            text,
        )
        .await
    );
    HttpResponse::Ok().json(&comment)
}

#[derive(Deserialize)]
pub struct PatchComment {
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    resolved: Option<bool>,
}

/// Whether the caller may edit or delete `author`.
fn may_change(caller: &Caller, author: Option<Uuid>) -> bool {
    (caller.user_id().is_some() && caller.user_id() == author)
        || caller.has_role("admin")
        || caller.global_admin
}

/// `PATCH /api/comments/{id} {body?, resolved?}`
pub async fn patch(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<PatchComment>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let Some(id) = req
        .match_info()
        .get("id")
        .and_then(|s| Uuid::parse_str(s).ok())
    else {
        return fail(Error::NotFound("comment".into()));
    };
    let db = &stilla_plugin_api::host().files.db;
    let Some(comment) = vfs!(db.comment(ws.org, id).await) else {
        return fail(Error::NotFound(format!("comment {id}")));
    };
    // Anyone may resolve a thread; changing the words is the author's.
    if body.body.is_some() && !may_change(&caller, comment.author_user_id) {
        return fail(Error::Forbidden("not your comment".into()));
    }
    let text = body.body.as_deref().map(str::trim);
    if text.is_some_and(str::is_empty) {
        return fail(Error::BadRequest("a comment needs a body".into()));
    }
    if text.is_some_and(|t| t.chars().count() > MAX_BODY) {
        return too_long("comment", MAX_BODY);
    }
    let comment = vfs!(db.comment_update(ws.org, id, text, body.resolved).await);
    HttpResponse::Ok().json(&comment)
}

/// `DELETE /api/comments/{id}`
pub async fn remove(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let Some(id) = req
        .match_info()
        .get("id")
        .and_then(|s| Uuid::parse_str(s).ok())
    else {
        return fail(Error::NotFound("comment".into()));
    };
    let db = &stilla_plugin_api::host().files.db;
    let Some(comment) = vfs!(db.comment(ws.org, id).await) else {
        return fail(Error::NotFound(format!("comment {id}")));
    };
    if !may_change(&caller, comment.author_user_id) {
        return fail(Error::Forbidden("not your comment".into()));
    }
    vfs!(db.comment_delete(ws.org, id).await);
    HttpResponse::NoContent().build()
}

/// `GET /api/fs/meta?path=`
pub async fn get_meta(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<PathQuery>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let (_, file_id) = try_or!(
        file_of(
            &caller,
            &ws,
            &q.path,
            stilla_plugin_api::access::Access::Read
        )
        .await
    );
    let db = &stilla_plugin_api::host().files.db;
    let meta = vfs!(db.file_meta(ws.org, file_id).await);
    HttpResponse::Ok().json(&meta)
}

#[derive(Deserialize)]
pub struct MetaBody {
    path: String,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    cover: Option<String>,
}

/// `POST /api/fs/meta {path, icon, cover}`: both fields are the new state;
/// `null` removes one.
pub async fn set_meta(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<MetaBody>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let (_, file_id) = try_or!(
        file_of(
            &caller,
            &ws,
            &body.path,
            stilla_plugin_api::access::Access::Write
        )
        .await
    );
    let icon = body
        .icon
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if icon.is_some_and(|i| i.chars().count() > MAX_ICON) {
        return too_long("icon", MAX_ICON);
    }
    let cover = body
        .cover
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if cover.is_some_and(|c| c.chars().count() > MAX_COVER) {
        return too_long("cover", MAX_COVER);
    }
    let db = &stilla_plugin_api::host().files.db;
    let meta = vfs!(db.set_file_meta(ws.org, file_id, icon, cover).await);
    HttpResponse::Ok().json(&meta)
}

/// `GET /api/members`: who is in the workspace, for `@` mentions.
pub async fn members(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = try_or!(workspace(&state, &req).await);
    let db = &stilla_plugin_api::host().files.db;
    let rows = vfs!(
        db.query(
            "SELECT u.id::text AS id, \
                    coalesce(nullif(u.display_name, ''), split_part(u.email, '@', 1)) AS name, \
                    u.email, u.avatar_url \
             FROM apiplant_membership m JOIN apiplant_user u ON u.id = m.user_id \
             WHERE m.organization_id = $1::uuid \
             ORDER BY name",
            &[json!(ws.org)],
        )
        .await
    );
    HttpResponse::Ok().json(&json!({ "members": rows }))
}

pub fn routes(cfg: &mut web::ServiceConfig<apiplant_server::Shared>) {
    cfg.route("/api/comments", web::get().to(list))
        .route("/api/comments", web::post().to(add))
        .route("/api/comments/{id}", web::patch().to(patch))
        .route("/api/comments/{id}", web::delete().to(remove))
        .route("/api/fs/meta", web::get().to(get_meta))
        .route("/api/fs/meta", web::post().to(set_meta))
        .route("/api/members", web::get().to(members));
}
