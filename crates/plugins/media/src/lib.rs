//! `media` (doc 19, doc 06): any folder can become a media directory —
//! Movies, TV shows, Music, Short videos, Photos, Games or eBooks. Opening it shows a big-screen
//! media UI built from a library index of the folder; the files stay as
//! they are, and "Browse as folder" switches back.
//!
//! A folder is a media directory when it holds `.stilla-media.toml`
//! (`kind = "movies"`, optional `title`). Routes (under `/p/media`):
//!
//! - `POST /enable {path, kind, title?}` · `POST /disable {path}`
//! - `GET  /library?path=` → `{ status, library, progress }` (scans when
//!   there is no index yet, or with `&rescan=1`)
//! - `POST /progress {path, item, position, duration, watched?}`
//! - `GET  /art?src=embedded:<file>|frame:<file>&ws=` → JPEG
//! - `GET  /hls/index.m3u8?path=&ws=` · `GET /hls/seg?path=&n=&ws=` → HLS
//! - `GET  /subs?path=&ws=[&stream=N]` → WebVTT (a sidecar, or embedded stream N)
//! - `GET  /tracks?path=` → audio and subtitle streams, sidecar subtitles
//! - `GET  /subs/search?path=&kind=&title=…&lang=` · `POST /subs/fetch` → sidecar `.srt`
//! - `GET|POST /prefs` → the caller's subtitle/audio choices, per show
//! - `GET  /lyrics?path=&artist=&title=…[&fetch=1]` → synced or plain lyrics
//! - collections (playlists, collections, albums): see [`collections`]

pub mod auto;
pub mod collections;
mod ebooks;
pub mod faces;
pub mod index;
pub mod meta;
pub mod names;
pub mod photos;
pub mod probe;
pub mod scan;
pub mod stream;
pub mod tags;
pub mod tracks;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};

use include_dir::{Dir, include_dir};
use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_plugin_api::{
    AppState, Error, FileHandler, HostContext, Manifest, Plugin, Registrar, State, VfsPath,
    Workspace, error_response, host, path_param, query_param, request_workspace, write_file_as,
};

use scan::{Kind, Library};

/// The file that makes a folder a media directory (doc 19).
pub const MARKER: &str = ".stilla-media.toml";

static UI: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../../../web/plugins/media/dist");

pub struct Media;

#[derive(Debug, Clone, Deserialize)]
struct Marker {
    kind: String,
    #[serde(default)]
    title: Option<String>,
    /// Fetch lyrics and subtitles after scans (on unless `false`).
    #[serde(default)]
    auto: Option<bool>,
}

/// Libraries being scanned: (org, path).
static SCANNING: LazyLock<Mutex<HashSet<(uuid::Uuid, String)>>> = LazyLock::new(Default::default);
/// Libraries seen since start, for rescans on file changes: org → paths.
static KNOWN: LazyLock<Mutex<HashMap<uuid::Uuid, HashSet<String>>>> =
    LazyLock::new(Default::default);

fn index_file(ws: &Workspace, path: &VfsPath) -> std::path::PathBuf {
    stream::cache_dir(&host().data_dir)
        .join("index")
        .join(ws.org.to_string())
        .join(format!("{}.json", scan::id(path.as_str())))
}

async fn marker(ws: &Workspace, path: &VfsPath) -> Option<Marker> {
    let host_path = ws.fs.host_path(path).await.ok()?;
    let text = tokio::fs::read_to_string(host_path.join(MARKER))
        .await
        .ok()?;
    toml::from_str(&text).ok()
}

