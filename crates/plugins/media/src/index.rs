//! Every library's index in the database (`p_media_items`, doc 19), so
//! items can be searched and filtered across libraries, and favourites
//! (`p_media_favourites`, per person). The JSON index next to the cache stays
//! what one library's UI reads; this one is rewritten from it after a scan.
//!
//! Routes (under `/p/media`):
//!
//! - `GET  /favourites?path=` → `{ items }`: the caller's favourites there
//! - `POST /favourite {path, item, on}`
//! - `GET  /search?q=[&kind=]` → items across every library the caller may
//!   read: title, artist, camera, place in the year (`2024`, `2024-07`)

use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_plugin_api::access::{self, Access};
use stilla_plugin_api::{
    AppState, Error, State, VfsPath, error_response, host, path_param, query_param,
    request_workspace,
};
use uuid::Uuid;

use crate::scan::Library;

fn db() -> &'static stilla_plugin_api::StillaDb {
    &host().files.db
}

/// Replace a library's rows with what the scan found (in batches, each one
/// statement).
pub async fn sync(org: Uuid, lib: &Library) -> stilla_plugin_api::Result<()> {
    db().execute(
        "DELETE FROM p_media_items WHERE org = $1::uuid AND library = $2",
        &[json!(org), json!(lib.path)],
    )
    .await?;
    for chunk in lib.items.chunks(500) {
        let rows: Vec<serde_json::Value> = chunk
            .iter()
            .map(|it| {
                let gps = it.photo.as_ref().and_then(|p| p.gps);
                let taken = it
                    .photo
                    .as_ref()
                    .and_then(|p| p.taken.clone())
                    .or_else(|| it.date.clone());
                json!({
                    "id": it.id,
                    "kind": it.kind,
                    "title": it.title,
                    "parent": it.parent,
                    "file": it.file,
                    "taken": taken,
                    "year": it.year,
                    "lat": gps.map(|g| g[0]),
                    "lon": gps.map(|g| g[1]),
                    "data": it,
                })
            })
            .collect();
        db().execute(
            "INSERT INTO p_media_items (org, library, id, kind, title, parent, file, taken, year, lat, lon, data) \
             SELECT $1::uuid, $2, r.id, r.kind, r.title, r.parent, r.file, r.taken, r.year, r.lat, r.lon, r.data \
             FROM jsonb_to_recordset($3::jsonb) AS r(id text, kind text, title text, parent text, file text, \
                  taken text, year integer, lat double precision, lon double precision, data jsonb) \
             ON CONFLICT (org, library, id) DO NOTHING",
            &[json!(org), json!(lib.path), json!(rows)],
        )
        .await?;
    }
    Ok(())
}

/// A library stops being one: its rows go (favourites stay, in case it
/// comes back).
pub async fn forget(org: Uuid, library: &str) {
    if let Err(e) = db()
        .execute(
            "DELETE FROM p_media_items WHERE org = $1::uuid AND library = $2",
            &[json!(org), json!(library)],
        )
        .await
    {
        tracing::warn!(error = %e, "could not forget a library's index");
    }
}

async fn favourites(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = match request_workspace(&state, &req).await {
        Ok(f) => f,
        Err(r) => return r,
    };
    let Some(user) = caller.user_id() else {
        return HttpResponse::Ok().json(&json!({ "items": [] }));
    };
    let path = match path_param(&req) {
        Ok(p) => p,
        Err(e) => return error_response(e),
    };
    match db()
        .query(
            "SELECT item FROM p_media_favourites WHERE org = $1::uuid AND user_id = $2::uuid AND library = $3 ORDER BY created_at DESC",
            &[json!(ws.org), json!(user), json!(path.as_str())],
        )
        .await
    {
        Ok(rows) => HttpResponse::Ok().json(&json!({
            "items": rows.iter().filter_map(|r| r["item"].as_str()).collect::<Vec<_>>(),
        })),
        Err(e) => error_response(e),
    }
}

#[derive(Deserialize)]
struct FavouriteBody {
    path: String,
    item: String,
    on: bool,
}

