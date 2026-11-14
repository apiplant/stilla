//! Media collections (doc 19): hand-picked sets of items across the media
//! directories of a workspace. What a collection is for follows from what
//! it holds:
//!
//! - `playlist`: songs, clips and episodes from one gallery, in order
//!   (play all, shuffle);
//! - `collection`: films and shows, a shelf like "Christmas films";
//! - `album`: photos and videos.
//!
//! Items are references (library path + item id), never copies, so one item
//! can be in many collections and a file moved out of a library simply
//! drops out. A playlist belongs to one gallery path; other collection kinds
//! may span libraries. A collection belongs to whoever made it; `shared` ones are
//! seen by everyone in the workspace. The owner and workspace admins change
//! it. Items in libraries the viewer may not read are left out.
//!
//! Routes (under `/p/media`):
//!
//! - `GET  /collections[?library=]` → `{ collections }` (playlists scoped to
//!   that gallery, with `has` per collection)
//! - `POST /collections {name, kind, gallery?, shared?}` → the new collection
//! - `GET  /collection?id=&library=` → `{ collection, items }`, items resolved
//! - `POST /collection/update {id, name?, shared?}` · `POST /collection/delete {id}`
//! - `POST /collection/add {id, items: [{library, item}]}` (appended, once each)
//! - `POST /collection/remove {id, items: [{library, item}]}`
//! - `POST /collection/order {id, items: [{library, item}]}` (the new order)

use std::collections::HashMap;

use ntex::web::{self, HttpRequest, HttpResponse};
use serde::{Deserialize, Serialize};
use serde_json::json;
use stilla_plugin_api::access::{self, Access, Who};
use stilla_plugin_api::{
    AppState, Caller, Error, State, VfsPath, Workspace, error_response, host, query_param,
    request_workspace,
};
use uuid::Uuid;

use crate::scan::{Item, Library};

pub const KINDS: &[&str] = &["playlist", "collection", "album"];
const MAX_ITEMS: usize = 5_000;

/// The item kinds a collection of `kind` takes.
pub fn takes(kind: &str, item: &str) -> bool {
    match kind {
        "playlist" => matches!(item, "track" | "video" | "episode"),
        "collection" => matches!(item, "movie" | "show" | "game"),
        "album" => matches!(item, "photo" | "video"),
        _ => false,
    }
}

fn db() -> &'static stilla_plugin_api::StillaDb {
    &host().files.db
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, Hash)]
pub struct Ref {
    pub library: String,
    pub item: String,
}

struct Row {
    id: Uuid,
    owner: Uuid,
    kind: String,
    shared: bool,
    gallery: Option<String>,
}

/// The collection, if the caller may see it.
async fn find(
    org: Uuid,
    id: Uuid,
    caller: &Caller,
) -> stilla_plugin_api::Result<(Row, serde_json::Value)> {
    let rows = db()
        .query(
            "SELECT c.id::text AS id, c.owner::text AS owner, c.name, c.kind, c.shared, c.gallery, \
                    coalesce(nullif(u.display_name, ''), split_part(u.email, '@', 1)) AS owner_name, \
                    (extract(epoch from c.updated_at) * 1000)::bigint AS updated \
             FROM p_media_collections c LEFT JOIN apiplant_user u ON u.id = c.owner \
             WHERE c.org = $1::uuid AND c.id = $2::uuid",
            &[json!(org), json!(id)],
        )
        .await?;
    let Some(r) = rows.into_iter().next() else {
        return Err(Error::NotFound("no such collection".into()));
    };
    let row = Row {
        id,
        owner: r["owner"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .unwrap_or_default(),
        kind: r["kind"].as_str().unwrap_or_default().to_string(),
        shared: r["shared"].as_bool().unwrap_or(false),
        gallery: r["gallery"].as_str().map(str::to_string),
    };
    if !row.shared && caller.user_id() != Some(row.owner) {
        return Err(Error::NotFound("no such collection".into()));
    }
    Ok((row, r))
}

fn may_change(row: &Row, caller: &Caller, org: Uuid) -> bool {
    caller.user_id() == Some(row.owner) || Who::of(caller, org).admin
}

/// A library index and where each item is in it.
type Indexed = (Library, HashMap<String, usize>);

/// Libraries by path, read once per request, with their matches applied;
/// `None` when the caller may not read it or it has no index.
struct Libraries<'a> {
    ws: &'a Workspace,
    caller: &'a Caller,
    seen: HashMap<String, Option<Indexed>>,
}

