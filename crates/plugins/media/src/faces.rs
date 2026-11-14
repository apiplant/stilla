//! Face grouping for the Photos kind (doc 19, M4.5): clusters of photos
//! that contain the same person, built with InsightFace/ArcFace. A small
//! Python helper (embedded below) runs the ONNX model; the clusters are
//! stored in `p_media_people` / `p_media_faces` and surfaced in the Photos
//! UI as a "People" view plus a naming/tagging screen.

use std::collections::HashMap;
use std::path::PathBuf;

use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_plugin_api::{
    AppState, State, Workspace, error_response, host, path_param, query_param, request_workspace,
};

const SCRIPT: &str = include_str!("../python/faces.py");

#[derive(Debug, Deserialize)]
struct Cluster {
    photos: Vec<String>,
    #[serde(default)]
    centroid: Vec<f32>,
}

#[derive(Debug, Deserialize)]
struct DetectedFace {
    item: String,
    cluster: usize,
    /// x, y, width, height as fractions of the picture.
    #[serde(default)]
    bbox: Option<Vec<f32>>,
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0;
    let (mut na, mut nb) = (0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na <= 0.0 || nb <= 0.0 {
        return 0.0;
    }
    dot / (na.sqrt() * nb.sqrt())
}

#[derive(Debug, Deserialize)]
struct Output {
    #[serde(default)]
    clusters: Vec<Cluster>,
    #[serde(default)]
    faces: Vec<DetectedFace>,
}

fn bbox_json(bbox: &Option<Vec<f32>>) -> serde_json::Value {
    match bbox {
        Some(b) if b.len() == 4 => json!(b),
        _ => serde_json::Value::Null,
    }
}

/// Run face detection/clustering for a photos library and store the result.
/// Best-effort: any failure is logged and leaves the previous clusters.
pub async fn detect(ws: &Workspace, library: &str, items: &[(String, PathBuf)]) {
    if items.is_empty() {
        return;
    }
    // Always rewrite the helper: a stale copy in /tmp would otherwise shadow
    // every improvement to the embedded script.
    let script_path = std::env::temp_dir().join("stilla-faces.py");
    if tokio::fs::write(&script_path, SCRIPT).await.is_err() {
        tracing::warn!("could not write the face helper");
        return;
    }
    // Build input JSON: item id -> host path.
    let input: Vec<serde_json::Value> = items
        .iter()
        .map(|(id, p)| json!({ "id": id, "path": p.to_string_lossy() }))
        .collect();
    let input_path = std::env::temp_dir().join("stilla-faces-input.json");
    if tokio::fs::write(&input_path, serde_json::to_vec(&input).unwrap_or_default())
        .await
        .is_err()
    {
        return;
    }
    let db = &host().files.db;
    let org = ws.org;
    // Run the helper.
    let out = tokio::process::Command::new("python3")
        .arg(&script_path)
        .arg(&input_path)
        .kill_on_drop(true)
        .output()
        .await;
    let Ok(out) = out else {
        tracing::warn!("face helper failed to spawn");
        return;
    };
    if !out.status.success() {
        tracing::warn!(
            "face helper failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    let parsed: Output = match serde_json::from_slice(&out.stdout) {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!(error = %e, "face helper bad output");
            return;
        }
    };
    if parsed.faces.is_empty() && !parsed.clusters.is_empty() {
        // Older helper shape: clusters only, no boxes. Still worth storing.
        tracing::debug!("face helper returned no boxes");
    }
    // Who was already here, with their names and centroids, so a rescan can
    // recognise them instead of starting over.
    let previous: Vec<(String, Option<String>, Vec<f32>)> = db
        .query(
            "SELECT DISTINCT p.id::text AS id, p.name, p.centroid \
             FROM p_media_people p JOIN p_media_faces f ON f.person = p.id \
             WHERE p.org = $1::uuid AND f.org = $1::uuid AND f.library = $2",
            &[json!(org), json!(library)],
        )
        .await
        .unwrap_or_default()
        .iter()
        .map(|r| {
            let centroid = r["centroid"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_f64().map(|f| f as f32))
                        .collect()
                })
                .unwrap_or_default();
            (
                r["id"].as_str().unwrap_or("").to_string(),
                r["name"].as_str().map(str::to_string),
                centroid,
            )
        })
        .filter(|(id, _, _)| !id.is_empty())
        .collect();
    let _ = db
        .execute(
            "DELETE FROM p_media_faces WHERE org = $1::uuid AND library = $2",
            &[json!(org), json!(library)],
        )
        .await;
    let mut used: Vec<bool> = vec![false; previous.len()];
    let mut person_of: Vec<String> = Vec::with_capacity(parsed.clusters.len());
    for cluster in &parsed.clusters {
        if cluster.photos.is_empty() {
            person_of.push(String::new());
            continue;
        }
        // Same face group as an earlier scan? Reuse its row so the name stays.
        let mut same = None;
        if !cluster.centroid.is_empty() {
            let mut best = 0.0f32;
            for (i, (_, _, c)) in previous.iter().enumerate() {
                if used[i] {
                    continue;
                }
                let sim = cosine(&cluster.centroid, c);
                if sim > best {
                    best = sim;
                    same = Some(i);
                }
            }
            if best < 0.5 {
                same = None;
            }
        }
        let person_id = match same {
            Some(i) => {
                used[i] = true;
                previous[i]
                    .0
                    .parse()
                    .unwrap_or_else(|_| uuid::Uuid::new_v4())
            }
            None => uuid::Uuid::new_v4(),
        };
        let centroid = json!(cluster.centroid);
        let written = if same.is_some() {
            db.execute(
                "UPDATE p_media_people SET centroid = $2::jsonb, updated_at = now() WHERE org = $1::uuid AND id = $3::uuid",
                &[json!(org), centroid, json!(person_id)],
            )
            .await
        } else {
            db.execute(
                "INSERT INTO p_media_people (id, org, name, centroid) VALUES ($1::uuid, $2::uuid, $3, $4::jsonb) \
                 ON CONFLICT (id) DO NOTHING",
                &[
                    json!(person_id),
                    json!(org),
                    json!(Option::<String>::None),
                    centroid,
                ],
            )
            .await
        };
        if let Err(e) = written {
            tracing::warn!(org = %org, library = %library, error = %e, "could not store a person");
        }
        person_of.push(person_id.to_string());
    }
    // One row per face, with the box the UI highlights.
    for face in &parsed.faces {
        let Some(person) = person_of.get(face.cluster).filter(|p| !p.is_empty()) else {
            continue;
        };
        let _ = db
            .execute(
                "INSERT INTO p_media_faces (id, org, library, item, person, bbox) \
                 VALUES ($1::uuid, $2::uuid, $3, $4, $5::uuid, $6::jsonb)",
                &[
                    json!(uuid::Uuid::new_v4()),
                    json!(org),
                    json!(library),
                    json!(face.item),
                    json!(person),
                    bbox_json(&face.bbox),
                ],
            )
            .await
            .map_err(|e| {
                tracing::warn!(org = %org, library = %library, item = %face.item, error = %e, "could not store a face")
            });
    }
    // A library with no faces at all still needs its people cleared. Forget
    // every person of this workspace with no face left, or each failed scan
    // leaves a trail of empty "Unnamed person" rows behind.
    let _ = db
        .execute(
            "DELETE FROM p_media_people p WHERE p.org = $1::uuid \
             AND NOT EXISTS (SELECT 1 FROM p_media_faces f WHERE f.person = p.id)",
            &[json!(org)],
        )
        .await
        .map_err(|e| tracing::warn!(org = %org, error = %e, "could not forget a person"));
    tracing::info!(
        org = %org,
        library = %library,
        people = parsed.clusters.len(),
        faces = parsed.faces.len(),
        "face grouping done"
    );
}