async fn favourite(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<FavouriteBody>,
) -> HttpResponse {
    let (caller, ws) = match request_workspace(&state, &req).await {
        Ok(f) => f,
        Err(r) => return r,
    };
    let Some(user) = caller.user_id() else {
        return error_response(Error::Unauthorized);
    };
    let path = match VfsPath::parse(&body.path) {
        Ok(p) => p,
        Err(e) => return error_response(e),
    };
    if access::access(&caller, ws.org, &path).await < Access::Read {
        return error_response(Error::NotFound("no such library".into()));
    }
    if body.item.is_empty() || body.item.len() > 64 {
        return error_response(Error::BadRequest("bad item".into()));
    }
    let r = if body.on {
        db().execute(
            "INSERT INTO p_media_favourites (org, user_id, library, item) VALUES ($1::uuid, $2::uuid, $3, $4) ON CONFLICT DO NOTHING",
            &[json!(ws.org), json!(user), json!(path.as_str()), json!(body.item)],
        )
        .await
    } else {
        db().execute(
            "DELETE FROM p_media_favourites WHERE org = $1::uuid AND user_id = $2::uuid AND library = $3 AND item = $4",
            &[json!(ws.org), json!(user), json!(path.as_str()), json!(body.item)],
        )
        .await
    };
    match r {
        Ok(_) => HttpResponse::Ok().json(&json!({ "on": body.on })),
        Err(e) => error_response(e),
    }
}

/// `%` and `_` taken literally in a LIKE pattern.
fn like(q: &str) -> String {
    let mut s = String::from("%");
    for c in q.chars() {
        if matches!(c, '%' | '_' | '\\') {
            s.push('\\');
        }
        s.push(c);
    }
    s.push('%');
    s
}

async fn search(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = match request_workspace(&state, &req).await {
        Ok(f) => f,
        Err(r) => return r,
    };
    let q = query_param(&req, "q").unwrap_or_default();
    let q = q.trim();
    if q.is_empty() {
        return HttpResponse::Ok().json(&json!({ "items": [] }));
    }
    let kind = query_param(&req, "kind").unwrap_or_default();
    let rows = match db()
        .query(
            "SELECT library, data FROM p_media_items \
             WHERE org = $1::uuid AND ($3 = '' OR kind = $3) \
               AND kind NOT IN ('season') \
               AND (title ILIKE $2 OR data->>'artist' ILIKE $2 OR data->'photo'->>'camera' ILIKE $2 \
                    OR taken LIKE $4 OR data->>'genres' ILIKE $2) \
             ORDER BY taken DESC NULLS LAST, title LIMIT 400",
            &[json!(ws.org), json!(like(q)), json!(kind), json!(format!("{}%", q.replace(['%', '_'], "")))],
        )
        .await
    {
        Ok(r) => r,
        Err(e) => return error_response(e),
    };
    // Only libraries the caller may read.
    let mut allowed: std::collections::HashMap<String, bool> = Default::default();
    let mut out = Vec::new();
    for r in rows {
        let Some(lib) = r["library"].as_str() else {
            continue;
        };
        if !allowed.contains_key(lib) {
            let ok = match VfsPath::parse(lib) {
                Ok(p) => access::access(&caller, ws.org, &p).await >= Access::Read,
                Err(_) => false,
            };
            allowed.insert(lib.to_string(), ok);
        }
        if allowed[lib] {
            let mut d = r["data"].clone();
            d["library"] = json!(lib);
            out.push(d);
            if out.len() >= 200 {
                break;
            }
        }
    }
    HttpResponse::Ok().json(&json!({ "items": out }))
}

pub fn routes(cfg: &mut web::ServiceConfig<stilla_plugin_api::Shared>) {
    cfg.route("/favourites", web::get().to(favourites));
    cfg.route("/favourite", web::post().to(favourite));
    cfg.route("/search", web::get().to(search));
}

#[cfg(test)]
mod tests {
    #[test]
    fn like_patterns_are_literal() {
        assert_eq!(super::like("50%_off"), "%50\\%\\_off%");
    }
}