impl<'a> Libraries<'a> {
    fn new(ws: &'a Workspace, caller: &'a Caller) -> Self {
        Libraries {
            ws,
            caller,
            seen: HashMap::new(),
        }
    }

    async fn get(&mut self, path: &str) -> Option<&Indexed> {
        if !self.seen.contains_key(path) {
            let found = self.load(path).await;
            self.seen.insert(path.to_string(), found);
        }
        self.seen.get(path).and_then(|l| l.as_ref())
    }

    async fn load(&self, path: &str) -> Option<Indexed> {
        let vp = VfsPath::parse(path).ok()?;
        if access::access(self.caller, self.ws.org, &vp).await < Access::Read {
            return None;
        }
        let mut lib = super::read_index(self.ws, &vp).await?;
        lib.probes.clear();
        let matches = crate::meta::load(self.ws, path).await;
        crate::meta::apply(&mut lib, &matches);
        let lib = crate::manual::apply(self.ws, &vp, lib, Some(self.caller)).await;
        let by_id = lib
            .items
            .iter()
            .enumerate()
            .map(|(i, it)| (it.id.clone(), i))
            .collect();
        Some((lib, by_id))
    }

    /// The item, with its library and, when it has none, its parent's art.
    async fn item(&mut self, r: &Ref) -> Option<serde_json::Value> {
        let (lib, by_id) = self.get(&r.library).await?;
        let it: &Item = &lib.items[*by_id.get(&r.item)?];
        let mut v = serde_json::to_value(it).ok()?;
        if it.poster.is_none() {
            let parent = it
                .parent
                .as_ref()
                .and_then(|p| by_id.get(p))
                .map(|&i| &lib.items[i]);
            // A season's show, a track's album.
            let art = parent.and_then(|p| {
                p.poster.clone().or_else(|| {
                    p.parent
                        .as_ref()
                        .and_then(|g| by_id.get(g))
                        .and_then(|&i| lib.items[i].poster.clone())
                })
            });
            if let Some(a) = art {
                v["poster"] = json!(a);
            }
        }
        if it.kind == "track"
            && let Some(album) = it.parent.as_ref().and_then(|p| by_id.get(p))
        {
            v["album"] = json!(lib.items[*album].title);
        }
        v["library"] = json!(r.library);
        v["library_title"] = json!(lib.title);
        Some(v)
    }
}

async fn refs_of(id: Uuid) -> stilla_plugin_api::Result<Vec<Ref>> {
    Ok(db()
        .query(
            "SELECT library, item FROM p_media_collection_items WHERE collection = $1::uuid ORDER BY position, added_at",
            &[json!(id)],
        )
        .await?
        .into_iter()
        .filter_map(|r| serde_json::from_value(r).ok())
        .collect())
}

macro_rules! ws_or_refuse {
    ($state:expr, $req:expr) => {
        match request_workspace(&$state, &$req).await {
            Ok(found) => found,
            Err(refusal) => return refusal,
        }
    };
}
macro_rules! ok_or_respond {
    ($e:expr) => {
        match $e {
            Ok(v) => v,
            Err(e) => return error_response(e),
        }
    };
}

fn signed_in(caller: &Caller) -> Result<Uuid, HttpResponse> {
    caller
        .user_id()
        .ok_or_else(|| error_response(Error::Unauthorized))
}

fn id_of(s: Option<&str>) -> Result<Uuid, HttpResponse> {
    s.and_then(|s| s.parse().ok())
        .ok_or_else(|| error_response(Error::BadRequest("bad collection id".into())))
}

