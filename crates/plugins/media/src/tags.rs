//! What a photo shows (doc 19, M4.5): a local vision model (Florence-2) writes
//! a handful of tags and one sentence per picture, kept in
//! `p_media_photo_tags` with a Postgres full-text index so "dog on a beach"
//! finds it later.
//!
//! Florence-2 runs on the machine itself (no cloud, no LLM): the model is
//! downloaded from HuggingFace on first use and cached. The large variant is
//! used when a GPU is present, the base (small) one otherwise; the user can
//! pick either and trigger the download from the People screen.

use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Mutex;
use tokio::io::AsyncBufReadExt;

use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::{Value, json};
use stilla_plugin_api::{
    AppState, State, Workspace, error_response, host, path_param, query_param, request_workspace,
};

use crate::photo_files;

const SCRIPT: &str = include_str!("../python/tag.py");

/// Size -> model id is handled in the python helper; here we just store the
/// choice and ask the helper which device it will use.
#[derive(Clone)]
struct TaggerCfg {
    size: String,
    enabled: bool,
}

async fn config(ws: &Workspace) -> Option<TaggerCfg> {
    let row = host()
        .files
        .db
        .query(
            "SELECT size, enabled FROM p_media_tagger WHERE org = $1::uuid",
            &[json!(ws.org)],
        )
        .await
        .ok()
        .and_then(|rows| rows.into_iter().next());
    let size = row
        .as_ref()
        .and_then(|r| r["size"].as_str())
        .unwrap_or("")
        .to_string();
    let enabled = row
        .as_ref()
        .and_then(|r| r["enabled"].as_bool())
        .unwrap_or(true);
    if !enabled {
        return None;
    }
    let size = if size.is_empty() {
        // Default: large on a GPU, base otherwise.
        if gpu_available().await {
            "large".to_string()
        } else {
            "base".to_string()
        }
    } else {
        size
    };
    Some(TaggerCfg { size, enabled })
}

/// Find a python that can run Florence-2 (torch + transformers + flash_attn).
fn python_bin() -> String {
    static CACHE: Mutex<Option<String>> = Mutex::new(None);
    if let Some(v) = CACHE.lock().unwrap().clone() {
        return v;
    }
    let candidates: Vec<String> = std::env::var("STILLA_PYTHON")
        .ok()
        .into_iter()
        .chain(
            [
                "/home/framp/.pyenv/versions/3.10.6/bin/python",
                "python3",
                "python",
            ]
            .into_iter()
            .map(str::to_string),
        )
        .collect();
    let mut chosen = "python3".to_string();
    for c in candidates {
        let ok = std::process::Command::new(&c)
            .args(["-c", "import torch, transformers, flash_attn"])
            .env("LD_LIBRARY_PATH", cuda_lib_path())
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if ok {
            chosen = c;
            break;
        }
    }
    *CACHE.lock().unwrap() = Some(chosen.clone());
    chosen
}

fn cuda_lib_path() -> String {
    // torch needs its matching CUDA runtime; prefer the one that ships with
    // the python we picked, then the system cuda.
    let mut parts = Vec::new();
    parts.push(
        "/home/framp/.pyenv/versions/3.10.6/lib/python3.10/site-packages/nvidia/cuda_runtime/lib"
            .to_string(),
    );
    parts.push("/opt/cuda/lib64".to_string());
    if let Ok(p) = std::env::var("LD_LIBRARY_PATH") {
        parts.push(p);
    }
    parts.join(":")
}

async fn gpu_available() -> bool {
    let out = tokio::process::Command::new(python_bin())
        .arg("-c")
        .arg("import torch; print('1' if torch.cuda.is_available() else '0')")
        .env("LD_LIBRARY_PATH", cuda_lib_path())
        .output()
        .await;
    match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim() == "1",
        _ => false,
    }
}