async fn read_index(ws: &Workspace, path: &VfsPath) -> Option<Library> {
    let bytes = tokio::fs::read(index_file(ws, path)).await.ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Every photo of a library with its host path, for the background jobs that
/// read the pictures themselves (face grouping, AI tags).
pub(crate) async fn photo_files(
    ws: &Workspace,
    path: &VfsPath,
) -> Vec<(String, std::path::PathBuf)> {
    let Some(lib) = read_index(ws, path).await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for it in &lib.items {
        if it.kind != "photo" {
            continue;
        }
        if let Some(file) = &it.file
            && let Ok(vp) = VfsPath::parse(file)
            && let Ok(hp) = ws.fs.host_path(&vp).await
        {
            out.push((it.id.clone(), hp));
        }
    }
    out
}

/// Scan in the background (once at a time per library).

fn start_scan(ws: Arc<Workspace>, path: VfsPath) {
    let key = (ws.org, path.as_str().to_string());
    {
        let mut s = SCANNING.lock().unwrap_or_else(|e| e.into_inner());
        if !s.insert(key.clone()) {
            return;
        }
    }
    KNOWN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(ws.org)
        .or_default()
        .insert(path.as_str().to_string());
    ntex::rt::spawn(async move {
        let result = async {
            let m = marker(&ws, &path)
                .await
                .ok_or_else(|| Error::NotFound("not a media directory".into()))?;
            let kind = Kind::parse(&m.kind)
                .ok_or_else(|| Error::BadRequest(format!("unknown kind {}", m.kind)))?;
            let auto_fetch = m.auto.unwrap_or(true);
            let title = m.title.unwrap_or_else(|| path.name().to_string());
            let root = ws.fs.host_path(&path).await?;
            let previous = read_index(&ws, &path).await;
            let p = path.as_str().to_string();
            let lib = tokio::task::spawn_blocking(move || {
                scan::scan(&root, &p, kind, &title, previous.as_ref())
            })
            .await
            .map_err(|e| Error::Io(std::io::Error::other(e)))?;
            let file = index_file(&ws, &path);
            if let Some(dir) = file.parent() {
                tokio::fs::create_dir_all(dir).await.map_err(Error::Io)?;
            }
            let bytes = serde_json::to_vec(&lib).unwrap_or_default();
            tokio::fs::write(&file, bytes).await.map_err(Error::Io)?;
            tracing::info!(path = %path, items = lib.items.len(), "media directory scanned");
            // The database's copy, with what was matched online applied.
            let mut matched = lib.clone();
            matched.probes.clear();
            meta::apply(&mut matched, &meta::load(&ws, path.as_str()).await);
            let matched = manual::apply(&ws, &path, matched, None).await;
            if let Err(e) = index::sync(ws.org, &matched).await {
                tracing::warn!(path = %path, error = %e, "could not index the library in the database");
            }
            // Face grouping and AI tags for photos (background, best-effort).
            if matches!(kind, Kind::Photos) {
                let photos = photo_files(&ws, &path).await;
                let ws2 = ws.clone();
                let lib_path = path.as_str().to_string();
                ntex::rt::spawn(async move {
                    crate::faces::detect(&ws2, &lib_path, &photos).await;
                    crate::tags::tag_all(&ws2, &lib_path, &photos).await;
                });
            }
            // Then who everything is, online (in the background too).
            meta::enrich(&ws, &path, &lib, false).await;
            Ok::<_, Error>((lib, auto_fetch))
        }
        .await;
        SCANNING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key);
        match result {
            // Lyrics and subtitles after the scan, so the files they add
            // are picked up by the next one.
            Ok((lib, on)) => auto::run(ws, path, lib, on).await,
            Err(e) => tracing::warn!(path = %path, error = %e, "media scan failed"),
        }
    });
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

mod streaming;

#[derive(Deserialize)]
struct EnableBody {
    path: String,
    kind: String,
    #[serde(default)]
    title: Option<String>,
}

async fn enable(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<EnableBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(VfsPath::parse(&body.path));
    let Some(kind) = Kind::parse(&body.kind) else {
        return error_response(Error::BadRequest(
            "kind is movies, tv, music, videos, photos, games or ebooks".into(),
        ));
    };
    let meta = ok_or_respond!(ws.fs.stat(&path).await);
    if meta.kind != stilla_plugin_api::FileKind::Dir {
        return error_response(Error::BadRequest(
            "only a folder can be a media directory".into(),
        ));
    }
    let mut toml = format!(
        "# This folder is a media directory (doc 19): Stilla shows it as a {} library.\n# Delete this file (or use \"Browse as folder\" → \"Stop being a media directory\") to undo.\nkind = \"{}\"\n",
        match kind {
            Kind::Movies => "movie",
            Kind::Tv => "TV",
            Kind::Music => "music",
            Kind::Videos => "video",
            Kind::Photos => "photo",
            Kind::Games => "games",
            Kind::Ebooks => "ebook",
        },
        kind.as_str()
    );
    if let Some(t) = body
        .title
        .as_ref()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
    {
        toml.push_str(&format!(
            "title = {}\n",
            serde_json::to_string(t).unwrap_or_default()
        ));
    }
    let file = ok_or_respond!(path.join(MARKER));
    ok_or_respond!(write_file_as(&ws, &file, toml.as_bytes(), &caller, "media").await);
    let _ = tokio::fs::remove_file(index_file(&ws, &path)).await;
    start_scan(ws.clone(), path);
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

#[derive(Deserialize)]
struct PathBody {
    path: String,
}

async fn disable(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<PathBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(VfsPath::parse(&body.path));
    let file = ok_or_respond!(path.join(MARKER));
    if ok_or_respond!(ws.fs.exists(&file).await) {
        ok_or_respond!(
            host()
                .files
                .delete(&ws, &file, stilla_plugin_api::actor(&caller, "media"))
                .await
        );
    }
    let _ = tokio::fs::remove_file(index_file(&ws, &path)).await;
    index::forget(ws.org, path.as_str()).await;
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

async fn progress_of(ws: &Workspace, user: Option<uuid::Uuid>, library: &str) -> serde_json::Value {
    let Some(user) = user else { return json!({}) };
    let rows = host()
        .files
        .db
        .query(
            "SELECT item, position, duration, watched, play_count, \
                    extract(epoch from updated_at) * 1000 AS updated \
             FROM p_media_progress WHERE org = $1::uuid AND user_id = $2::uuid AND library = $3",
            &[json!(ws.org), json!(user), json!(library)],
        )
        .await
        .unwrap_or_default();
    let mut out = serde_json::Map::new();
    for r in rows {
        if let Some(item) = r["item"].as_str() {
            out.insert(item.to_string(), r.clone());
        }
    }
    serde_json::Value::Object(out)
}

mod manual;

async fn check_gallery(
    ws: &Workspace,
    caller: &stilla_plugin_api::Caller,
    path: &str,
) -> stilla_plugin_api::Result<()> {
    let path = VfsPath::parse(path)?;
    stilla_plugin_api::access::require(
        caller,
        ws.org,
        &path,
        stilla_plugin_api::access::Access::Read,
    )
    .await?;
    stilla_plugin_api::folder_passwords::Check::load(ws.org, Some(caller))
        .await?
        .require_tree(&path)
        .await
}

/// Find marked directories even before their first scan.
async fn galleries(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    use stilla_plugin_api::{
        access::{self, Access, Who},
        folder_passwords::Check,
    };
    let (caller, ws) = ws_or_refuse!(state, req);
    let check = ok_or_respond!(Check::load(ws.org, Some(&caller)).await);
    let who = Who::of(&caller, ws.org);
    let grants = access::grants(ws.org).await;
    let mut pending = vec![(
        VfsPath::root(),
        ws.fs.root().to_path_buf(),
        Arc::new(Vec::new()),
    )];
    let mut galleries = Vec::new();
    while let Some((path, host_path, linked_from)) = pending.pop() {
        let linked_target = if !linked_from.is_empty()
            && let Ok(relative) = host_path.strip_prefix(ws.fs.root())
        {
            let Ok(target) = VfsPath::parse(&relative.to_string_lossy()) else {
                continue;
            };
            Some(target)
        } else {
            None
        };
        let can_read =
            |path: &VfsPath| access::decide(&grants, &who, path.as_str()) >= Access::Read;
        let can_walk =
            |path: &VfsPath| can_read(path) || access::opens_below(&grants, &who, path.as_str());
        let readable = can_read(&path) && linked_target.as_ref().is_none_or(can_read);
        let open = check.require(&path).await;
        if readable
            && check.visible_entry(&path, true).await
            && let Some(marker) = marker(&ws, &path).await
            && let Some(kind) = Kind::parse(&marker.kind)
        {
            let title = marker
                .title
                .unwrap_or_else(|| path.segments().last().unwrap_or("/").to_owned());
            galleries.push(json!({ "path": path, "title": title, "kind": kind.as_str(), "locked": open.is_err() }));
        }
        if open.is_err() || !can_walk(&path) || !linked_target.as_ref().is_none_or(can_walk) {
            continue;
        }
        let Ok(mut entries) = tokio::fs::read_dir(&host_path).await else {
            continue;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if matches!(name.as_str(), ".git" | stilla_plugin_api::INTERNAL_DIR) {
                continue;
            }
            let (Ok(child), Ok(kind)) = (path.join(&name), entry.file_type().await) else {
                continue;
            };
            if kind.is_dir() {
                pending.push((child, entry.path(), linked_from.clone()));
            } else if kind.is_symlink()
                && let Ok(target) = tokio::fs::canonicalize(entry.path()).await
                && !host_path.starts_with(&target)
                && !linked_from
                    .iter()
                    .any(|parent: &std::path::PathBuf| parent.starts_with(&target))
                && tokio::fs::metadata(&target)
                    .await
                    .is_ok_and(|meta| meta.is_dir())
            {
                // Follow linked media drives, while keeping paths relative to the workspace.
                // Folder links back to an ancestor must not restart an earlier traversal.
                let mut chain = linked_from.as_ref().clone();
                chain.push(host_path.clone());
                pending.push((child, target, Arc::new(chain)));
            }
        }
    }
    galleries.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    HttpResponse::Ok()
        .header("cache-control", "no-store")
        .json(&json!({ "galleries": galleries }))
}

async fn library(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    ok_or_respond!(
        stilla_plugin_api::access::require(
            &caller,
            ws.org,
            &path,
            stilla_plugin_api::access::Access::Read
        )
        .await
    );
    let Some(m) = marker(&ws, &path).await else {
        return HttpResponse::Ok().json(&json!({ "status": "none" }));
    };
    let index = read_index(&ws, &path).await;
    let rescan = query_param(&req, "rescan").is_some();
    if index.is_none() || rescan {
        start_scan(ws.clone(), path.clone());
    } else {
        KNOWN
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(ws.org)
            .or_default()
            .insert(path.as_str().to_string());
    }
    let scanning = SCANNING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(&(ws.org, path.as_str().to_string()));
    let progress = progress_of(&ws, caller.user_id(), path.as_str()).await;
    let matches = meta::load(&ws, path.as_str()).await;
    let library = if let Some(mut l) = index {
        l.probes.clear();
        meta::apply(&mut l, &matches);
        Some(manual::apply(&ws, &path, l, Some(&caller)).await)
    } else {
        None
    };
    HttpResponse::Ok().json(&json!({
        "status": if scanning { "scanning" } else { "ready" },
        "kind": m.kind,
        "library": library,
        "progress": progress,
    }))
}

async fn rescan(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    start_scan(ws, path);
    HttpResponse::Ok().json(&json!({ "status": "scanning" }))
}

#[derive(Deserialize)]
struct ProgressBody {
    path: String,
    item: String,
    #[serde(default)]
    position: f64,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    watched: Option<bool>,
}

async fn post_progress(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<ProgressBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    if !body.path.is_empty() {
        ok_or_respond!(check_gallery(&ws, &caller, &body.path).await);
    }
    let Some(user) = caller.user_id() else {
        return error_response(Error::Unauthorized);
    };
    let near_end = body.duration.is_some_and(|d| near_end(body.position, d));
    let watched = body.watched.unwrap_or(near_end);
    let position = if watched { 0.0 } else { body.position.max(0.0) };
    let finished = body.watched.is_none() && near_end;
    ok_or_respond!(
        host()
            .files
            .db
            .execute(
                "INSERT INTO p_media_progress (org, user_id, library, item, position, duration, watched, play_count) \
                 VALUES ($1::uuid, $2::uuid, $3, $4, $5::float8, $6::float8, $7::boolean, CASE WHEN $8::boolean THEN 1 ELSE 0 END) \
                 ON CONFLICT (org, user_id, library, item) DO UPDATE SET \
                   position = EXCLUDED.position, duration = coalesce(EXCLUDED.duration, p_media_progress.duration), \
                   watched = EXCLUDED.watched, updated_at = now(), \
                   play_count = p_media_progress.play_count + CASE WHEN $8::boolean AND NOT p_media_progress.watched THEN 1 ELSE 0 END",
                &[
                    json!(ws.org),
                    json!(user),
                    json!(body.path),
                    json!(body.item),
                    json!(position),
                    json!(body.duration),
                    json!(watched),
                    json!(finished),
                ],
            )
            .await
    );
    HttpResponse::Ok().json(&json!({ "watched": watched, "position": position }))
}

/// Watched: past 95 %, or (for anything over two minutes, where the credits
/// roll) within 30 s of the end. The position then goes back to the start.
fn near_end(position: f64, duration: f64) -> bool {
    duration > 0.0
        && (position / duration > 0.95 || (duration > 120.0 && position >= duration - 30.0))
}

/// A media file in the workspace, as a host path (a file, not a folder).
async fn media_file(
    ws: &Workspace,
    req: &HttpRequest,
) -> stilla_plugin_api::Result<std::path::PathBuf> {
    let path = path_param(req)?;
    let meta = ws.fs.stat(&path).await?;
    if meta.kind != stilla_plugin_api::FileKind::File {
        return Err(Error::BadRequest("not a file".into()));
    }
    ws.fs.host_path(&path).await
}

async fn art(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let src = query_param(&req, "src").unwrap_or_default();
    if let Some((_, file)) = src
        .strip_prefix("icon:")
        .and_then(|key| key.split_once(':'))
    {
        let path = ok_or_respond!(VfsPath::parse(file));
        if !manual::is_icon(path.name()) {
            return HttpResponse::NotFound().body("");
        }
        ok_or_respond!(
            stilla_plugin_api::access::require(
                &caller,
                ws.org,
                &path,
                stilla_plugin_api::access::Access::Read
            )
            .await
        );
        let host_path = ok_or_respond!(ws.fs.host_path(&path).await);
        return manual::serve_image(&host_path).await;
    }
    if let Some((id, _)) = src
        .strip_prefix("collection:")
        .and_then(|key| key.split_once(':'))
    {
        return collections::art(&ws, &caller, id).await;
    }
    if let Some(key) = src.strip_prefix("remote:") {
        return match meta::remote_image(key).await {
            Some((bytes, mime)) => HttpResponse::Ok()
                .header("content-type", mime)
                .header("cache-control", "private, no-store")
                .body(bytes),
            None => HttpResponse::NotFound().body(""),
        };
    }
    let (how, file) = match src.split_once(':') {
        Some(("embedded", f)) => ("embedded", f.to_string()),
        Some(("frame", f)) => ("frame", f.to_string()),
        Some(("raw", f)) => ("raw", f.to_string()),
        _ => {
            return error_response(Error::BadRequest(
                "src is embedded:<path>, frame:<path> or raw:<path>".into(),
            ));
        }
    };
    let frame = how == "frame";
    // A photo opened large (the lightbox) rather than as a tile.
    let full = query_param(&req, "full").is_some();
    let path = ok_or_respond!(VfsPath::parse(&file));
    ok_or_respond!(
        stilla_plugin_api::access::require(
            &caller,
            ws.org,
            &path,
            stilla_plugin_api::access::Access::Read
        )
        .await
    );
    let host_path = ok_or_respond!(ws.fs.host_path(&path).await);
    let duration = if frame {
        let h = host_path.clone();
        tokio::task::spawn_blocking(move || probe::ffprobe(&h).and_then(|p| p.duration))
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    if how == "raw" {
        let h = host_path.clone();
        let data_dir = host().data_dir.clone();
        return match tokio::task::spawn_blocking(move || stream::raw_preview(&data_dir, &h, full))
            .await
            .ok()
            .flatten()
        {
            Some(jpeg) => HttpResponse::Ok()
                .header("content-type", "image/jpeg")
                .header("cache-control", "private, no-store")
                .body(jpeg),
            None => HttpResponse::NotFound().body(""),
        };
    }
    match stream::image(&host().data_dir, &host_path, frame, duration, full).await {
        Some(jpeg) => HttpResponse::Ok()
            .header("content-type", "image/jpeg")
            .header("cache-control", "private, no-store")
            .body(jpeg),
        None => HttpResponse::NotFound().body(""),
    }
}

fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

async fn hls_index(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let host_path = ok_or_respond!(media_file(&ws, &req).await);
    let path = query_param(&req, "path").unwrap_or_default();
    let Some(p) = stream::probe_of(&host_path).await else {
        return error_response(Error::BadRequest("not a media file".into()));
    };
    let Some(duration) = p.duration else {
        return error_response(Error::BadRequest("no duration".into()));
    };
    let audio = p.vcodec.is_none() || p.cover && p.width.is_none();
    let a: usize = query_param(&req, "a")
        .and_then(|a| a.parse().ok())
        .unwrap_or(0);
    let ws_id = ws.org;
    // Stream-copied segments get their own keyframe-aligned cut points.
    let plan = if audio {
        None
    } else {
        stream::plan_of(
            &host().data_dir,
            &host_path,
            std::time::Duration::from_millis(300),
        )
        .await
    };
    let body = stream::playlist(duration, plan.as_deref(), |n| {
        format!(
            "/p/media/hls/seg?path={}&n={n}&ws={ws_id}&a={a}{}",
            enc(&path),
            if audio { "&audio=1" } else { "" }
        )
    });
    HttpResponse::Ok()
        .header("content-type", "application/vnd.apple.mpegurl")
        .header("cache-control", "no-cache")
        .body(body)
}

async fn hls_segment(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let host_path = ok_or_respond!(media_file(&ws, &req).await);
    let n: usize = query_param(&req, "n")
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    let audio = query_param(&req, "audio").is_some();
    let a: usize = query_param(&req, "a")
        .and_then(|a| a.parse().ok())
        .unwrap_or(0);
    match stream::segment(&host().data_dir, &host_path, n, audio, a).await {
        Ok(bytes) => HttpResponse::Ok()
            .header("content-type", "video/mp2t")
            .header("cache-control", "private, no-store")
            .body(bytes),
        Err(e) => {
            tracing::warn!(error = %e, "transcode failed");
            error_response(Error::Io(e))
        }
    }
}

async fn subs(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let host_path = ok_or_respond!(media_file(&ws, &req).await);
    let found = match query_param(&req, "stream").and_then(|n| n.parse().ok()) {
        Some(n) => tracks::embedded_vtt(&host().data_dir, &host_path, n).await,
        None => stream::vtt(&host_path).await,
    };
    match found {
        Some(v) => HttpResponse::Ok()
            .header("content-type", "text/vtt; charset=utf-8")
            .body(v),
        None => HttpResponse::NotFound().body(""),
    }
}

/// The workspace path of a file and the folder it is in.
fn sibling(path: &VfsPath, name: &str) -> stilla_plugin_api::Result<VfsPath> {
    let parent = path.as_str().rsplit_once('/').map(|(p, _)| p).unwrap_or("");
    VfsPath::parse(&format!("{parent}/{name}"))
}

/// `GET /tracks?path=`: what the player can switch between.
async fn get_tracks(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    let host_path = ok_or_respond!(media_file(&ws, &req).await);
    let h = host_path.clone();
    let streams = tokio::task::spawn_blocking(move || tracks::streams(&h))
        .await
        .unwrap_or_default();
    // Sidecars: files in the same folder named after the video.
    let stem = host_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut sidecars = Vec::new();
    if let Some(dir) = host_path.parent()
        && let Ok(mut rd) = tokio::fs::read_dir(dir).await
    {
        while let Ok(Some(e)) = rd.next_entry().await {
            let name = e.file_name().to_string_lossy().to_string();
            let ext = names::ext(&name);
            if !matches!(ext.as_str(), "srt" | "vtt" | "ass" | "ssa") || !name.starts_with(&stem) {
                continue;
            }
            if let Ok(p) = sibling(&path, &name) {
                sidecars.push(json!({
                    "path": p.as_str(),
                    "name": name,
                    "lang": tracks::sidecar_lang(&stem, &name),
                }));
            }
        }
    }
    sidecars.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    HttpResponse::Ok().json(&json!({
        "audio": streams.audio,
        "subtitles": streams.subtitles,
        "sidecars": sidecars,
    }))
}

fn usable_of<T: ?Sized>(
    list: &[Arc<T>],
    info: impl Fn(&T) -> stilla_plugin_api::services::ServiceInfo,
    settings: &HashMap<String, stilla_plugin_api::services::ServiceSetting>,
) -> Vec<Arc<T>> {
    let mut v: Vec<(i64, Arc<T>)> = list
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            let i = info(p);
            stilla_plugin_api::services::usable(&i, settings.get(i.id))
        })
        .map(|(n, p)| {
            let pos = settings
                .get(info(p).id)
                .and_then(|s| s.position)
                .unwrap_or(n as i64 * 10);
            (pos, p.clone())
        })
        .collect();
    v.sort_by_key(|(p, _)| *p);
    v.into_iter().map(|(_, p)| p).collect()
}

/// `GET /subs/search?path=&kind=&title=&year=&season=&episode=&imdb=&lang=en,it`
async fn subs_search(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let host_path = ok_or_respond!(media_file(&ws, &req).await);
    let h = host_path.clone();
    let hash = tokio::task::spawn_blocking(move || tracks::os_hash(&h))
        .await
        .ok()
        .flatten();
    let num = |k: &str| query_param(&req, k).and_then(|v| v.parse().ok());
    let languages: Vec<String> = query_param(&req, "lang")
        .unwrap_or_else(|| "en".into())
        .split(',')
        .map(|l| l.trim().to_lowercase())
        .filter(|l| !l.is_empty())
        .collect();
    let file_name = host_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let q = stilla_plugin_api::services::SubQuery {
        kind: query_param(&req, "kind").unwrap_or_else(|| "movie".into()),
        title: query_param(&req, "title")
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| names::stem(&file_name).to_string()),
        year: num("year"),
        season: num("season"),
        episode: num("episode"),
        hash: hash.as_ref().map(|h| h.0.clone()),
        size: hash.as_ref().map(|h| h.1),
        file_name,
        languages,
        imdb: query_param(&req, "imdb").filter(|i| i.starts_with("tt")),
    };
    let settings = stilla_plugin_api::services::settings(ws.org).await;
    let providers = usable_of(
        &stilla_plugin_api::services::services().subtitles,
        |p| p.info(),
        &settings,
    );
    let mut results = Vec::new();
    let mut errors = Vec::new();
    for p in &providers {
        let id = p.info().id;
        match p.search(&meta::ctx_for(id, &settings), &q).await {
            Ok(list) => results.extend(list),
            Err(e) => errors.push(json!({ "provider": id, "error": e.to_string() })),
        }
    }
    // The wanted languages in order, then the best match.
    let rank = |l: &str| q.languages.iter().position(|w| w == l).unwrap_or(99);
    results.sort_by(|a, b| {
        rank(&a.language)
            .cmp(&rank(&b.language))
            .then(b.score.total_cmp(&a.score))
    });
    results.truncate(60);
    let unconfigured: Vec<_> = stilla_plugin_api::services::services()
        .subtitles
        .iter()
        .map(|p| p.info())
        .filter(|i| !stilla_plugin_api::services::usable(i, settings.get(i.id)))
        .map(|i| json!({ "id": i.id, "name": i.name }))
        .collect();
    HttpResponse::Ok().json(&json!({
        "query": q,
        "candidates": results,
        "errors": errors,
        "unconfigured": unconfigured,
    }))
}

#[derive(Deserialize)]
struct SubFetchBody {
    path: String,
    provider: String,
    id: String,
    language: String,
}

/// `POST /subs/fetch`: download one subtitle, saved next to the video.
async fn subs_fetch(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<SubFetchBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(VfsPath::parse(&body.path));
    let host_path = ok_or_respond!(ws.fs.host_path(&path).await);
    let settings = stilla_plugin_api::services::settings(ws.org).await;
    let Some(p) = stilla_plugin_api::services::services()
        .subtitles
        .iter()
        .find(|p| p.info().id == body.provider)
    else {
        return error_response(Error::NotFound(format!("provider {}", body.provider)));
    };
    let (ext, bytes) = ok_or_respond!(
        p.download(&meta::ctx_for(&body.provider, &settings), &body.id)
            .await
    );
    let ext = if matches!(ext.as_str(), "srt" | "vtt" | "ass" | "ssa") {
        ext
    } else {
        "srt".into()
    };
    let dir = host_path
        .parent()
        .map(|d| d.to_path_buf())
        .unwrap_or_default();
    let name = tracks::sidecar_name(&host_path, &tracks::lang2(&body.language), &ext, |n| {
        dir.join(n).exists()
    });
    let target = ok_or_respond!(sibling(&path, &name));
    ok_or_respond!(write_file_as(&ws, &target, &tracks::to_utf8(&bytes), &caller, "media").await);
    HttpResponse::Ok().json(&json!({ "path": target.as_str(), "name": name }))
}

/// `GET /lyrics?path=&artist=&title=&album=&duration=[&fetch=1]`: the
/// song's own lyrics (a `.lrc`/`.txt` next to it, or its tags); with
/// `fetch`, asks the lyrics services when there are none and saves what
/// they find as `<song>.lrc`.
async fn get_lyrics(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    let host_path = ok_or_respond!(media_file(&ws, &req).await);
    let h = host_path.clone();
    let tags = tokio::task::spawn_blocking(move || probe::ffprobe(&h))
        .await
        .ok()
        .flatten()
        .map(|p| p.tags)
        .unwrap_or_default();
    if let Some(l) = tracks::local_lyrics(&host_path, &tags).await {
        return HttpResponse::Ok().json(&json!({
            "text": l.text, "synced": l.synced, "source": l.source,
        }));
    }
    if query_param(&req, "fetch").is_none() {
        return HttpResponse::Ok().json(&json!({ "text": null }));
    }
    let tag = |k: &str| tags.get(k).cloned();
    let q = stilla_plugin_api::services::LyricsQuery {
        artist: query_param(&req, "artist")
            .filter(|a| !a.is_empty())
            .or(tag("artist"))
            .or(tag("album_artist"))
            .unwrap_or_default(),
        title: query_param(&req, "title")
            .filter(|a| !a.is_empty())
            .or(tag("title"))
            .unwrap_or_default(),
        album: query_param(&req, "album")
            .filter(|a| !a.is_empty())
            .or(tag("album")),
        duration: query_param(&req, "duration").and_then(|d| d.parse().ok()),
    };
    if q.artist.is_empty() || q.title.is_empty() {
        return error_response(Error::BadRequest(
            "this song has no artist or title to look up".into(),
        ));
    }
    let settings = stilla_plugin_api::services::settings(ws.org).await;
    let providers = usable_of(
        &stilla_plugin_api::services::services().lyrics,
        |p| p.info(),
        &settings,
    );
    let mut errors = Vec::new();
    for p in &providers {
        let id = p.info().id;
        match p.find(&meta::ctx_for(id, &settings), &q).await {
            Ok(Some(l)) if l.instrumental => {
                return HttpResponse::Ok()
                    .json(&json!({ "text": null, "instrumental": true, "source": id }));
            }
            Ok(Some(l)) => {
                let (text, synced) = match (l.synced, l.plain) {
                    (Some(s), _) => (s, true),
                    (None, Some(p)) => (p, false),
                    _ => continue,
                };
                let name = format!(
                    "{}.lrc",
                    host_path
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default()
                );
                if let Ok(target) = sibling(&path, &name) {
                    let head = format!(
                        "[ar:{}]\n[ti:{}]\n{}",
                        q.artist,
                        q.title,
                        q.album
                            .as_ref()
                            .map(|a| format!("[al:{a}]\n"))
                            .unwrap_or_default()
                    );
                    let saved = format!("{head}[re:{id}]\n{text}\n");
                    if let Err(e) =
                        write_file_as(&ws, &target, saved.as_bytes(), &caller, "media").await
                    {
                        tracing::warn!(error = %e, "could not save lyrics");
                    }
                }
                return HttpResponse::Ok()
                    .json(&json!({ "text": text, "synced": synced, "source": id }));
            }
            Ok(_) => {}
            Err(e) => errors.push(json!({ "provider": id, "error": e.to_string() })),
        }
    }
    HttpResponse::Ok().json(&json!({ "text": null, "errors": errors }))
}

/// `GET /prefs?scope=`: the caller's player choices, their defaults
/// (`""`) under `default`, the scope's own under `scope`.
async fn get_prefs(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let Some(user) = caller.user_id() else {
        return error_response(Error::Unauthorized);
    };
    let scope = query_param(&req, "scope").unwrap_or_default();
    let rows = ok_or_respond!(
        host()
            .files
            .db
            .query(
                "SELECT scope, prefs FROM p_media_prefs WHERE org = $1::uuid AND user_id = $2::uuid AND scope IN ('', $3)",
                &[json!(ws.org), json!(user), json!(scope)],
            )
            .await
    );
    let mut out = json!({ "default": {}, "scope": {} });
    for r in rows {
        let v: serde_json::Value =
            serde_json::from_str(r["prefs"].as_str().unwrap_or("{}")).unwrap_or_default();
        let key = if r["scope"].as_str() == Some("") {
            "default"
        } else {
            "scope"
        };
        out[key] = v;
    }
    HttpResponse::Ok().json(&out)
}

#[derive(Deserialize)]
struct PrefsBody {
    #[serde(default)]
    scope: String,
    prefs: serde_json::Map<String, serde_json::Value>,
}

/// `POST /prefs {scope, prefs}`: merge choices into a scope (a `null`
/// value removes one).
async fn post_prefs(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<PrefsBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let Some(user) = caller.user_id() else {
        return error_response(Error::Unauthorized);
    };
    let db = &host().files.db;
    let old = ok_or_respond!(
        db.query(
            "SELECT prefs FROM p_media_prefs WHERE org = $1::uuid AND user_id = $2::uuid AND scope = $3",
            &[json!(ws.org), json!(user), json!(body.scope)],
        )
        .await
    );
    let mut prefs: serde_json::Map<String, serde_json::Value> = old
        .first()
        .and_then(|r| serde_json::from_str(r["prefs"].as_str()?).ok())
        .unwrap_or_default();
    for (k, v) in &body.prefs {
        if v.is_null() {
            prefs.remove(k);
        } else {
            prefs.insert(k.clone(), v.clone());
        }
    }
    let text = serde_json::Value::Object(prefs).to_string();
    if text.len() > 4096 {
        return error_response(Error::BadRequest("too many preferences".into()));
    }
    ok_or_respond!(
        db.execute(
            "INSERT INTO p_media_prefs (org, user_id, scope, prefs) VALUES ($1::uuid, $2::uuid, $3, $4) \
             ON CONFLICT (org, user_id, scope) DO UPDATE SET prefs = EXCLUDED.prefs",
            &[json!(ws.org), json!(user), json!(body.scope), json!(text)],
        )
        .await
    );
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

async fn get_artwork_crops(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let Some(user) = caller.user_id() else {
        return error_response(Error::Unauthorized);
    };
    let path = query_param(&req, "path").unwrap_or_default();
    let vfs = ok_or_respond!(VfsPath::parse(&path));
    ok_or_respond!(
        stilla_plugin_api::access::require(
            &caller,
            ws.org,
            &vfs,
            stilla_plugin_api::access::Access::Read
        )
        .await
    );
    let prefix = format!("artwork-crop:{path}:");
    let rows = ok_or_respond!(host().files.db.query(
        "SELECT scope, prefs FROM p_media_prefs WHERE org = $1::uuid AND user_id = $2::uuid AND left(scope, length($3)) = $3",
        &[json!(ws.org), json!(user), json!(prefix)],
    ).await);
    let mut items = serde_json::Map::new();
    for row in rows {
        if let Some(scope) = row["scope"].as_str() {
            if let Some(id) = scope.strip_prefix(&prefix) {
                if let Ok(value) = serde_json::from_str(row["prefs"].as_str().unwrap_or("{}")) {
                    items.insert(id.to_string(), value);
                }
            }
        }
    }
    HttpResponse::Ok().json(&json!({"items": items}))
}

#[derive(Deserialize)]
struct ArtworkCropBody {
    path: String,
    item: String,
    crop: Option<serde_json::Value>,
}

async fn post_artwork_crop(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<ArtworkCropBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let Some(user) = caller.user_id() else {
        return error_response(Error::Unauthorized);
    };
    let vfs = ok_or_respond!(VfsPath::parse(&body.path));
    ok_or_respond!(
        stilla_plugin_api::access::require(
            &caller,
            ws.org,
            &vfs,
            stilla_plugin_api::access::Access::Write
        )
        .await
    );
    if body.item.is_empty() || body.item.len() > 200 {
        return error_response(Error::BadRequest("invalid item id".into()));
    }
    let scope = format!("artwork-crop:{}:{}", body.path, body.item);
    let db = &host().files.db;
    if let Some(crop) = &body.crop {
        let Some(x) = crop["x"].as_f64() else {
            return error_response(Error::BadRequest("invalid crop".into()));
        };
        let Some(y) = crop["y"].as_f64() else {
            return error_response(Error::BadRequest("invalid crop".into()));
        };
        let (Some(w), Some(h)) = (crop["w"].as_f64(), crop["h"].as_f64()) else {
            return error_response(Error::BadRequest("invalid crop".into()));
        };
        if x < 0.0 || y < 0.0 || w <= 0.0 || h <= 0.0 || x + w > 1.000001 || y + h > 1.000001 {
            return error_response(Error::BadRequest("crop values out of range".into()));
        }
        ok_or_respond!(db.execute("INSERT INTO p_media_prefs (org,user_id,scope,prefs) VALUES ($1::uuid,$2::uuid,$3,$4) ON CONFLICT (org,user_id,scope) DO UPDATE SET prefs=EXCLUDED.prefs", &[json!(ws.org),json!(user),json!(scope),json!(crop.to_string())]).await);
    } else {
        ok_or_respond!(
            db.execute(
                "DELETE FROM p_media_prefs WHERE org=$1::uuid AND user_id=$2::uuid AND scope=$3",
                &[json!(ws.org), json!(user), json!(scope)]
            )
            .await
        );
    }
    HttpResponse::Ok().json(&json!({"ok":true}))
}

/// `GET /services`: every metadata provider and downloader, with this
/// workspace's settings (never the key itself: only whether there is one).
async fn get_services(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let settings = stilla_plugin_api::services::settings(ws.org).await;
    let all = stilla_plugin_api::services::services();
    let row =
        |kind: &str, info: stilla_plugin_api::services::ServiceInfo, available: bool, i: usize| {
            let st = settings.get(info.id);
            let config = st.map(|s| s.config.clone()).unwrap_or_else(|| json!({}));
            // The cookie contents never leave the server; only whether there
            // is a file to use (the path itself is not a secret, but it is
            // not useful to the browser either).
            let cookies_file = (info.id == "ytdlp")
                .then(|| stilla_plugin_api::services::YtDlpConfig::from_config(&config).cookies)
                .flatten()
                .is_some_and(|p| std::path::Path::new(&p).is_file());
            json!({
                "type": kind,
                "info": info,
                "enabled": st.and_then(|s| s.enabled).unwrap_or(info.default_enabled),
                "has_key": st.and_then(|s| s.key.as_ref()).is_some(),
                "usable": available && stilla_plugin_api::services::usable(&info, st),
                "available": available,
                "position": st.and_then(|s| s.position).unwrap_or(i as i64 * 10),
                "config": config,
                "cookies_file": cookies_file,
            })
        };
    let mut list: Vec<serde_json::Value> = all
        .metadata
        .iter()
        .enumerate()
        .map(|(i, p)| row("metadata", p.info(), true, i))
        .collect();
    list.extend(
        all.downloaders
            .iter()
            .enumerate()
            .map(|(i, d)| row("downloader", d.info(), d.available(), i)),
    );
    list.extend(
        all.subtitles
            .iter()
            .enumerate()
            .map(|(i, p)| row("subtitles", p.info(), true, i)),
    );
    list.extend(
        all.lyrics
            .iter()
            .enumerate()
            .map(|(i, p)| row("lyrics", p.info(), true, i)),
    );
    list.extend(
        all.streaming
            .iter()
            .enumerate()
            .map(|(i, p)| row("streaming", p.info(), true, i)),
    );
    HttpResponse::Ok().json(&json!({ "services": list }))
}

#[derive(Deserialize)]
struct ServiceBody {
    id: String,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    position: Option<i64>,
    /// `""` clears the key.
    #[serde(default)]
    key: Option<String>,
    /// Service options; replaces the old ones (`{}` clears them).
    #[serde(default)]
    config: Option<serde_json::Value>,
}

/// Normalize and check yt-dlp's options before they are stored.
fn ytdlp_options(
    v: &serde_json::Value,
    org: uuid::Uuid,
) -> stilla_plugin_api::Result<stilla_plugin_api::services::YtDlpConfig> {
    use stilla_plugin_api::services::YtDlpConfig;
    let mut cfg = YtDlpConfig::from_config(v);
    cfg.cookies = cfg
        .cookies
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty());
    cfg.cookies_from_browser = cfg
        .cookies_from_browser
        .map(|b| b.trim().to_string())
        .filter(|b| !b.is_empty());
    if let Some(p) = &cfg.cookies {
        // Only the file uploaded for this workspace: a path from the API
        // must not let one workspace read another's cookies (or any other
        // file on the server).
        let managed = stilla_plugin_api::services::ytdlp_cookies_file(org);
        if std::path::Path::new(p) != managed || !managed.is_file() {
            return Err(Error::BadRequest(
                "upload the cookies file from this page".into(),
            ));
        }
    }
    if let Some(b) = &cfg.cookies_from_browser
        && b.len() > 200
    {
        return Err(Error::BadRequest("that browser name is too long".into()));
    }
    Ok(cfg)
}

async fn post_services(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<ServiceBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let all = stilla_plugin_api::services::services();
    let streaming = all.streaming.iter().any(|p| p.info().id == body.id);
    if !streaming
        && !all.metadata.iter().any(|p| p.info().id == body.id)
        && !all.downloaders.iter().any(|d| d.info().id == body.id)
        && !all.subtitles.iter().any(|d| d.info().id == body.id)
        && !all.lyrics.iter().any(|d| d.info().id == body.id)
    {
        return error_response(Error::NotFound(format!("service {}", body.id)));
    }
    // Keys and options are workspace secrets: only its admins set them.
    if (streaming || body.key.is_some() || body.config.is_some())
        && let Err(refusal) = caller.require(&state, &req, "role:admin").await
    {
        return refusal;
    }
    if streaming && body.key.as_ref().is_some_and(|key| key.trim().len() > 256) {
        return error_response(Error::BadRequest(
            "streaming provider key is too long".into(),
        ));
    }
    if let Some(config) = &body.config {
        let config = if body.id == "ytdlp" {
            match ytdlp_options(config, ws.org) {
                Ok(cfg) => json!(cfg),
                Err(e) => return error_response(e),
            }
        } else {
            config.clone()
        };
        ok_or_respond!(stilla_plugin_api::services::save_config(ws.org, &body.id, &config).await);
    }
    ok_or_respond!(
        stilla_plugin_api::services::save_setting(
            ws.org,
            &body.id,
            body.enabled,
            body.position,
            body.key.as_deref()
        )
        .await
    );
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

/// A Netscape cookies file: one tab-separated cookie per line (comments
/// except `#HttpOnly_…`, which is a cookie too).
fn cookie_lines(text: &str) -> usize {
    text.lines()
        .filter(|l| {
            let l = l.trim();
            let l = l.strip_prefix("#HttpOnly_").unwrap_or(l);
            !l.is_empty() && !l.starts_with('#') && l.split('\t').count() >= 6
        })
        .count()
}

/// `POST /ytdlp/cookies`: upload a Netscape `cookies.txt` for this workspace.
/// yt-dlp then uses it for every site that asks for a sign-in.
async fn post_ytdlp_cookies(
    state: State<AppState>,
    req: HttpRequest,
    mut payload: web::types::Payload,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    if let Err(refusal) = caller.require(&state, &req, "role:admin").await {
        return refusal;
    }
    const MAX: usize = 4 << 20;
    let mut body = Vec::new();
    while let Some(chunk) = payload.recv().await {
        let Ok(chunk) = chunk else {
            return error_response(Error::BadRequest("the upload was interrupted".into()));
        };
        if body.len() + chunk.len() > MAX {
            return error_response(Error::TooLarge("a cookies file is at most 4 MB".into()));
        }
        body.extend_from_slice(&chunk);
    }
    let text = String::from_utf8_lossy(&body);
    if cookie_lines(&text) == 0 {
        return error_response(Error::BadRequest(
            "not a Netscape cookies.txt: export the cookies from your browser as a text file"
                .into(),
        ));
    }
    let path = stilla_plugin_api::services::ytdlp_cookies_file(ws.org);
    if let Some(dir) = path.parent()
        && let Err(e) = tokio::fs::create_dir_all(dir).await
    {
        return error_response(Error::Io(e));
    }
    if let Err(e) = tokio::fs::write(&path, &body).await {
        return error_response(Error::Io(e));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = tokio::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).await;
    }
    // Remember where it is, keeping the browser choice.
    let settings = stilla_plugin_api::services::settings(ws.org).await;
    let mut cfg = stilla_plugin_api::services::ytdlp_config(&settings);
    cfg.cookies = Some(path.to_string_lossy().into_owned());
    ok_or_respond!(stilla_plugin_api::services::save_config(ws.org, "ytdlp", &json!(cfg)).await);
    HttpResponse::Ok().json(&json!({ "ok": true, "cookies": cookie_lines(&text) }))
}

/// `DELETE /ytdlp/cookies`: forget the cookies and remove the uploaded file.
/// (The managed file is this workspace's own; a path anywhere else is never
/// deleted.)
async fn delete_ytdlp_cookies(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    if let Err(refusal) = caller.require(&state, &req, "role:admin").await {
        return refusal;
    }
    let managed = stilla_plugin_api::services::ytdlp_cookies_file(ws.org);
    let _ = tokio::fs::remove_file(&managed).await;
    let settings = stilla_plugin_api::services::settings(ws.org).await;
    let mut cfg = stilla_plugin_api::services::ytdlp_config(&settings);
    cfg.cookies = None;
    ok_or_respond!(stilla_plugin_api::services::save_config(ws.org, "ytdlp", &json!(cfg)).await);
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

/// `GET /last`: the last thing this person was playing, across libraries,
/// so the media gallery can resume it.
async fn last_played(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let Some(user) = caller.user_id() else {
        return HttpResponse::Ok().json(&json!({}));
    };
    let rows = host()
        .files
        .db
        .query(
            "SELECT library, item, position, duration, extract(epoch from updated_at) * 1000 AS updated              FROM p_media_progress WHERE org = $1::uuid AND user_id = $2::uuid              ORDER BY updated_at DESC LIMIT 1",
            &[json!(ws.org), json!(user)],
        )
        .await
        .unwrap_or_default();
    let Some(r) = rows.into_iter().next() else {
        return HttpResponse::Ok().json(&json!({}));
    };
    HttpResponse::Ok().json(&r)
}

/// `GET /match/search?path=&item=&q=&provider=`: candidates for "Fix match".
async fn match_search(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    let item_id = query_param(&req, "item").unwrap_or_default();
    let Some(lib) = read_index(&ws, &path).await else {
        return error_response(Error::NotFound("no index yet".into()));
    };
    let Some(item) = lib.items.iter().find(|i| i.id == item_id) else {
        return error_response(Error::NotFound(format!("item {item_id}")));
    };
    let Some(kind) = meta::kind_of(item) else {
        return error_response(Error::BadRequest("this kind of item is not matched".into()));
    };
    let mut q = meta::query_for(item, &lib);
    if let Some(text) = query_param(&req, "q").filter(|t| !t.trim().is_empty()) {
        // A typed search replaces the file's own identity entirely: its
        // artist (often a junk folder name) must not narrow the lookups.
        q.title = text.trim().to_string();
        q.artist = None;
        q.year = query_param(&req, "year").and_then(|y| y.parse().ok());
    }
    let settings = stilla_plugin_api::services::settings(ws.org).await;
    let only = query_param(&req, "provider");
    let mut results = Vec::new();
    let mut errors = Vec::new();
    for p in meta::providers_for(kind, &settings) {
        let id = p.info().id;
        if only.as_deref().is_some_and(|o| o != id) {
            continue;
        }
        match p.search(&meta::ctx_for(id, &settings), &q).await {
            Ok(list) => results.extend(list.into_iter().map(|mut c| {
                c.score = meta::similarity(&q.title, q.year, &c).max(c.score);
                c
            })),
            Err(e) => errors.push(json!({ "provider": id, "error": e.to_string() })),
        }
    }
    results.sort_by(|a, b| b.score.total_cmp(&a.score));
    results.truncate(30);
    // Thumbnails go through the art route like everything else.
    let mut out = Vec::new();
    for c in results {
        let mut v = serde_json::to_value(&c).unwrap_or_default();
        if let Some(url) = &c.poster {
            meta::record(url).await;
            v["poster"] = json!(meta::remote(url));
        }
        out.push(v);
    }
    HttpResponse::Ok().json(&json!({ "query": q, "candidates": out, "errors": errors }))
}

#[derive(Deserialize)]
struct MatchBody {
    path: String,
    item: String,
    /// `provider:id`, `"none"` (not in any database), or `null` (back to automatic).
    value: Option<String>,
}

async fn post_match(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<MatchBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(VfsPath::parse(&body.path));
    ok_or_respond!(
        stilla_plugin_api::access::require(
            &caller,
            ws.org,
            &path,
            stilla_plugin_api::access::Access::Write
        )
        .await
    );
    let root = ok_or_respond!(ws.fs.host_path(&path).await);
    ok_or_respond!(
        meta::pin(&root, &body.item, body.value.as_deref())
            .await
            .map_err(Error::Io)
    );
    let Some(lib) = read_index(&ws, &path).await else {
        return error_response(Error::NotFound("no index yet".into()));
    };
    if body.value.is_none() {
        meta::forget(&ws, path.as_str(), &body.item).await;
    }
    meta::enrich(&ws, &path, &lib, false).await;
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

/// Files changed under a known library: rescan it (a little later, once).
fn watch_changes(stilla: Arc<stilla_plugin_api::Stilla>) {
    let mut events = stilla.files.subscribe();
    ntex::rt::spawn(async move {
        let pending: Arc<Mutex<HashSet<(uuid::Uuid, String)>>> = Default::default();
        loop {
            let ev = match events.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            let paths: Vec<String> = match &ev.event {
                stilla_plugin_api::FsEvent::Created { path, .. }
                | stilla_plugin_api::FsEvent::Deleted { path } => {
                    vec![path.to_string()]
                }
                stilla_plugin_api::FsEvent::Moved { from, to } => {
                    vec![from.to_string(), to.to_string()]
                }
                _ => continue,
            };
            let libs: Vec<String> = KNOWN
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&ev.org)
                .map(|set| {
                    set.iter()
                        .filter(|l| {
                            paths
                                .iter()
                                .any(|p| p.starts_with(&format!("{}/", l.trim_end_matches('/'))))
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            for lib in libs {
                let key = (ev.org, lib.clone());
                if !pending
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(key.clone())
                {
                    continue;
                }
                let pending = pending.clone();
                let stilla = stilla.clone();
                ntex::rt::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                    pending
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&key);
                    if let (Ok(ws), Ok(path)) = (
                        stilla.workspaces.get_known(key.0).await,
                        VfsPath::parse(&key.1),
                    ) {
                        start_scan(ws, path);
                    }
                });
            }
        }
    });
}

impl Plugin for Media {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: "media",
            name: "Media",
            version: env!("CARGO_PKG_VERSION"),
            api: stilla_plugin_api::API_VERSION,
        }
    }

    fn register(&self, r: &mut Registrar) {
        streaming::register(r);
        r.file_handler(FileHandler {
            id: "media.library".into(),
            name: "Media library".into(),
            mimes: vec!["inode/x-stilla-media".into()],
            extensions: vec![],
            priority: 30,
            edits: false,
            immersive: true,
        })
        .file_handler(FileHandler {
            id: "media.ebook".into(),
            name: "eBook reader".into(),
            mimes: vec![],
            extensions: ebooks::extensions().map(str::to_owned).collect(),
            priority: 20,
            edits: false,
            immersive: false,
        })
        .file_handler(FileHandler {
            id: "media.player".into(),
            name: "Player".into(),
            mimes: vec!["video/*".into(), "audio/*".into()],
            extensions: names::VIDEO
                .iter()
                .chain(names::AUDIO)
                .map(|e| e.to_string())
                .collect(),
            priority: 10,
            edits: false,
            immersive: false,
        })
        .routes(|cfg| {
            cfg.route("/enable", web::post().to(enable));
            cfg.route("/disable", web::post().to(disable));
            cfg.route("/galleries", web::get().to(galleries));
            cfg.route("/library", web::get().to(library));
            cfg.route("/scan", web::post().to(rescan));
            cfg.route("/progress", web::post().to(post_progress));
            cfg.route("/last", web::get().to(last_played));
            cfg.route("/art", web::get().to(art));
            cfg.route("/ebook", web::get().to(ebooks::read));
            cfg.route("/item/metadata", web::get().to(manual::get));
            cfg.route("/item/metadata", web::post().to(manual::save));
            cfg.route("/item/icon", web::post().to(manual::upload));
            cfg.route("/hls/index.m3u8", web::get().to(hls_index));
            cfg.route("/hls/seg", web::get().to(hls_segment));
            cfg.route("/subs", web::get().to(subs));
            cfg.route("/tracks", web::get().to(get_tracks));
            cfg.route("/subs/search", web::get().to(subs_search));
            cfg.route("/subs/fetch", web::post().to(subs_fetch));
            cfg.route("/lyrics", web::get().to(get_lyrics));
            cfg.route("/prefs", web::get().to(get_prefs));
            cfg.route("/prefs", web::post().to(post_prefs));
            cfg.route("/artwork-crops", web::get().to(get_artwork_crops));
            cfg.route("/artwork-crop", web::post().to(post_artwork_crop));
            cfg.route("/services", web::get().to(get_services));
            cfg.route("/services", web::post().to(post_services));
            cfg.route("/ytdlp/cookies", web::post().to(post_ytdlp_cookies));
            cfg.route("/ytdlp/cookies", web::delete().to(delete_ytdlp_cookies));
            cfg.route("/match/search", web::get().to(match_search));
            cfg.route("/match", web::post().to(post_match));
            collections::routes(cfg);
            faces::routes(cfg);
            tags::routes(cfg);
            index::routes(cfg);
        })
        .ui(&UI);
    }

    fn init(&self, host: &HostContext) -> anyhow::Result<()> {
        watch_changes(host.stilla.clone());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn watched_near_the_end() {
        assert!(
            !super::near_end(3.0, 12.0),
            "a short clip is not watched at 3 s"
        );
        assert!(super::near_end(11.6, 12.0));
        assert!(super::near_end(5_380.0, 5_400.0), "credits");
        assert!(!super::near_end(2_000.0, 5_400.0));
    }

    #[test]
    fn netscape_cookies_have_lines() {
        let file = "# Netscape HTTP Cookie File\n\
                    #HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t0\tSID\tabc\n\
                    .example.org\tTRUE\t/\tFALSE\t0\ttest\t1\n";
        assert_eq!(super::cookie_lines(file), 2);
        assert_eq!(super::cookie_lines("# Netscape HTTP Cookie File\n"), 0);
        assert_eq!(super::cookie_lines("not a cookies file"), 0);
    }
}
