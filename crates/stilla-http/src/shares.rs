//! Share links (doc 12): a file or folder that anyone with the link can
//! open — read-only — optionally behind a password and until a date.
//!
//! Signed in (a link is made by someone who may change the path):
//! - `POST   /api/shares {path, days?, password?}` → `{token, url}`
//! - `GET    /api/shares?path=` — the links to a path (or all, for admins)
//! - `DELETE /api/shares/{token}`
//!
//! Anyone with the token:
//! - `GET  /api/s/{token}` — what it is; `{locked: true}` until unlocked
//! - `POST /api/s/{token}/unlock {password}` → `{key}` (12 hours)
//! - `GET  /api/s/{token}/list?path=&k=` — a folder inside a shared folder
//! - `GET  /api/s/{token}/raw?path=&k=&download=` — a file, with ranges
//!
//! `path` is relative to what was shared. The page is `/s/{token}`.

use std::sync::LazyLock;

use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_core::{Error, FileKind, VfsPath};
use stilla_plugin_api::access::{self, Access, Who};
use stilla_plugin_api::{AppState, State, Workspace};
use uuid::Uuid;

use crate::fs::{fail, workspace};

fn db() -> &'static stilla_plugin_api::StillaDb {
    &stilla_plugin_api::host().files.db
}

/// Signs unlock keys; new keys at each start (unlocks last until then at most).
static SECRET: LazyLock<[u8; 32]> = LazyLock::new(|| {
    let mut k = [0u8; 32];
    k[..16].copy_from_slice(Uuid::new_v4().as_bytes());
    k[16..].copy_from_slice(Uuid::new_v4().as_bytes());
    k
});
const UNLOCK_SECS: i64 = 12 * 3600;

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn key_for(token: &str, until: i64) -> String {
    let mac = blake3::keyed_hash(&SECRET, format!("{token}|{until}").as_bytes());
    format!("{until}.{}", &mac.to_hex()[..32])
}

fn key_ok(token: &str, key: &str) -> bool {
    let Some((until, _)) = key.split_once('.') else {
        return false;
    };
    let Ok(until) = until.parse::<i64>() else {
        return false;
    };
    until > now() && key_for(token, until) == key
}

fn hash_password(p: &str) -> Result<String, Error> {
    use argon2::password_hash::{PasswordHasher, SaltString, rand_core::OsRng};
    let salt = SaltString::generate(&mut OsRng);
    argon2::Argon2::default()
        .hash_password(p.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| Error::BadRequest(format!("password: {e}")))
}

fn password_ok(p: &str, hash: &str) -> bool {
    use argon2::password_hash::{PasswordHash, PasswordVerifier};
    PasswordHash::new(hash)
        .map(|h| {
            argon2::Argon2::default()
                .verify_password(p.as_bytes(), &h)
                .is_ok()
        })
        .unwrap_or(false)
}

#[derive(Debug, Clone)]
struct Link {
    token: String,
    org: Uuid,
    path: VfsPath,
    expires_at: Option<String>,
    password_hash: Option<String>,
    /// Guests may change what was shared (`edit` links).
    edit: bool,
}

async fn find(token: &str) -> Result<Link, Error> {
    if token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::NotFound("link".into()));
    }
    let rows = db()
        .query(
            "SELECT token, org::text AS org, path, expires_at::text AS expires_at, password_hash, mode, \
                    (expires_at IS NOT NULL AND expires_at < now()) AS expired \
             FROM stilla_share_link WHERE token = $1",
            &[json!(token)],
        )
        .await?;
    let r = rows.first().ok_or_else(|| Error::NotFound("link".into()))?;
    if r["expired"].as_bool() == Some(true) {
        return Err(Error::NotFound("this link has expired".into()));
    }
    Ok(Link {
        token: token.to_string(),
        org: r["org"]
            .as_str()
            .and_then(|o| o.parse().ok())
            .ok_or_else(|| Error::NotFound("link".into()))?,
        path: VfsPath::parse(r["path"].as_str().unwrap_or("/"))?,
        expires_at: r["expires_at"].as_str().map(str::to_string),
        password_hash: r["password_hash"]
            .as_str()
            .filter(|h| !h.is_empty())
            .map(str::to_string),
        edit: r["mode"].as_str() == Some("edit"),
    })
}