/// Run the helper in a given mode and capture stdout.
async fn run_helper(args: &[&str]) -> Result<String, String> {
    let out = tokio::process::Command::new(python_bin())
        .args(args)
        .env("LD_LIBRARY_PATH", cuda_lib_path())
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Tag every picture of a library that has no tags yet.
pub async fn tag_all(ws: &Workspace, library: &str, items: &[(String, PathBuf)]) {
    let Some(cfg) = config(ws).await else {
        return;
    };
    if items.is_empty() {
        return;
    }
    let db = &host().files.db;
    let done: HashSet<String> = db
        .query(
            "SELECT item FROM p_media_photo_tags WHERE org = $1::uuid AND library = $2 \
             AND (coalesce(array_length(tags, 1), 0) > 0 OR description <> '')",
            &[json!(ws.org), json!(library)],
        )
        .await
        .unwrap_or_default()
        .iter()
        .filter_map(|r| r["item"].as_str().map(str::to_string))
        .collect();
    let todo: Vec<(String, PathBuf)> = items
        .iter()
        .filter(|(id, _)| !done.contains(id))
        .cloned()
        .collect();
    if todo.is_empty() {
        return;
    }
    // Cap a run so a huge library does not block forever.
    let todo = if todo.len() > 250 {
        todo[..250].to_vec()
    } else {
        todo
    };

    // Write input JSON for the helper.
    let input: Vec<Value> = todo
        .iter()
        .map(|(id, p)| json!({ "id": id, "path": p.to_string_lossy() }))
        .collect();
    let input_path = std::env::temp_dir().join("stilla-tags-input.json");
    if tokio::fs::write(&input_path, serde_json::to_vec(&input).unwrap_or_default())
        .await
        .is_err()
    {
        return;
    }
    let script_path = std::env::temp_dir().join("stilla-tag.py");
    if tokio::fs::write(&script_path, SCRIPT).await.is_err() {
        return;
    }
    let out = tokio::process::Command::new(python_bin())
        .arg(&script_path)
        .arg(&input_path)
        .arg(&cfg.size)
        .env("LD_LIBRARY_PATH", cuda_lib_path())
        .output()
        .await;
    let Ok(out) = out else {
        tracing::warn!("tag helper failed to spawn");
        return;
    };
    if !out.status.success() {
        tracing::warn!(
            "tag helper failed: {}",
            String::from_utf8_lossy(&out.stderr)
                .chars()
                .take(500)
                .collect::<String>()
        );
        return;
    }
    let parsed: Value = match serde_json::from_slice(&out.stdout) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(error = %e, "tag helper bad output");
            return;
        }
    };
    let mut n = 0usize;
    if let Some(results) = parsed["results"].as_array() {
        for r in results {
            let id = r["id"].as_str().unwrap_or("");
            if id.is_empty() {
                continue;
            }
            let tags: Vec<String> = r["tags"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let description = r["description"].as_str().unwrap_or("").to_string();
            if tags.is_empty() && description.is_empty() {
                continue;
            }
            let res = db
                .execute(
                    "INSERT INTO p_media_photo_tags (id, org, library, item, tags, description, model, tsv) \
                     VALUES ($1::uuid, $2::uuid, $3, $4, $5::jsonb, $6, $7, \
                             to_tsvector('simple', (SELECT coalesce(string_agg(v, ' '), '') FROM jsonb_array_elements_text($5::jsonb) v) || ' ' || $6::text)) \
                     ON CONFLICT (org, library, item) DO UPDATE SET tags = EXCLUDED.tags, \
                     description = EXCLUDED.description, model = EXCLUDED.model, tsv = EXCLUDED.tsv, \
                     updated_at = now()",
                    &[
                        json!(uuid::Uuid::new_v4()),
                        json!(ws.org),
                        json!(library),
                        json!(id),
                        json!(tags),
                        json!(description),
                        json!(format!("florence-2-{}", cfg.size)),
                    ],
                )
                .await;
            if let Err(e) = res {
                tracing::warn!(org = %ws.org, library = %library, item = %id, error = %e, "could not store photo tags");
            } else {
                n += 1;
            }
        }
    }
    if n > 0 {
        tracing::info!(library = %library, photos = n, "photo tagging done");
    }
}

/// Tags and sentence for one picture.
pub async fn of(ws: &Workspace, library: &str, item: &str) -> Value {
    let row = host()
        .files
        .db
        .query(
            "SELECT tags, description, model FROM p_media_photo_tags \
             WHERE org = $1::uuid AND library = $2 AND item = $3",
            &[json!(ws.org), json!(library), json!(item)],
        )
        .await
        .ok()
        .and_then(|rows| rows.into_iter().next());
    match row {
        Some(r) => json!({
            "tags": r["tags"].as_array().cloned().unwrap_or_default(),
            "description": r["description"].as_str().unwrap_or(""),
            "model": r["model"],
        }),
        None => json!({ "tags": [], "description": "" }),
    }
}

