//! `/api/fs/*`: the core file API (doc 02).
//!
//! Every handler resolves the caller through apiplant and needs membership in
//! the active organisation (`X-Organization`), whose workspace it then acts
//! in. Finer rules (path-prefix grants, read-only roles) come with ACLs in M1.

use std::error::Error as StdError;
use std::rc::Rc;
use std::sync::Arc;

use futures_util::stream;
use ntex::http::body::{Body, SizedStream};
use ntex::http::header;
use ntex::util::{Bytes, BytesMut};
use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_core::{Error, FileMeta, VfsPath};
use stilla_platform::{Actor, Workspace};
use stilla_plugin_api::{AppState, Caller, State};
use stilla_vfs::{ListOpts, WriteOpts};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::range::{self, Slice};

const CHUNK: usize = 64 * 1024;

pub(crate) use stilla_plugin_api::error_response as fail;

/// The caller and their workspace, or the response that refuses them.
pub(crate) async fn workspace(
    state: &AppState,
    req: &HttpRequest,
) -> Result<(Caller, Arc<Workspace>), HttpResponse> {
    stilla_plugin_api::request_workspace(state, req).await
}

pub(crate) fn actor(caller: &Caller, source: &'static str) -> Actor<'static> {
    Actor {
        user: caller.user_id(),
        source,
    }
}

/// The caller may do `need` at `path` (doc 12), or the refusal.
pub(crate) async fn allowed(
    caller: &Caller,
    ws: &Workspace,
    path: &VfsPath,
    need: stilla_plugin_api::access::Access,
) -> Result<(), HttpResponse> {
    stilla_plugin_api::access::require(caller, ws.org, path, need)
        .await
        .map_err(fail)
}

/// The caller may see `dir` (read it, or walk to a folder granted below it).
pub(crate) async fn may_see(
    caller: &Caller,
    ws: &Workspace,
    dir: &VfsPath,
) -> Result<(), HttpResponse> {
    if stilla_plugin_api::access::may_list(caller, ws.org, dir).await {
        Ok(())
    } else {
        Err(fail(Error::NotFound(dir.to_string())))
    }
}

pub(crate) fn files() -> &'static stilla_platform::Files {
    &stilla_plugin_api::host().files
}

#[derive(Deserialize)]
pub struct PathQuery {
    #[serde(default)]
    path: String,
}

impl PathQuery {
    fn path(&self) -> Result<VfsPath, Error> {
        VfsPath::parse(&self.path)
    }
}

/// `GET /api/fs/stat?path=`
pub async fn stat(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<PathQuery>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let path = vfs!(q.path());
    try_or!(may_see(&caller, &ws, &path).await);
    let mut meta = match ws.fs.stat(&path).await {
        Ok(m) => m,
        Err(Error::NotFound(e)) => match vfs!(stilla_plugin_api::mounts::resolve(&ws, &path).await)
        {
            Some(m) => vfs!(stilla_plugin_api::mounts::stat(&ws, &m).await),
            None => return fail(Error::NotFound(e)),
        },
        Err(e) => return fail(e),
    };
    crate::registry().annotate(&mut meta);
    if let Some(user) = caller.user_id() {
        let parent = path.parent().unwrap_or_else(VfsPath::root);
        let starred = files()
            .db
            .starred_in(ws.org, user, &parent)
            .await
            .unwrap_or_default();
        meta.starred = starred.iter().any(|p| p == path.as_str());
    }
    HttpResponse::Ok().json(&meta)
}

#[derive(Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    path: String,
    cursor: Option<String>,
    limit: Option<usize>,
    #[serde(default)]
    hidden: bool,
    /// Ask a mount again rather than use its cached listing.
    #[serde(default)]
    fresh: bool,
}