async fn list(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let user = match signed_in(&caller) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let rows = ok_or_respond!(
        db().query(
            "SELECT c.id::text AS id, c.name, c.kind, c.shared, c.owner::text AS owner, \
                    coalesce(nullif(u.display_name, ''), split_part(u.email, '@', 1)) AS owner_name, \
                    (extract(epoch from c.updated_at) * 1000)::bigint AS updated, \
                    (SELECT count(*)::int FROM p_media_collection_items i WHERE i.collection = c.id) AS count \
             FROM p_media_collections c LEFT JOIN apiplant_user u ON u.id = c.owner \
             WHERE c.org = $1::uuid AND (c.shared OR c.owner = $2::uuid) \
               AND (c.kind <> 'playlist' OR c.gallery = $3) \
             ORDER BY c.updated_at DESC",
            &[
                json!(ws.org),
                json!(user),
                json!(query_param(&req, "library")),
            ],
        )
        .await
    );
    // Which items of one library each collection holds (for "Add to…"
    // ticks and the library's own row), and up to four covers.
    let library = query_param(&req, "library");
    let mut libs = Libraries::new(&ws, &caller);
    let mut out = Vec::with_capacity(rows.len());
    for mut c in rows {
        let Some(id) = c["id"].as_str().and_then(|s| s.parse::<Uuid>().ok()) else {
            continue;
        };
        let refs = refs_of(id).await.unwrap_or_default();
        let mut covers = Vec::new();
        let mut libraries: Vec<&str> = Vec::new();
        for r in &refs {
            if !libraries.contains(&r.library.as_str()) {
                libraries.push(&r.library);
            }
            if covers.len() < 4
                && let Some(p) = libs
                    .item(r)
                    .await
                    .and_then(|v| v["poster"].as_str().map(str::to_string))
                && !covers.contains(&p)
            {
                covers.push(p);
            }
        }
        if let Some(l) = &library {
            c["has"] = json!(
                refs.iter()
                    .filter(|r| &r.library == l)
                    .map(|r| &r.item)
                    .collect::<Vec<_>>()
            );
        }
        if let Some(id) = c["id"].as_str().and_then(|id| id.parse().ok()) {
            apply_presentation(ws.org, id, &mut c).await;
        }
        if let Some(icon) = c["poster"].as_str() {
            covers = vec![icon.to_string()];
        }
        c["libraries"] = json!(libraries);
        c["covers"] = json!(covers);
        c["mine"] = json!(c["owner"].as_str() == Some(&user.to_string()));
        out.push(c);
    }
    HttpResponse::Ok().json(&json!({ "collections": out, "kinds": KINDS }))
}

#[derive(Deserialize)]
struct CreateBody {
    name: String,
    kind: String,
    #[serde(default)]
    gallery: Option<String>,
    #[serde(default = "yes")]
    shared: bool,
    #[serde(default)]
    items: Vec<Ref>,
}

fn yes() -> bool {
    true
}

fn clean_name(name: &str) -> Result<String, HttpResponse> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 200 {
        return Err(error_response(Error::BadRequest(
            "a name of 1 to 200 characters".into(),
        )));
    }
    Ok(n.to_string())
}

async fn create(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<CreateBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let user = match signed_in(&caller) {
        Ok(u) => u,
        Err(r) => return r,
    };
    if !Who::of(&caller, ws.org).member {
        return error_response(Error::Forbidden(
            "only workspace members make collections".into(),
        ));
    }
    let name = match clean_name(&body.name) {
        Ok(n) => n,
        Err(r) => return r,
    };
    if !KINDS.contains(&body.kind.as_str()) {
        return error_response(Error::BadRequest(format!(
            "kind is one of {}",
            KINDS.join(", ")
        )));
    }
    let gallery = if body.kind == "playlist" {
        let Some(gallery) = body.gallery.as_deref().filter(|path| !path.is_empty()) else {
            return error_response(Error::BadRequest(
                "a playlist belongs to one media gallery".into(),
            ));
        };
        let path = ok_or_respond!(VfsPath::parse(gallery));
        if access::access(&caller, ws.org, &path).await < Access::Read {
            return error_response(Error::Forbidden(
                "you cannot read this media gallery".into(),
            ));
        }
        Some(path.to_string())
    } else {
        None
    };
    if body.kind == "playlist"
        && body
            .items
            .iter()
            .any(|item| Some(item.library.as_str()) != gallery.as_deref())
    {
        return error_response(Error::BadRequest(
            "playlist items must come from its media gallery".into(),
        ));
    }
    let id = Uuid::new_v4();
    ok_or_respond!(
        db().execute(
            "INSERT INTO p_media_collections (id, org, owner, name, kind, shared, gallery) VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, $6::boolean, $7)",
            &[json!(id), json!(ws.org), json!(user), json!(name), json!(body.kind), json!(body.shared), json!(gallery.as_deref())],
        )
        .await
    );
    let row = Row {
        id,
        owner: user,
        kind: body.kind.clone(),
        shared: body.shared,
        gallery,
    };
    let added = ok_or_respond!(add_refs(&ws, &caller, &row, &body.items).await);
    HttpResponse::Created().json(&json!({
        "id": id, "name": name, "kind": body.kind, "shared": body.shared, "added": added,
    }))
}