/// People in a library: id, name, avatar, every photo, and the boxes of that
/// person's face so the UI can point at who it means and let the user pick
/// which face is the avatar.
pub async fn people(ws: &Workspace, library: &str) -> serde_json::Value {
    let db = &host().files.db;
    let org = ws.org;
    let rows = db
        .query(
            "SELECT p.id::text AS person, p.name, p.avatar, f.item, f.bbox \
             FROM p_media_people p JOIN p_media_faces f ON f.person = p.id \
             WHERE p.org = $1::uuid AND f.org = $1::uuid AND f.library = $2 \
             ORDER BY p.id, f.item",
            &[json!(org), json!(library)],
        )
        .await
        .unwrap_or_default();
    struct Entry {
        name: Option<String>,
        avatar: serde_json::Value,
        photos: Vec<String>,
        faces: Vec<serde_json::Value>,
        covers: Vec<serde_json::Value>,
    }
    let mut map: HashMap<String, Entry> = HashMap::new();
    for r in rows {
        let person = r["person"].as_str().unwrap_or("").to_string();
        if person.is_empty() {
            continue;
        }
        let name = r["name"].as_str().map(str::to_string);
        let item = r["item"].as_str().unwrap_or("").to_string();
        let bbox = r["bbox"].clone();
        let e = map.entry(person).or_insert_with(|| Entry {
            name: name.clone(),
            avatar: r["avatar"].clone(),
            photos: Vec::new(),
            faces: Vec::new(),
            covers: Vec::new(),
        });
        if e.photos.contains(&item) {
            continue;
        }
        e.photos.push(item.clone());
        if !bbox.is_null() {
            e.faces.push(json!({ "item": item, "bbox": bbox }));
            if e.covers.len() < 4 {
                e.covers.push(json!({ "item": item, "bbox": bbox }));
            }
        }
    }
    let mut backfill: Vec<(String, serde_json::Value)> = Vec::new();
    for (id, e) in map.iter_mut() {
        // No avatar yet? Use the biggest face: the clearest shot of them.
        if e.avatar.is_null()
            && let Some(best) = e
                .faces
                .iter()
                .max_by(|a, b| face_area(a).total_cmp(&face_area(b)))
        {
            e.avatar = best.clone();
            backfill.push((id.clone(), best.clone()));
        }
    }
    for (id, avatar) in backfill {
        let _ = db
            .execute(
                "UPDATE p_media_people SET avatar = $2::jsonb, updated_at = now() \
                 WHERE org = $1::uuid AND id = $3::uuid AND avatar IS NULL",
                &[json!(org), avatar, json!(id)],
            )
            .await;
    }
    let mut out = Vec::new();
    for (id, e) in map {
        out.push(json!({
            "id": id,
            "name": e.name,
            "avatar": e.avatar,
            "photos": e.photos,
            "faces": e.faces,
            "covers": e.covers,
        }));
    }
    // Named first, then the biggest groups.
    out.sort_by(|a, b| {
        let key = |v: &serde_json::Value| {
            (
                v["name"].is_null() as u8,
                -(v["photos"].as_array().map(Vec::len).unwrap_or(0) as i64),
            )
        };
        key(a).cmp(&key(b))
    });
    json!({ "people": out })
}