/// `GET /api/fs/list?path=&cursor=&limit=&hidden=`
pub async fn list(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<ListQuery>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let path = vfs!(VfsPath::parse(&q.path));
    try_or!(may_see(&caller, &ws, &path).await);
    let opts = ListOpts {
        cursor: q.cursor.clone(),
        limit: q.limit.unwrap_or(1000),
        hidden: q.hidden,
    };
    let mut listing = match ws.fs.list(&path, &opts).await {
        Ok(mut l) => {
            // `X.mount` shows a folder `X` next to it.
            stilla_plugin_api::mounts::add_mount_dirs(&mut l);
            stilla_plugin_api::mounts::add_table_dirs(&ws, &mut l).await;
            l
        }
        Err(Error::NotFound(e)) => match vfs!(stilla_plugin_api::mounts::resolve(&ws, &path).await)
        {
            Some(m) => {
                let mut l = vfs!(stilla_plugin_api::mounts::list(&ws, &m, q.fresh).await);
                l.entries = stilla_plugin_api::access::visible(&caller, ws.org, l.entries).await;
                for entry in &mut l.entries {
                    crate::registry().annotate(entry);
                }
                return HttpResponse::Ok().json(&l);
            }
            None => return fail(Error::NotFound(e)),
        },
        Err(e) => return fail(e),
    };
    let starred = match caller.user_id() {
        Some(user) => files()
            .db
            .starred_in(ws.org, user, &path)
            .await
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let before = listing.entries.len();
    listing.entries =
        stilla_plugin_api::access::visible(&caller, ws.org, std::mem::take(&mut listing.entries))
            .await;
    listing.total -= before - listing.entries.len();
    for entry in &mut listing.entries {
        crate::registry().annotate(entry);
        entry.starred = starred.iter().any(|p| p == entry.path.as_str());
    }
    HttpResponse::Ok().json(&listing)
}

#[derive(Deserialize)]
pub struct RawQuery {
    #[serde(default)]
    path: String,
    /// Ask for `Content-Disposition: attachment`.
    #[serde(default)]
    download: bool,
}

/// Types a browser would run if served inline from this origin.
fn active_content(mime: &str) -> bool {
    matches!(
        mime,
        "text/html" | "application/xhtml+xml" | "image/svg+xml" | "text/xml" | "application/xml"
    )
}

fn content_disposition(meta: &FileMeta, attachment: bool) -> String {
    let kind = if attachment { "attachment" } else { "inline" };
    let ascii: String = meta
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && c != '"' && c != '\\' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let encoded: String = meta
        .name
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("{kind}; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

/// `GET /api/fs/raw?path=&download=` with `Range`, `ETag`, `If-None-Match`.
pub async fn raw_get(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<RawQuery>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let path = vfs!(VfsPath::parse(&q.path));
    try_or!(allowed(&caller, &ws, &path, stilla_plugin_api::access::Access::Read).await);
    send_file(&req, &ws, &path, q.download).await
}

/// A file's bytes, with `Range`, `ETag` and `If-None-Match`; a file inside
/// a mount is fetched from its source. (Access is the caller's to check.)
pub(crate) async fn send_file(
    req: &HttpRequest,
    ws: &Workspace,
    path: &VfsPath,
    download: bool,
) -> HttpResponse {
    let (mut file, meta) = match ws.fs.read(path).await {
        Ok(found) => found,
        Err(Error::NotFound(e)) => match vfs!(stilla_plugin_api::mounts::resolve(ws, path).await) {
            Some(m) => return crate::mounted::serve(req, ws, &m, download).await,
            None => return fail(Error::NotFound(e)),
        },
        Err(e) => return fail(e),
    };

    let header_str = |name| req.headers().get(name).and_then(|v| v.to_str().ok());
    if header_str(header::IF_NONE_MATCH).is_some_and(|tags| {
        tags.split(',')
            .any(|t| t.trim() == meta.etag || t.trim() == "*")
    }) {
        return HttpResponse::NotModified()
            .header(header::ETAG, meta.etag.as_str())
            .build();
    }

    let len = meta.size;
    // `If-Range` with a stale validator means: send it all.
    let range_header = match header_str(header::IF_RANGE) {
        Some(tag) if tag.trim() != meta.etag => None,
        _ => header_str(header::RANGE),
    };
    let (status, start, end) = match range::parse(range_header, len) {
        Slice::Whole => (200, 0, len.saturating_sub(1)),
        Slice::Part(start, end) => (206, start, end),
        Slice::Unsatisfiable => {
            return HttpResponse::RangeNotSatisfiable()
                .header(header::CONTENT_RANGE, format!("bytes */{len}"))
                .build();
        }
    };
    let count = if len == 0 { 0 } else { end - start + 1 };
    if start > 0 && file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
        return fail(Error::BadRequest("could not seek".into()));
    }

    let attachment = download || active_content(&meta.mime);
    let mut response = if status == 206 {
        let mut r = HttpResponse::PartialContent();
        r.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"));
        r
    } else {
        HttpResponse::Ok()
    };
    response
        .header(header::CONTENT_TYPE, meta.mime.as_str())
        .header(header::ETAG, meta.etag.as_str())
        .header(header::ACCEPT_RANGES, "bytes")
        .header(
            header::CONTENT_DISPOSITION,
            content_disposition(&meta, attachment),
        )
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "private, no-cache");
    if active_content(&meta.mime) {
        response.header(header::CONTENT_SECURITY_POLICY, "sandbox");
    }

    response.body(file_body(file, count))
}

/// `PUT /api/fs/raw?path=`: create or replace a file with the request body.
/// `If-Match: <etag>` makes it conditional; `If-None-Match: *` refuses to
/// replace. Missing parent directories are created (`?parents=true`).
pub async fn raw_put(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<PutQuery>,
    mut payload: web::types::Payload,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let path = vfs!(VfsPath::parse(&q.path));
    try_or!(
        allowed(
            &caller,
            &ws,
            &path,
            stilla_plugin_api::access::Access::Write
        )
        .await
    );
    vfs!(stilla_plugin_api::mounts::refuse_writes(&ws, &path).await);
    let header_str = |name| {
        req.headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.trim().to_string())
    };
    let opts = WriteOpts {
        if_match: header_str(header::IF_MATCH),
        create_only: header_str(header::IF_NONE_MATCH).as_deref() == Some("*"),
        create_parents: q.parents,
        max_bytes: crate::max_upload_bytes(),
    };
    let mut writer = vfs!(files().begin_write(&ws, &path, opts).await);
    while let Some(chunk) = payload.recv().await {
        let Ok(chunk) = chunk else {
            return fail(Error::BadRequest("the upload was interrupted".into()));
        };
        vfs!(writer.write(&chunk).await);
    }
    let (meta, existed) = vfs!(
        files()
            .commit(&ws, &path, writer, actor(&caller, "web"))
            .await
    );
    let mut response = if existed {
        HttpResponse::Ok()
    } else {
        HttpResponse::Created()
    };
    response
        .header(header::ETAG, meta.etag.as_str())
        .json(&meta)
}