/// Append items (once each), checking each exists, may be read, and fits
/// the collection's kind.
async fn add_refs(
    ws: &Workspace,
    caller: &Caller,
    row: &Row,
    refs: &[Ref],
) -> stilla_plugin_api::Result<usize> {
    if row.kind == "playlist"
        && refs
            .iter()
            .any(|r| Some(r.library.as_str()) != row.gallery.as_deref())
    {
        return Err(Error::BadRequest(
            "playlist items must come from its media gallery".into(),
        ));
    }
    let have = refs_of(row.id).await?;
    if have.len() + refs.len() > MAX_ITEMS {
        return Err(Error::BadRequest(format!(
            "a collection holds at most {MAX_ITEMS} items"
        )));
    }
    let mut libs = Libraries::new(ws, caller);
    let mut next = have.len() as i64;
    let mut added = 0;
    for r in refs {
        if have.contains(r) {
            continue;
        }
        let Some(v) = libs.item(r).await else {
            return Err(Error::NotFound(format!(
                "no item {} in {}",
                r.item, r.library
            )));
        };
        let kind = v["kind"].as_str().unwrap_or_default();
        if !takes(&row.kind, kind) {
            return Err(Error::BadRequest(format!(
                "a {} does not take a {kind}",
                row.kind
            )));
        }
        let n = db()
            .execute(
                "INSERT INTO p_media_collection_items (collection, position, library, item) VALUES ($1::uuid, $2::int, $3, $4) ON CONFLICT DO NOTHING",
                &[json!(row.id), json!(next), json!(r.library), json!(r.item)],
            )
            .await?;
        if n > 0 {
            next += 1;
            added += 1;
        }
    }
    touch(row.id).await?;
    Ok(added)
}

async fn touch(id: Uuid) -> stilla_plugin_api::Result<()> {
    db().execute(
        "UPDATE p_media_collections SET updated_at = now() WHERE id = $1::uuid",
        &[json!(id)],
    )
    .await?;
    Ok(())
}

async fn get(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let id = match id_of(query_param(&req, "id").as_deref()) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let (row, mut c) = ok_or_respond!(find(ws.org, id, &caller).await);
    if row.kind == "playlist"
        && (row.gallery.is_none()
            || query_param(&req, "library").as_deref() != row.gallery.as_deref())
    {
        return error_response(Error::NotFound("no such collection".into()));
    }
    apply_presentation(ws.org, id, &mut c).await;
    c["can_change"] = json!(may_change(&row, &caller, ws.org));
    c["mine"] = json!(caller.user_id() == Some(row.owner));
    let refs = ok_or_respond!(refs_of(id).await);
    let mut libs = Libraries::new(&ws, &caller);
    let mut items = Vec::with_capacity(refs.len());
    let mut missing = 0;
    for r in &refs {
        match libs.item(r).await {
            Some(v) => items.push(v),
            None => missing += 1,
        }
    }
    c["missing"] = json!(missing);
    // Progress for every library the items come from, keyed `library#item`.
    let mut progress = serde_json::Map::new();
    let mut done: Vec<&str> = Vec::new();
    for r in &refs {
        if done.contains(&r.library.as_str()) {
            continue;
        }
        done.push(&r.library);
        if let serde_json::Value::Object(m) =
            super::progress_of(&ws, caller.user_id(), &r.library).await
        {
            for (k, v) in m {
                progress.insert(format!("{}#{k}", r.library), v);
            }
        }
    }
    HttpResponse::Ok().json(&json!({ "collection": c, "items": items, "progress": progress }))
}

#[derive(Deserialize)]
struct UpdateBody {
    id: Uuid,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    shared: Option<bool>,
}