async fn ws_of(link: &Link) -> Result<std::sync::Arc<Workspace>, Error> {
    stilla_plugin_api::host()
        .workspaces
        .get_known(link.org)
        .await
}

/// The workspace path for `rel` inside what was shared.
fn inside(link: &Link, rel: &str) -> Result<VfsPath, Error> {
    let rel = rel.trim_matches('/');
    if rel.is_empty() {
        return Ok(link.path.clone());
    }
    // Anything that does not name a path inside is simply not there.
    let full = VfsPath::parse(&format!(
        "{}/{rel}",
        link.path.as_str().trim_end_matches('/')
    ))
    .map_err(|_| Error::NotFound(rel.to_string()))?;
    if !full.starts_with(&link.path) {
        return Err(Error::NotFound(rel.to_string()));
    }
    Ok(full)
}

fn rel_of(link: &Link, path: &VfsPath) -> String {
    path.as_str()
        .strip_prefix(link.path.as_str().trim_end_matches('/'))
        .unwrap_or("")
        .trim_start_matches('/')
        .to_string()
}

fn query(req: &HttpRequest, name: &str) -> Option<String> {
    stilla_plugin_api::query_param(req, name)
}

/// The link, if it is open to this request (no password, or a good key).
async fn open_link(req: &HttpRequest) -> Result<Link, HttpResponse> {
    let token = req.match_info().get("token").unwrap_or("").to_string();
    let link = find(&token).await.map_err(fail)?;
    if link.password_hash.is_some() {
        let key = req
            .headers()
            .get("x-share-key")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
            .or_else(|| query(req, "k"))
            .unwrap_or_default();
        if !key_ok(&link.token, &key) {
            return Err(fail(Error::Unauthorized));
        }
    }
    let check = stilla_plugin_api::folder_passwords::Check::load(link.org, None)
        .await
        .map_err(fail)?;
    check.require(&link.path).await.map_err(fail)?;
    Ok(link)
}

// --- signed in -----------------------------------------------------------------

#[derive(Deserialize)]
struct NewBody {
    path: VfsPath,
    /// Days until it stops working; none for no end.
    #[serde(default)]
    days: Option<u32>,
    #[serde(default)]
    password: Option<String>,
    /// `read` (default) or `edit`: guests change documents and add files.
    #[serde(default)]
    mode: Option<String>,
}

async fn create(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<NewBody>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    // Sharing is for those who may change it (not viewers).
    vfs!(access::require(&caller, ws.org, &body.path, Access::Write).await);
    vfs!(ws.fs.stat(&body.path).await);
    let mode = match body.mode.as_deref().unwrap_or("read") {
        m @ ("read" | "edit") => m,
        _ => return fail(Error::BadRequest("mode is read or edit".into())),
    };
    let token = Uuid::new_v4().simple().to_string();
    let hash = match body
        .password
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        Some(p) if p.len() < 4 => {
            return fail(Error::BadRequest(
                "a password needs at least 4 characters".into(),
            ));
        }
        Some(p) => Some(vfs!(hash_password(p))),
        None => None,
    };
    let days = body.days.filter(|d| *d > 0).map(|d| d.min(3650) as i64);
    vfs!(
        db().execute(
            "INSERT INTO stilla_share_link (token, org, path, created_by, expires_at, password_hash, mode) \
             VALUES ($1, $2::uuid, $3, $4::uuid, CASE WHEN $5::bigint IS NULL THEN NULL ELSE now() + make_interval(days => $5::int) END, $6, $7)",
            &[json!(token), json!(ws.org), json!(body.path.as_str()), json!(caller.user_id()), json!(days), json!(hash), json!(mode)],
        )
        .await
    );
    HttpResponse::Created().json(&json!({ "token": token, "url": format!("/s/{token}") }))
}

#[derive(Deserialize)]
struct ListQuery {
    path: Option<String>,
}

