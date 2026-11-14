//! Resumable uploads (doc 02), in the shape of tus without its headers:
//!
//! ```text
//! POST   /api/fs/uploads        {path, size, overwrite, parents} → {id, offset: 0}
//! GET    /api/fs/uploads/{id}   → {id, path, size, offset}
//! PATCH  /api/fs/uploads/{id}   Upload-Offset: n, body = next bytes → {offset, file?}
//! DELETE /api/fs/uploads/{id}
//! ```
//!
//! The bytes collect in the workspace's internal directory; the last PATCH
//! moves them into place through [`stilla_platform::Files::adopt`], so a
//! finished upload is versioned like any write. An interrupted PATCH keeps
//! what arrived, and the client asks for the offset and goes on from there.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;

use ntex::web::{self, HttpRequest, HttpResponse};
use serde::{Deserialize, Serialize};
use serde_json::json;
use stilla_core::{Error, VfsPath};
use stilla_plugin_api::{AppState, State, Workspace};
use stilla_vfs::WriteOpts;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::fs::{actor, fail, workspace};

/// Uploads with a PATCH in flight: a second one at the same time is refused.
static BUSY: Mutex<Option<HashSet<Uuid>>> = Mutex::new(None);

struct Busy(Uuid);

impl Busy {
    fn take(id: Uuid) -> Option<Busy> {
        let mut busy = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        busy.get_or_insert_with(HashSet::new)
            .insert(id)
            .then_some(Busy(id))
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        if let Some(set) = BUSY.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            set.remove(&self.0);
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Upload {
    id: Uuid,
    path: VfsPath,
    size: u64,
    user: Option<Uuid>,
    overwrite: bool,
    parents: bool,
}

fn dir(ws: &Workspace) -> PathBuf {
    ws.fs.root().join(stilla_core::INTERNAL_DIR).join("uploads")
}

async fn load(ws: &Workspace, id: Uuid, user: Option<Uuid>) -> Result<Upload, Error> {
    let raw = tokio::fs::read(dir(ws).join(format!("{id}.json")))
        .await
        .map_err(|_| Error::NotFound(format!("upload {id}")))?;
    let upload: Upload =
        serde_json::from_slice(&raw).map_err(|e| Error::Io(std::io::Error::other(e)))?;
    // Somebody else's upload is not there for you.
    if upload.user != user {
        return Err(Error::NotFound(format!("upload {id}")));
    }
    Ok(upload)
}

async fn offset(ws: &Workspace, id: Uuid) -> u64 {
    tokio::fs::metadata(dir(ws).join(format!("{id}.part")))
        .await
        .map(|m| m.len())
        .unwrap_or(0)
}

fn opts(upload: &Upload) -> WriteOpts {
    WriteOpts {
        create_only: !upload.overwrite,
        create_parents: upload.parents,
        ..Default::default()
    }
}

async fn forget(ws: &Workspace, id: Uuid) {
    let _ = tokio::fs::remove_file(dir(ws).join(format!("{id}.json"))).await;
    let _ = tokio::fs::remove_file(dir(ws).join(format!("{id}.part"))).await;
}

#[derive(Deserialize)]
pub struct CreateBody {
    path: VfsPath,
    size: u64,
    #[serde(default)]
    overwrite: bool,
    #[serde(default)]
    parents: bool,
}

pub async fn create(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<CreateBody>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    if let Some(max) = crate::max_upload_bytes()
        && body.size > max
    {
        return fail(Error::TooLarge(format!("the limit is {max} bytes")));
    }
    try_or!(
        crate::fs::allowed(
            &caller,
            &ws,
            &body.path,
            stilla_plugin_api::access::Access::Write
        )
        .await
    );
    vfs!(stilla_plugin_api::mounts::refuse_writes(&ws, &body.path).await);
    // Over quota: say so before any bytes move (what it replaces is given
    // back; the final move checks again).
    let replaces = match ws.fs.stat(&body.path).await {
        Ok(m) if m.kind == stilla_core::FileKind::File => m.size,
        _ => 0,
    };
    vfs!(
        stilla_plugin_api::host()
            .files
            .quota
            .check(ws.org, body.size as i64 - replaces as i64)
            .await
    );
    // Refuse now what would be refused at the end, before any bytes move.
    if !body.overwrite && vfs!(ws.fs.exists(&body.path).await) {
        return fail(Error::AlreadyExists(body.path.to_string()));
    }
    let upload = Upload {
        id: Uuid::new_v4(),
        path: body.path.clone(),
        size: body.size,
        user: caller.user_id(),
        overwrite: body.overwrite,
        parents: body.parents,
    };
    let dir = dir(&ws);
    vfs!(tokio::fs::create_dir_all(&dir).await);
    let json = serde_json::to_vec(&upload).unwrap_or_default();
    vfs!(tokio::fs::write(dir.join(format!("{}.json", upload.id)), json).await);
    vfs!(tokio::fs::write(dir.join(format!("{}.part", upload.id)), b"").await);
    if upload.size == 0 {
        return finish(&ws, &upload, &caller).await;
    }
    HttpResponse::Created().json(&json!({ "id": upload.id, "offset": 0, "size": upload.size }))
}

fn upload_id(req: &HttpRequest) -> Result<Uuid, HttpResponse> {
    req.match_info()
        .get("id")
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or_else(|| fail(Error::NotFound("upload".into())))
}

pub async fn status(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let id = try_or!(upload_id(&req));
    let upload = vfs!(load(&ws, id, caller.user_id()).await);
    HttpResponse::Ok().json(&json!({
        "id": id, "path": upload.path, "size": upload.size, "offset": offset(&ws, id).await,
    }))
}

pub async fn append(
    state: State<AppState>,
    req: HttpRequest,
    mut payload: web::types::Payload,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let id = try_or!(upload_id(&req));
    let upload = vfs!(load(&ws, id, caller.user_id()).await);
    let Some(_busy) = Busy::take(id) else {
        return fail(Error::AlreadyExists(format!(
            "upload {id} is already being written"
        )));
    };
    let current = offset(&ws, id).await;
    let claimed = req
        .headers()
        .get("upload-offset")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok());
    if claimed != Some(current) {
        return HttpResponse::Conflict().json(&json!({
            "error": "Upload-Offset does not match what the server has", "offset": current,
        }));
    }
    let mut part = vfs!(
        tokio::fs::OpenOptions::new()
            .append(true)
            .open(dir(&ws).join(format!("{id}.part")))
            .await
    );
    let mut at = current;
    while let Some(chunk) = payload.recv().await {
        let Ok(chunk) = chunk else {
            // Keep what arrived; the client resumes from the new offset.
            break;
        };
        if at + chunk.len() as u64 > upload.size {
            let _ = part.flush().await;
            return fail(Error::TooLarge(format!(
                "more bytes than the declared {}",
                upload.size
            )));
        }
        vfs!(part.write_all(&chunk).await);
        at += chunk.len() as u64;
    }
    vfs!(part.flush().await);
    vfs!(part.sync_data().await);
    drop(part);
    if at == upload.size {
        return finish(&ws, &upload, &caller).await;
    }
    HttpResponse::Ok().json(&json!({ "offset": at }))
}

async fn finish(
    ws: &Workspace,
    upload: &Upload,
    caller: &stilla_plugin_api::Caller,
) -> HttpResponse {
    let staged = dir(ws).join(format!("{}.part", upload.id));
    let files = &stilla_plugin_api::host().files;
    match files
        .adopt(
            ws,
            &upload.path,
            &staged,
            &opts(upload),
            actor(caller, "upload"),
        )
        .await
    {
        Ok((meta, _)) => {
            forget(ws, upload.id).await;
            HttpResponse::Ok().json(&json!({ "offset": upload.size, "file": meta }))
        }
        // The bytes stay: the client may fix the cause and PATCH nothing
        // more, or DELETE the upload.
        Err(e) => fail(e),
    }
}

pub async fn cancel(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let id = try_or!(upload_id(&req));
    vfs!(load(&ws, id, caller.user_id()).await);
    forget(&ws, id).await;
    HttpResponse::NoContent().build()
}

pub fn routes(cfg: &mut web::ServiceConfig<apiplant_server::Shared>) {
    cfg.route("/api/fs/uploads", web::post().to(create))
        .route("/api/fs/uploads/{id}", web::get().to(status))
        .route("/api/fs/uploads/{id}", web::patch().to(append))
        .route("/api/fs/uploads/{id}", web::delete().to(cancel));
}