async fn changeable(ws: &Workspace, caller: &Caller, id: Uuid) -> Result<Row, HttpResponse> {
    let (row, _) = find(ws.org, id, caller).await.map_err(error_response)?;
    if !may_change(&row, caller, ws.org) {
        return Err(error_response(Error::Forbidden(
            "only its owner or a workspace admin changes a collection".into(),
        )));
    }
    Ok(row)
}

// Collections have their own workspace-scoped directory. Their files are only
// served through collection ACLs.
fn collection_dir(org: Uuid, id: Uuid) -> std::path::PathBuf {
    host()
        .data_dir
        .join("media-collections")
        .join(org.to_string())
        .join(id.to_string())
}

#[derive(Default, Deserialize, Serialize)]
struct Presentation {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default)]
    overview: String,
}

async fn read_presentation(org: Uuid, id: Uuid) -> Presentation {
    let path = collection_dir(org, id).join("metadata.json");
    tokio::fs::read(path)
        .await
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

async fn apply_presentation(org: Uuid, id: Uuid, c: &mut serde_json::Value) {
    let metadata = read_presentation(org, id).await;
    if let Some(name) = metadata.name.filter(|name| !name.trim().is_empty()) {
        c["name"] = json!(name);
    }
    c["overview"] = json!(metadata.overview);
    let icon = collection_dir(org, id).join("cover.icon.webp");
    if let Ok(file) = tokio::fs::symlink_metadata(icon).await
        && file.is_file()
    {
        c["poster"] = json!(format!("collection:{id}:{}", crate::manual::version(&file)));
    }
}

async fn write_presentation_file(
    org: Uuid,
    id: Uuid,
    filename: &str,
    bytes: &[u8],
) -> stilla_plugin_api::Result<()> {
    let dir = collection_dir(org, id);
    tokio::fs::create_dir_all(&dir).await.map_err(Error::Io)?;
    let temp = dir.join(format!(".{}.tmp", Uuid::new_v4()));
    tokio::fs::write(&temp, bytes).await.map_err(Error::Io)?;
    let result = tokio::fs::rename(&temp, dir.join(filename)).await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(temp).await;
    }
    result.map_err(Error::Io)
}