async fn list(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<ListQuery>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let admin = Who::of(&caller, ws.org).admin;
    let rows = vfs!(
        db().query(
            "SELECT s.token, s.path, s.created_at::text AS created_at, s.expires_at::text AS expires_at, \
                    (s.password_hash IS NOT NULL) AS password, s.mode, s.downloads, s.created_by::text AS created_by, \
                    coalesce(nullif(u.display_name, ''), split_part(u.email, '@', 1)) AS by_name \
             FROM stilla_share_link s LEFT JOIN apiplant_user u ON u.id = s.created_by \
             WHERE s.org = $1::uuid AND ($2::text IS NULL OR s.path = $2) \
               AND ($3::boolean OR s.created_by = $4::uuid) ORDER BY s.created_at DESC",
            &[json!(ws.org), json!(q.path), json!(admin), json!(caller.user_id())],
        )
        .await
    );
    HttpResponse::Ok().json(&json!({ "links": rows }))
}

async fn remove(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let token = req.match_info().get("token").unwrap_or("").to_string();
    let admin = Who::of(&caller, ws.org).admin;
    let n = vfs!(
        db().query(
            "DELETE FROM stilla_share_link WHERE token = $1 AND org = $2::uuid AND ($3::boolean OR created_by = $4::uuid) RETURNING token",
            &[json!(token), json!(ws.org), json!(admin), json!(caller.user_id())],
        )
        .await
    );
    if n.is_empty() {
        return fail(Error::NotFound("link".into()));
    }
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

// --- anyone with the link ---------------------------------------------------------

async fn describe(req: HttpRequest) -> HttpResponse {
    let token = req.match_info().get("token").unwrap_or("").to_string();
    let link = vfs!(find(&token).await);
    let ws = vfs!(ws_of(&link).await);
    let mut meta = vfs!(ws.fs.stat(&link.path).await);
    crate::registry().annotate(&mut meta);
    let locked = link.password_hash.is_some() && {
        let key = req
            .headers()
            .get("x-share-key")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        !key_ok(&link.token, key)
    };
    HttpResponse::Ok()
        .header("cache-control", "no-store")
        .header("x-robots-tag", "noindex")
        .json(&json!({
            "name": meta.name,
            "kind": meta.kind,
            "mime": meta.mime,
            "size": meta.size,
            "mtime": meta.mtime,
            "expires_at": link.expires_at,
            "locked": locked,
            "mode": if link.edit { "edit" } else { "read" },
            // The apps that open it (an edit link opens documents in their editor).
            "handlers": meta.handlers,
        }))
}

#[derive(Deserialize)]
struct UnlockBody {
    password: String,
}

async fn unlock(req: HttpRequest, body: web::types::Json<UnlockBody>) -> HttpResponse {
    let token = req.match_info().get("token").unwrap_or("").to_string();
    let link = vfs!(find(&token).await);
    let Some(hash) = &link.password_hash else {
        return HttpResponse::Ok().json(&json!({ "key": "" }));
    };
    // A slow answer to a wrong guess.
    let (p, h) = (body.password.clone(), hash.clone());
    let good = tokio::task::spawn_blocking(move || password_ok(&p, &h))
        .await
        .unwrap_or(false);
    if !good {
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        return fail(Error::Forbidden("wrong password".into()));
    }
    HttpResponse::Ok().json(&json!({ "key": key_for(&link.token, now() + UNLOCK_SECS) }))
}

async fn public_list(req: HttpRequest) -> HttpResponse {
    let link = try_or!(open_link(&req).await);
    let ws = vfs!(ws_of(&link).await);
    let dir = vfs!(inside(&link, &query(&req, "path").unwrap_or_default()));
    let check = vfs!(stilla_plugin_api::folder_passwords::Check::load(link.org, None).await);
    vfs!(check.require(&dir).await);
    let listing = vfs!(
        ws.fs
            .list(
                &dir,
                &stilla_vfs::ListOpts {
                    cursor: None,
                    limit: 5000,
                    hidden: false
                }
            )
            .await
    );
    let mut entries = Vec::new();
    for entry in &listing.entries {
        if check.require(&entry.path).await.is_err() {
            continue;
        }
        entries.push(json!({
            "name": entry.name,
            "path": rel_of(&link, &entry.path),
            "kind": entry.kind,
            "mime": entry.mime,
            "size": entry.size,
            "mtime": entry.mtime,
        }));
    }
    HttpResponse::Ok()
        .header("cache-control", "no-store")
        .json(&json!({ "path": rel_of(&link, &dir), "entries": entries }))
}

async fn public_raw(req: HttpRequest) -> HttpResponse {
    let link = try_or!(open_link(&req).await);
    let ws = vfs!(ws_of(&link).await);
    let path = vfs!(inside(&link, &query(&req, "path").unwrap_or_default()));
    let check = vfs!(stilla_plugin_api::folder_passwords::Check::load(link.org, None).await);
    vfs!(check.require(&path).await);
    let meta = vfs!(ws.fs.stat(&path).await);
    if meta.kind != FileKind::File {
        return fail(Error::BadRequest("a folder".into()));
    }
    let download = query(&req, "download").is_some_and(|d| d == "1" || d == "true");
    if download && req.headers().get("range").is_none() {
        let _ = db()
            .execute(
                "UPDATE stilla_share_link SET downloads = downloads + 1 WHERE token = $1",
                &[json!(link.token)],
            )
            .await;
    }
    let mut res = crate::fs::send_file(&req, &ws, &path, download).await;
    res.headers_mut().insert(
        ntex::http::header::HeaderName::from_static("x-robots-tag"),
        ntex::http::header::HeaderValue::from_static("noindex"),
    );
    res
}

/// `GET /api/s/{token}/stat?path=`: one entry, as the editors' `stat` wants it.
async fn public_stat(req: HttpRequest) -> HttpResponse {
    let link = try_or!(open_link(&req).await);
    let ws = vfs!(ws_of(&link).await);
    let path = vfs!(inside(&link, &query(&req, "path").unwrap_or_default()));
    let check = vfs!(stilla_plugin_api::folder_passwords::Check::load(link.org, None).await);
    vfs!(check.require(&path).await);
    let mut meta = vfs!(ws.fs.stat(&path).await);
    crate::registry().annotate(&mut meta);
    let rel = rel_of(&link, &path);
    meta.path = vfs!(VfsPath::parse(&format!(
        "/{}",
        if rel.is_empty() {
            meta.name.clone()
        } else {
            rel
        }
    )));
    HttpResponse::Ok()
        .header("cache-control", "no-store")
        .json(&meta)
}

/// `GET /api/s/{token}/id?path=`: a document's id, to join its live session.
async fn public_id(req: HttpRequest) -> HttpResponse {
    let link = try_or!(open_link(&req).await);
    let path = vfs!(inside(&link, &query(&req, "path").unwrap_or_default()));
    let check = vfs!(stilla_plugin_api::folder_passwords::Check::load(link.org, None).await);
    vfs!(check.require(&path).await);
    let id = vfs!(db().file_id(link.org, &path).await);
    HttpResponse::Ok().json(&json!({ "id": id }))
}

/// `PUT /api/s/{token}/raw?path=` (edit links): save a file, or add one in a
/// shared folder. `If-Match` makes it conditional, as in the file API.
async fn public_put(req: HttpRequest, mut payload: web::types::Payload) -> HttpResponse {
    let link = try_or!(open_link(&req).await);
    if !link.edit {
        return fail(Error::Forbidden("this link only lets you look".into()));
    }
    let ws = vfs!(ws_of(&link).await);
    let path = vfs!(inside(&link, &query(&req, "path").unwrap_or_default()));
    let check = vfs!(stilla_plugin_api::folder_passwords::Check::load(link.org, None).await);
    vfs!(check.require(&path).await);
    let limit = crate::max_upload_bytes().unwrap_or(512 << 20);
    let mut body = Vec::new();
    while let Some(chunk) = payload.recv().await {
        let Ok(chunk) = chunk else {
            return fail(Error::BadRequest("the upload was interrupted".into()));
        };
        if (body.len() + chunk.len()) as u64 > limit {
            return fail(Error::TooLarge(format!("the limit is {limit} bytes")));
        }
        body.extend_from_slice(&chunk);
    }
    let if_match = req
        .headers()
        .get("if-match")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let mut meta = vfs!(
        crate::fs::files()
            .write_all(
                &ws,
                &path,
                &body,
                stilla_vfs::WriteOpts {
                    if_match,
                    ..Default::default()
                },
                stilla_platform::Actor {
                    user: None,
                    source: "share link"
                },
            )
            .await
    );
    let rel = rel_of(&link, &path);
    meta.path = vfs!(VfsPath::parse(&format!(
        "/{}",
        if rel.is_empty() {
            meta.name.clone()
        } else {
            rel
        }
    )));
    HttpResponse::Ok().json(&meta)
}

/// `GET /api/s/{token}/collab/{file_id}`: a document's live session, for a
/// guest — read-only unless it is an edit link.
async fn public_collab(req: HttpRequest) -> HttpResponse {
    let link = try_or!(open_link(&req).await);
    let ws = vfs!(ws_of(&link).await);
    let Some(file_id) = req
        .match_info()
        .get("file_id")
        .and_then(|f| f.parse::<Uuid>().ok())
    else {
        return fail(Error::NotFound("document".into()));
    };
    let Some(path) =
        vfs!(db().file_path(link.org, file_id).await).and_then(|p| VfsPath::parse(&p).ok())
    else {
        return fail(Error::NotFound("document".into()));
    };
    let check = vfs!(stilla_plugin_api::folder_passwords::Check::load(link.org, None).await);
    vfs!(check.require(&path).await);
    if !path.starts_with(&link.path) {
        return fail(Error::NotFound("document".into()));
    }
    stilla_collab::ws::join(&req, ws, file_id, !link.edit, None).await
}

pub fn routes(cfg: &mut web::ServiceConfig<apiplant_server::Shared>) {
    cfg.route("/api/shares", web::post().to(create))
        .route("/api/shares", web::get().to(list))
        .route("/api/shares/{token}", web::delete().to(remove))
        .route("/api/s/{token}", web::get().to(describe))
        .route("/api/s/{token}/unlock", web::post().to(unlock))
        .route("/api/s/{token}/list", web::get().to(public_list))
        .route("/api/s/{token}/raw", web::get().to(public_raw))
        .route("/api/s/{token}/raw", web::head().to(public_raw))
        .route("/api/s/{token}/raw", web::put().to(public_put))
        .route("/api/s/{token}/stat", web::get().to(public_stat))
        .route("/api/s/{token}/id", web::get().to(public_id))
        .route(
            "/api/s/{token}/collab/{file_id}",
            web::get().to(public_collab),
        );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlock_keys() {
        let k = key_for("abc", now() + 60);
        assert!(key_ok("abc", &k));
        assert!(!key_ok("abd", &k), "another link");
        assert!(!key_ok("abc", &key_for("abc", now() - 1)), "expired");
        assert!(!key_ok("abc", "9999999999.00"), "forged");
    }

    #[test]
    fn passwords() {
        let h = hash_password("open sesame").unwrap();
        assert!(password_ok("open sesame", &h));
        assert!(!password_ok("open sesame!", &h));
    }

    #[test]
    fn paths_stay_inside() {
        let link = Link {
            token: "t".into(),
            org: Uuid::nil(),
            path: VfsPath::parse("/Shared").unwrap(),
            expires_at: None,
            password_hash: None,
            edit: false,
        };
        assert_eq!(
            inside(&link, "a/b.txt").unwrap().as_str(),
            "/Shared/a/b.txt"
        );
        assert!(
            inside(&link, "../Secret/x").is_err()
                || !inside(&link, "../Secret/x")
                    .unwrap()
                    .as_str()
                    .starts_with("/Secret")
        );
        assert_eq!(rel_of(&link, &VfsPath::parse("/Shared/a").unwrap()), "a");
    }
}