#[derive(Deserialize)]
pub struct PutQuery {
    #[serde(default)]
    path: String,
    #[serde(default)]
    parents: bool,
}

#[derive(Deserialize)]
pub struct MkdirBody {
    path: VfsPath,
    #[serde(default)]
    parents: bool,
}

/// `POST /api/fs/mkdir {path, parents}`
pub async fn mkdir(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<MkdirBody>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    try_or!(
        allowed(
            &caller,
            &ws,
            &body.path,
            stilla_plugin_api::access::Access::Write
        )
        .await
    );
    vfs!(stilla_plugin_api::mounts::refuse_writes(&ws, &body.path).await);
    let meta = vfs!(
        files()
            .mkdir(&ws, &body.path, body.parents, actor(&caller, "web"))
            .await
    );
    HttpResponse::Created().json(&meta)
}

#[derive(Deserialize)]
pub struct TransferBody {
    from: VfsPath,
    to: VfsPath,
    #[serde(default)]
    overwrite: bool,
}

/// `POST /api/fs/move {from, to, overwrite}`
pub async fn move_(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<TransferBody>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    try_or!(
        allowed(
            &caller,
            &ws,
            &body.from,
            stilla_plugin_api::access::Access::Write
        )
        .await
    );
    try_or!(
        allowed(
            &caller,
            &ws,
            &body.to,
            stilla_plugin_api::access::Access::Write
        )
        .await
    );
    let _guard = stilla_plugin_api::lock_file(&ws, &VfsPath::root()).await;
    let check = vfs!(stilla_plugin_api::folder_passwords::Check::load(ws.org, Some(&caller)).await);
    vfs!(check.preserve_tree(&body.from).await);
    vfs!(check.preserve_tree(&body.to).await);
    vfs!(stilla_plugin_api::mounts::refuse_writes(&ws, &body.to).await);
    HttpResponse::Ok().json(&vfs!(
        files()
            .rename(
                &ws,
                &body.from,
                &body.to,
                body.overwrite,
                actor(&caller, "web")
            )
            .await
    ))
}