/// Full-text search over tags and descriptions; item ids, best match first.
pub async fn search(ws: &Workspace, library: &str, q: &str) -> Vec<String> {
    let q = q.trim();
    if q.is_empty() {
        return Vec::new();
    }
    host()
        .files
        .db
        .query(
            "SELECT item FROM p_media_photo_tags \
             WHERE org = $1::uuid AND library = $2 \
               AND tsv @@ websearch_to_tsquery('simple', $3) \
             ORDER BY ts_rank(tsv, websearch_to_tsquery('simple', $3)) DESC, item LIMIT 500",
            &[json!(ws.org), json!(library), json!(q)],
        )
        .await
        .unwrap_or_default()
        .iter()
        .filter_map(|r| r["item"].as_str().map(str::to_string))
        .collect()
}

/// The words that appear most, for a tag bar: [["dog", 42], ...].
pub async fn cloud(ws: &Workspace, library: &str) -> Vec<(String, i64)> {
    host()
        .files
        .db
        .query(
            "SELECT t AS tag, count(*) AS n FROM p_media_photo_tags, jsonb_array_elements_text(tags) AS t \
             WHERE org = $1::uuid AND library = $2 \
             GROUP BY t ORDER BY n DESC, t LIMIT 48",
            &[json!(ws.org), json!(library)],
        )
        .await
        .unwrap_or_default()
        .iter()
        .filter_map(|r| {
            Some((
                r["tag"].as_str()?.to_string(),
                r["n"].as_i64().unwrap_or(0),
            ))
        })
        .collect()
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

async fn tags_route(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    let item = query_param(&req, "item").unwrap_or_default();
    if item.is_empty() {
        let tags = cloud(&ws, path.as_str())
            .await
            .into_iter()
            .map(|(t, n)| json!({ "tag": t, "count": n }))
            .collect::<Vec<_>>();
        return HttpResponse::Ok().json(&json!({ "tags": tags }));
    }
    HttpResponse::Ok().json(&of(&ws, path.as_str(), &item).await)
}

async fn tags_search_route(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    let q = query_param(&req, "q").unwrap_or_default();
    let items = search(&ws, path.as_str(), &q).await;
    HttpResponse::Ok().json(&json!({ "items": items }))
}

#[derive(Deserialize)]
struct TagBody {
    path: String,
    #[serde(default)]
    again: bool,
}

async fn tag_route(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<TagBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    if let Err(error) = crate::check_gallery(&ws, &caller, &body.path).await {
        return error_response(error);
    }
    if body.again {
        let _ = host()
            .files
            .db
            .execute(
                "DELETE FROM p_media_photo_tags WHERE org = $1::uuid AND library = $2",
                &[json!(ws.org), json!(body.path)],
            )
            .await;
    }
    let ws2 = ws.clone();
    let path = body.path.clone();
    ntex::rt::spawn(async move {
        let Ok(vp) = stilla_plugin_api::VfsPath::parse(&path) else {
            return;
        };
        let photos = photo_files(&ws2, &vp).await;
        tag_all(&ws2, &path, &photos).await;
    });
    HttpResponse::Ok().json(&json!({ "ok": true, "started": true }))
}

// Florence-2 settings.
async fn tagger_route(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let row = host()
        .files
        .db
        .query(
            "SELECT size, enabled FROM p_media_tagger WHERE org = $1::uuid",
            &[json!(ws.org)],
        )
        .await
        .unwrap_or_default()
        .into_iter()
        .next();
    let gpu = gpu_available().await;
    let size = row
        .as_ref()
        .and_then(|r| r["size"].as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| if gpu { "large".into() } else { "base".into() });
    let enabled = row
        .as_ref()
        .and_then(|r| r["enabled"].as_bool())
        .unwrap_or(true);
    // Is the model cached?
    let cached = run_helper(&["--check", &size]).await.ok();
    let is_cached = cached
        .as_deref()
        .and_then(|s| serde_json::from_str::<Value>(s.trim()).ok())
        .and_then(|v| v["cached"].as_bool())
        .unwrap_or(false);
    HttpResponse::Ok().json(&json!({
        "size": size,
        "enabled": enabled,
        "gpu": gpu,
        "cached": is_cached,
        "python": python_bin(),
    }))
}

#[derive(Deserialize)]
struct TaggerBody {
    #[serde(default)]
    size: String,
    #[serde(default = "yes")]
    enabled: bool,
}
fn yes() -> bool {
    true
}

async fn set_tagger_route(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<TaggerBody>,
) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let size = if body.size.trim().is_empty() {
        if gpu_available().await {
            "large"
        } else {
            "base"
        }
    } else {
        body.size.trim()
    };
    let res = host()
        .files
        .db
        .execute(
            "INSERT INTO p_media_tagger (org, size, enabled) VALUES ($1::uuid, $2, $3::boolean) \
             ON CONFLICT (org) DO UPDATE SET size = EXCLUDED.size, enabled = EXCLUDED.enabled, updated_at = now()",
            &[json!(ws.org), json!(size), json!(body.enabled)],
        )
        .await;
    if let Err(e) = res {
        tracing::warn!(org = %ws.org, error = %e, "could not save tagger settings");
    }
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

// Download progress state (process-global).
static DL_STATE: Mutex<Option<Value>> = Mutex::new(None);

async fn tagger_download_route(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    // Resolve the size to download.
    let size = host()
        .files
        .db
        .query(
            "SELECT size FROM p_media_tagger WHERE org = $1::uuid",
            &[json!(ws.org)],
        )
        .await
        .ok()
        .and_then(|rows| rows.into_iter().next())
        .and_then(|r| r["size"].as_str().map(str::to_string))
        .unwrap_or_else(|| "base".to_string());
    let size = if size.is_empty() {
        "base".to_string()
    } else {
        size
    };
    *DL_STATE.lock().unwrap() = Some(
        json!({ "size": size, "state": "downloading", "progress": 0.0, "message": "starting" }),
    );
    let size2 = size.clone();
    ntex::rt::spawn(async move {
        let script_path = std::env::temp_dir().join("stilla-tag.py");
        let _ = tokio::fs::write(&script_path, SCRIPT).await;
        let mut child = match tokio::process::Command::new(python_bin())
            .arg(&script_path)
            .arg("--download")
            .arg(&size2)
            .env("LD_LIBRARY_PATH", cuda_lib_path())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                *DL_STATE.lock().unwrap() = Some(
                    json!({ "size": size2, "state": "error", "progress": 0.0, "message": e.to_string() }),
                );
                return;
            }
        };
        if let Some(stdout) = child.stdout.take() {
            let reader = tokio::io::BufReader::new(stdout);
            let mut lines = reader.lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let line = line.trim().to_string();
                if line.starts_with("PROGRESS") {
                    let mut parts = line.splitn(3, ' ');
                    let _ = parts.next();
                    let frac: f64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                    let msg = parts.next().unwrap_or("").to_string();
                    *DL_STATE.lock().unwrap() = Some(
                        json!({ "size": size2, "state": "downloading", "progress": frac, "message": msg }),
                    );
                } else if line == "READY" {
                    *DL_STATE.lock().unwrap() = Some(
                        json!({ "size": size2, "state": "ready", "progress": 1.0, "message": "ready" }),
                    );
                }
            }
        }
        let status = child.wait().await;
        if !status.map(|s| s.success()).unwrap_or(false) {
            let mut st = DL_STATE.lock().unwrap().clone().unwrap_or(json!({}));
            st["state"] = json!("error");
            if st.get("message").is_none() {
                st["message"] = json!("download failed");
            }
            *DL_STATE.lock().unwrap() = Some(st);
        } else {
            let mut st = DL_STATE.lock().unwrap().clone().unwrap_or(json!({}));
            if st.get("state").and_then(|v| v.as_str()) != Some("ready") {
                st["state"] = json!("ready");
                st["progress"] = json!(1.0);
                *DL_STATE.lock().unwrap() = Some(st);
            }
        }
    });
    HttpResponse::Ok().json(&json!({ "ok": true, "started": true }))
}

async fn tagger_status_route(_state: State<AppState>, _req: HttpRequest) -> HttpResponse {
    let st = DL_STATE
        .lock()
        .unwrap()
        .clone()
        .unwrap_or(json!({ "state": "idle" }));
    HttpResponse::Ok().json(&st)
}

pub fn routes(cfg: &mut web::ServiceConfig<stilla_plugin_api::Shared>) {
    cfg.route("/tags", web::get().to(tags_route));
    cfg.route("/tags/search", web::get().to(tags_search_route));
    cfg.route("/tags/run", web::post().to(tag_route));
    cfg.route("/tagger", web::get().to(tagger_route));
    cfg.route("/tagger", web::post().to(set_tagger_route));
    cfg.route("/tagger/download", web::post().to(tagger_download_route));
    cfg.route("/tagger/status", web::get().to(tagger_status_route));
}