async fn save_presentation(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<Presentation>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let id = match id_of(query_param(&req, "id").as_deref()) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(response) = changeable(&ws, &caller, id).await {
        return response;
    }
    let name = match body.name.as_deref().map(clean_name).transpose() {
        Ok(name) => name,
        Err(response) => return response,
    };
    if body.overview.len() > 32_000 {
        return error_response(Error::TooLarge(
            "collection description is limited to 32 KB".into(),
        ));
    }
    let metadata = Presentation {
        name,
        overview: body.overview.clone(),
    };
    let bytes = ok_or_respond!(
        serde_json::to_vec_pretty(&metadata).map_err(|e| Error::Io(std::io::Error::other(e)))
    );
    ok_or_respond!(write_presentation_file(ws.org, id, "metadata.json", &bytes).await);
    ok_or_respond!(touch(id).await);
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

async fn upload_icon(
    state: State<AppState>,
    req: HttpRequest,
    payload: web::types::Payload,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let id = match id_of(query_param(&req, "id").as_deref()) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(response) = changeable(&ws, &caller, id).await {
        return response;
    }
    let bytes = ok_or_respond!(crate::manual::image_bytes(payload).await);
    ok_or_respond!(write_presentation_file(ws.org, id, "cover.icon.webp", &bytes).await);
    ok_or_respond!(touch(id).await);
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

pub async fn art(ws: &Workspace, caller: &Caller, id: &str) -> HttpResponse {
    let Ok(id) = id.parse::<Uuid>() else {
        return HttpResponse::NotFound().body("");
    };
    ok_or_respond!(find(ws.org, id, caller).await);
    crate::manual::serve_image(&collection_dir(ws.org, id).join("cover.icon.webp")).await
}

async fn update(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<UpdateBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let row = match changeable(&ws, &caller, body.id).await {
        Ok(r) => r,
        Err(r) => return r,
    };
    if let Some(n) = &body.name {
        let n = match clean_name(n) {
            Ok(n) => n,
            Err(r) => return r,
        };
        let mut presentation = read_presentation(ws.org, row.id).await;
        if presentation.name.is_some() {
            presentation.name = Some(n.clone());
            let bytes = ok_or_respond!(
                serde_json::to_vec_pretty(&presentation)
                    .map_err(|e| Error::Io(std::io::Error::other(e)))
            );
            ok_or_respond!(write_presentation_file(ws.org, row.id, "metadata.json", &bytes).await);
        }
        ok_or_respond!(
            db().execute(
                "UPDATE p_media_collections SET name = $2 WHERE id = $1::uuid",
                &[json!(row.id), json!(n)]
            )
            .await
        );
    }
    if let Some(s) = body.shared {
        ok_or_respond!(
            db().execute(
                "UPDATE p_media_collections SET shared = $2::boolean WHERE id = $1::uuid",
                &[json!(row.id), json!(s)]
            )
            .await
        );
    }
    ok_or_respond!(touch(row.id).await);
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

#[derive(Deserialize)]
struct IdBody {
    id: Uuid,
}

async fn delete(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<IdBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let row = match changeable(&ws, &caller, body.id).await {
        Ok(r) => r,
        Err(r) => return r,
    };
    ok_or_respond!(
        db().execute(
            "DELETE FROM p_media_collections WHERE id = $1::uuid",
            &[json!(row.id)]
        )
        .await
    );
    let _ = tokio::fs::remove_dir_all(collection_dir(ws.org, row.id)).await;
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

#[derive(Deserialize)]
struct ItemsBody {
    id: Uuid,
    items: Vec<Ref>,
}

async fn add(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<ItemsBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let row = match changeable(&ws, &caller, body.id).await {
        Ok(r) => r,
        Err(r) => return r,
    };
    let added = ok_or_respond!(add_refs(&ws, &caller, &row, &body.items).await);
    HttpResponse::Ok().json(&json!({ "added": added }))
}

async fn remove(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<ItemsBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let row = match changeable(&ws, &caller, body.id).await {
        Ok(r) => r,
        Err(r) => return r,
    };
    let mut removed = 0;
    for r in &body.items {
        removed += ok_or_respond!(
            db().execute(
                "DELETE FROM p_media_collection_items WHERE collection = $1::uuid AND library = $2 AND item = $3",
                &[json!(row.id), json!(r.library), json!(r.item)],
            )
            .await
        );
    }
    ok_or_respond!(touch(row.id).await);
    HttpResponse::Ok().json(&json!({ "removed": removed }))
}

/// The new order, as one statement: items not named keep their place after
/// the named ones.
async fn order(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<ItemsBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let row = match changeable(&ws, &caller, body.id).await {
        Ok(r) => r,
        Err(r) => return r,
    };
    let keys: Vec<String> = body
        .items
        .iter()
        .map(|r| format!("{}#{}", r.library, r.item))
        .collect();
    ok_or_respond!(
        db().execute(
            "UPDATE p_media_collection_items i SET position = coalesce( \
                (SELECT t.n::int FROM jsonb_array_elements_text($2::jsonb) WITH ORDINALITY AS t(key, n) \
                 WHERE t.key = i.library || '#' || i.item), i.position + 1000000) \
             WHERE i.collection = $1::uuid",
            &[json!(row.id), json!(keys)],
        )
        .await
    );
    ok_or_respond!(touch(row.id).await);
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

pub fn routes(cfg: &mut web::ServiceConfig<stilla_plugin_api::Shared>) {
    cfg.route("/collections", web::get().to(list));
    cfg.route("/collections", web::post().to(create));
    cfg.route("/collection", web::get().to(get));
    cfg.route("/collection/update", web::post().to(update));
    cfg.route("/collection/metadata", web::post().to(save_presentation));
    cfg.route("/collection/icon", web::post().to(upload_icon));
    cfg.route("/collection/delete", web::post().to(delete));
    cfg.route("/collection/add", web::post().to(add));
    cfg.route("/collection/remove", web::post().to(remove));
    cfg.route("/collection/order", web::post().to(order));
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_each_kind_takes() {
        assert!(super::takes("playlist", "track"));
        assert!(super::takes("playlist", "video"));
        assert!(!super::takes("playlist", "movie"));
        assert!(super::takes("collection", "show"));
        assert!(!super::takes("collection", "track"));
        assert!(super::takes("album", "photo"));
        assert!(!super::takes("nonsense", "track"));
    }
}