/// `POST /api/fs/copy {from, to, overwrite}`
pub async fn copy(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<TransferBody>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    try_or!(
        allowed(
            &caller,
            &ws,
            &body.from,
            stilla_plugin_api::access::Access::Read
        )
        .await
    );
    try_or!(
        allowed(
            &caller,
            &ws,
            &body.to,
            stilla_plugin_api::access::Access::Write
        )
        .await
    );
    let _guard = stilla_plugin_api::lock_file(&ws, &VfsPath::root()).await;
    let check = vfs!(stilla_plugin_api::folder_passwords::Check::load(ws.org, Some(&caller)).await);
    vfs!(check.preserve_tree(&body.from).await);
    vfs!(check.preserve_tree(&body.to).await);
    vfs!(stilla_plugin_api::mounts::refuse_writes(&ws, &body.to).await);
    HttpResponse::Created().json(&vfs!(
        files()
            .copy(
                &ws,
                &body.from,
                &body.to,
                body.overwrite,
                actor(&caller, "web")
            )
            .await
    ))
}

#[derive(Deserialize)]
pub struct ThumbQuery {
    #[serde(default)]
    path: String,
    #[serde(default = "default_thumb")]
    size: u32,
}

fn default_thumb() -> u32 {
    256
}

/// `GET /api/fs/thumb?path=&size=&v=<etag>`: a small image of an image,
/// video or PDF; 404 when there is none (the client shows an icon). `v` only
/// makes the URL change with the file, so it can be cached for long.
pub async fn thumb(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<ThumbQuery>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let path = vfs!(VfsPath::parse(&q.path));
    try_or!(allowed(&caller, &ws, &path, stilla_plugin_api::access::Access::Read).await);
    let meta = vfs!(ws.fs.stat(&path).await);
    let thumbs = &stilla_plugin_api::host().thumbs;
    match vfs!(thumbs.get(&ws, &meta, q.size).await) {
        Some(t) => {
            let bytes = vfs!(tokio::fs::read(&t.path).await);
            HttpResponse::Ok()
                .header(header::CONTENT_TYPE, t.mime)
                .header(header::CACHE_CONTROL, "private, no-store")
                .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
                .body(bytes)
        }
        None => fail(Error::NotFound(format!("no thumbnail for {path}"))),
    }
}

#[derive(Deserialize)]
pub struct CreateBody {
    path: VfsPath,
    template: String,
}