/// Rename a person cluster.
pub async fn name_person(ws: &Workspace, person: &str, name: &str) -> serde_json::Value {
    let db = &host().files.db;
    let _ = db
        .execute(
            "UPDATE p_media_people SET name = $2, updated_at = now() WHERE org = $1::uuid AND id = $3::uuid",
            &[json!(ws.org), json!(name), json!(person)],
        )
        .await;
    json!({ "ok": true })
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

async fn people_route(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    let people = people(&ws, path.as_str()).await;
    HttpResponse::Ok().json(&people)
}

#[derive(Deserialize)]
struct NameBody {
    #[serde(default)]
    path: String,
    person: String,
    name: String,
}

async fn name_route(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<NameBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    if let Err(error) = crate::check_gallery(&ws, &caller, &body.path).await {
        return error_response(error);
    }
    let _ = name_person(&ws, &body.person, &body.name).await;
    HttpResponse::Ok().json(&people(&ws, &body.path).await)
}

/// How much of a picture one face takes up, to pick the clearest avatar.
fn face_area(face: &serde_json::Value) -> f32 {
    let b = &face["bbox"];
    let n = |i: usize| b[i].as_f64().unwrap_or(0.0) as f32;
    n(2) * n(3)
}

/// Who is in one photo, with the box of each face.
async fn of_route(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    let item = query_param(&req, "item").unwrap_or_default();
    let rows = host()
        .files
        .db
        .query(
            "SELECT p.id::text AS id, p.name, f.bbox \
             FROM p_media_faces f JOIN p_media_people p ON p.id = f.person \
             WHERE f.org = $1::uuid AND f.library = $2 AND f.item = $3 \
             ORDER BY p.name NULLS LAST, f.bbox",
            &[json!(ws.org), json!(path), json!(item)],
        )
        .await
        .unwrap_or_default();
    let mut seen = Vec::new();
    let mut people = Vec::new();
    for r in rows {
        let id = r["id"].as_str().unwrap_or("").to_string();
        if id.is_empty() || seen.contains(&id) {
            continue;
        }
        seen.push(id.clone());
        people.push(json!({ "id": id, "name": r["name"], "bbox": r["bbox"] }));
    }
    HttpResponse::Ok().json(&json!({ "people": people }))
}

/// Choose which detected face is a person's avatar. The face must be one of
/// theirs, so the avatar always points at the right box.
#[derive(Deserialize)]
struct AvatarBody {
    path: String,
    person: String,
    item: String,
    #[serde(default)]
    bbox: Option<Vec<f32>>,
}

async fn avatar_route(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<AvatarBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    if let Err(error) = crate::check_gallery(&ws, &caller, &body.path).await {
        return error_response(error);
    }
    let avatar = json!({ "item": body.item, "bbox": bbox_json(&body.bbox) });
    let _ = host()
        .files
        .db
        .execute(
            "UPDATE p_media_people SET avatar = $2::jsonb, updated_at = now() \
             WHERE org = $1::uuid AND id = $3::uuid \
               AND EXISTS (SELECT 1 FROM p_media_faces f \
                           WHERE f.person = p_media_people.id AND f.org = $1::uuid \
                             AND f.library = $4 AND f.item = $5)",
            &[
                json!(ws.org),
                avatar,
                json!(body.person),
                json!(body.path),
                json!(body.item),
            ],
        )
        .await;
    HttpResponse::Ok().json(&people(&ws, &body.path).await)
}

pub fn routes(cfg: &mut web::ServiceConfig<stilla_plugin_api::Shared>) {
    cfg.route("/people", web::get().to(people_route));
    cfg.route("/people/of", web::get().to(of_route));
    cfg.route("/people/name", web::post().to(name_route));
    cfg.route("/people/avatar", web::post().to(avatar_route));
    cfg.route("/people/assign", web::post().to(assign_route));
    cfg.route("/people/unassign", web::post().to(unassign_route));
    cfg.route("/people/merge", web::post().to(merge_route));
    cfg.route("/people/forget", web::post().to(forget_route));
}

#[derive(Deserialize)]
struct AssignBody {
    path: String,
    person: String,
    item: String,
    #[serde(default)]
    bbox: Option<Vec<f32>>,
}

async fn assign_route(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<AssignBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    if let Err(error) = crate::check_gallery(&ws, &caller, &body.path).await {
        return error_response(error);
    }
    let path = body.path.clone();
    let _ = host()
        .files
        .db
        .execute(
            "INSERT INTO p_media_faces (id, org, library, item, person, bbox) \
             VALUES ($1::uuid, $2::uuid, $3, $4, $5::uuid, $6::jsonb)",
            &[
                json!(uuid::Uuid::new_v4()),
                json!(ws.org),
                json!(path),
                json!(body.item),
                json!(body.person),
                bbox_json(&body.bbox),
            ],
        )
        .await;
    let v = people(&ws, &path).await;
    HttpResponse::Ok().json(&v)
}

#[derive(Deserialize)]
struct UnassignBody {
    path: String,
    item: String,
    /// Only drop this person's tag; without it, every tag on the photo goes.
    #[serde(default)]
    person: Option<String>,
}

async fn unassign_route(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<UnassignBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    if let Err(error) = crate::check_gallery(&ws, &caller, &body.path).await {
        return error_response(error);
    }
    let sql = if body.person.is_some() {
        "DELETE FROM p_media_faces WHERE org = $1::uuid AND library = $2 AND item = $3 AND person = $4::uuid"
    } else {
        "DELETE FROM p_media_faces WHERE org = $1::uuid AND library = $2 AND item = $3"
    };
    let mut params = vec![json!(ws.org), json!(body.path), json!(body.item)];
    if let Some(person) = &body.person {
        params.push(json!(person));
    }
    let _ = host().files.db.execute(sql, &params).await;
    let v = people(&ws, &body.path).await;
    HttpResponse::Ok().json(&v)
}

#[derive(Deserialize)]
struct MergeBody {
    from: String,
    to: String,
}

async fn merge_route(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<MergeBody>,
) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let _ = host()
        .files
        .db
        .execute(
            "UPDATE p_media_faces SET person = $2::uuid WHERE org = $1::uuid AND person = $3::uuid",
            &[json!(ws.org), json!(body.to), json!(body.from)],
        )
        .await;
    let _ = host()
        .files
        .db
        .execute(
            "DELETE FROM p_media_people WHERE org = $1::uuid AND id = $2::uuid",
            &[json!(ws.org), json!(body.from)],
        )
        .await;
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

#[derive(Deserialize)]
struct ForgetBody {
    path: String,
    person: String,
}

/// Drop a person and every tag that pointed at them.
async fn forget_route(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<ForgetBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    if let Err(error) = crate::check_gallery(&ws, &caller, &body.path).await {
        return error_response(error);
    }
    let _ = host()
        .files
        .db
        .execute(
            "DELETE FROM p_media_people WHERE org = $1::uuid AND id = $2::uuid",
            &[json!(ws.org), json!(body.person)],
        )
        .await;
    let v = people(&ws, &body.path).await;
    HttpResponse::Ok().json(&v)
}