/// `POST /api/fs/create {path, template}`: a new file from a plugin's
/// template ("New…" menu). Never replaces an existing file.
pub async fn create(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<CreateBody>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    try_or!(
        allowed(
            &caller,
            &ws,
            &body.path,
            stilla_plugin_api::access::Access::Write
        )
        .await
    );
    vfs!(stilla_plugin_api::mounts::refuse_writes(&ws, &body.path).await);
    let Some(template) = crate::registry().template(&body.template) else {
        return fail(Error::NotFound(format!("template {}", body.template)));
    };
    let opts = WriteOpts {
        create_only: true,
        ..Default::default()
    };
    let mut meta = vfs!(
        files()
            .write_all(
                &ws,
                &body.path,
                template.content,
                opts,
                actor(&caller, "web")
            )
            .await
    );
    crate::registry().annotate(&mut meta);
    HttpResponse::Created().json(&meta)
}

#[derive(Deserialize)]
pub struct DeleteBody {
    paths: Vec<VfsPath>,
    /// Skip the trash. History remains until retention prunes it.
    #[serde(default)]
    permanent: bool,
}

/// `POST /api/fs/delete {paths, permanent}`: to the trash, or for good.
/// Each path is answered on its own: one missing file does not stop the rest.
pub async fn delete(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<DeleteBody>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let mut results = Vec::with_capacity(body.paths.len());
    let _guard = stilla_plugin_api::lock_file(&ws, &VfsPath::root()).await;
    let check = vfs!(stilla_plugin_api::folder_passwords::Check::load(ws.org, Some(&caller)).await);
    for path in &body.paths {
        if let Err(e) = check.preserve_tree(path).await {
            results.push(json!({ "path": path, "ok": false, "error": e.to_string() }));
            continue;
        }
        if let Err(e) = stilla_plugin_api::access::require(
            &caller,
            ws.org,
            path,
            stilla_plugin_api::access::Access::Write,
        )
        .await
        {
            results.push(
                json!({ "path": path, "ok": false, "status": e.status(), "error": e.to_string() }),
            );
            continue;
        }
        let outcome = if body.permanent {
            files()
                .delete(&ws, path, actor(&caller, "web"))
                .await
                .map(|()| json!({ "path": path, "ok": true }))
        } else {
            files()
                .trash(&ws, path, actor(&caller, "web"))
                .await
                .map(|item| json!({ "path": path, "ok": true, "trash_id": item.id }))
        };
        results.push(outcome.unwrap_or_else(
            |e| json!({ "path": path, "ok": false, "status": e.status(), "error": e.to_string() }),
        ));
    }
    HttpResponse::Ok().json(&json!({ "results": results }))
}

/// The routes, under `/api/fs`.
pub fn routes(cfg: &mut web::ServiceConfig<apiplant_server::Shared>) {
    cfg.service(web::scope("/api/fs").configure(|s| {
        s.route("/stat", web::get().to(stat))
            .route("/list", web::get().to(list))
            .route("/raw", web::get().to(raw_get))
            .route("/raw", web::head().to(raw_get))
            .route("/raw", web::put().to(raw_put))
            .route("/mkdir", web::post().to(mkdir))
            .route("/create", web::post().to(create))
            .route("/thumb", web::get().to(thumb))
            .route("/move", web::post().to(move_))
            .route("/copy", web::post().to(copy))
            .route("/delete", web::post().to(delete));
    }));
}

/// A response body that streams `count` bytes of `file` from its current
/// position, with a known length.
pub(crate) fn file_body(file: tokio::fs::File, count: u64) -> Body {
    let body = stream::unfold((file, count), |(mut file, left)| async move {
        if left == 0 {
            return None;
        }
        let want = (left as usize).min(CHUNK);
        let mut buf = BytesMut::with_capacity(want);
        buf.resize(want, 0);
        match file.read(&mut buf[..]).await {
            Ok(0) => None, // truncated underneath us: stop short
            Ok(n) => {
                buf.truncate(n);
                Some((
                    Ok::<Bytes, Rc<dyn StdError>>(buf.freeze()),
                    (file, left - n as u64),
                ))
            }
            Err(e) => Some((Err(Rc::new(e) as Rc<dyn StdError>), (file, 0))),
        }
    });
    Body::from_message(SizedStream::new(count, Box::pin(body)))
}
