//! Read-only views of local Git repositories in Files.

use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::time::Duration;

use futures_util::{StreamExt, stream};

use git2::{Commit, ObjectType, Oid, Repository, RepositoryOpenFlags, Tree};
use ntex::util::Bytes;
use ntex::web::{self, HttpRequest, HttpResponse};
use percent_encoding::percent_decode_str;
use serde::Deserialize;
use serde_json::{Value, json};
use stilla_core::{Error, VfsPath};
use stilla_platform::Workspace;
use stilla_plugin_api::{
    AppState, Caller, State,
    access::{self, Access, Who},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::Semaphore;

const PAGE: usize = 40;
const MAX_TEXT: usize = 2 * 1024 * 1024;
const MAX_RAW: usize = 32 * 1024 * 1024;
const MAX_PACK_REQUEST: u64 = 4 * 1024 * 1024 * 1024;
static READERS: Semaphore = Semaphore::const_new(4);
static CLONES: Semaphore = Semaphore::const_new(4);
const PACK_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Deserialize)]
struct Query {
    path: String,
    #[serde(default)]
    item: String,
    revision: Option<String>,
    base: Option<String>,
    author: Option<String>,
    message: Option<String>,
    path_filter: Option<String>,
    #[serde(default)]
    view: View,
    #[serde(default)]
    offset: usize,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum View {
    #[default]
    Browse,
    History,
    Blame,
    Commit,
    Compare,
    Raw,
}

enum Output {
    Json(Value),
    Raw(Vec<u8>),
}

#[derive(Debug)]
enum Failure {
    Request(Error),
    Git(git2::Error),
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::Request(error)
    }
}

impl From<git2::Error> for Failure {
    fn from(error: git2::Error) -> Self {
        Self::Git(error)
    }
}

type Result<T> = std::result::Result<T, Failure>;

pub fn routes(cfg: &mut web::ServiceConfig<apiplant_server::Shared>) {
    cfg.route("/api/fs/git", web::get().to(read)).service(
        web::resource("/git/{org}/{tail}*")
            .route(web::get().to(advertise))
            .route(web::post().to(post)),
    );
}

async fn workspace_id(state: &AppState, value: &str) -> Option<uuid::Uuid> {
    if let Ok(id) = uuid::Uuid::parse_str(value) {
        return Some(id);
    }
    let resource = state.app.resources.get("organization")?;
    let table = format!("\"{}\"", resource.table_name().replace('"', "\"\""));
    crate::fs::files()
        .db
        .query(
            &format!("SELECT id::text AS id FROM {table} WHERE slug = $1"),
            &[json!(value)],
        )
        .await
        .ok()?
        .first()?["id"]
        .as_str()?
        .parse()
        .ok()
}

async fn read(
    state: State<AppState>,
    req: HttpRequest,
    query: web::types::Query<Query>,
) -> HttpResponse {
    let (caller, ws) = try_or!(crate::fs::workspace(&state, &req).await);
    let path = vfs!(VfsPath::parse(&query.path));
    let host = vfs!(repository_path(&caller, &ws, &path).await);
    let permit = READERS
        .acquire()
        .await
        .expect("Git reader semaphore stays open");
    match tokio::task::spawn_blocking(move || {
        let _permit = permit;
        scan(&host, query.into_inner())
    })
    .await
    {
        Ok(Ok(Output::Json(value))) => HttpResponse::Ok()
            .header("Cache-Control", "no-store")
            .json(&value),
        Ok(Ok(Output::Raw(bytes))) => HttpResponse::Ok()
            .header("Content-Type", "application/octet-stream")
            .header("Content-Disposition", "attachment")
            .header("X-Content-Type-Options", "nosniff")
            .header("Cache-Control", "no-store")
            .body(bytes),
        Ok(Err(Failure::Request(error))) => crate::fs::fail(error),
        Ok(Err(Failure::Git(error))) => {
            tracing::debug!(%error, "could not read Git repository");
            crate::fs::fail(Error::BadRequest(
                "Git could not read this revision or path".into(),
            ))
        }
        Err(error) => {
            tracing::warn!(%error, "Git reader failed");
            HttpResponse::InternalServerError().json(&json!({"error": "Git reader failed"}))
        }
    }
}

async fn repository_path(
    caller: &Caller,
    ws: &Workspace,
    path: &VfsPath,
) -> stilla_core::Result<PathBuf> {
    repository_for(&Who::of(caller, ws.org), ws, path).await
}

pub(crate) async fn repository_for(
    who: &Who,
    ws: &Workspace,
    path: &VfsPath,
) -> stilla_core::Result<PathBuf> {
    stilla_plugin_api::folder_passwords::Check::load(ws.org, None)
        .await?
        .require_tree(path)
        .await
        .map_err(|err| match err {
            Error::FolderLocked(_) => Error::NotFound(path.to_string()),
            _ => err,
        })?;
    let host = ws.fs.host_path(path).await?;
    let Ok(host) = tokio::fs::canonicalize(host).await else {
        return Err(Error::NotFound(path.to_string()));
    };
    if !who.admin {
        let grants = access::grants(ws.org).await;
        // Commit messages, diffs and deleted paths can expose any part of a
        // repository. Require read access to its entire subtree.
        let can_read_tree = |root: &VfsPath| {
            access::decide(&grants, who, root.as_str()) >= Access::Read
                && grants
                    .iter()
                    .filter_map(|grant| VfsPath::parse(&grant.path).ok())
                    .filter(|child| child.starts_with(root))
                    .all(|child| access::decide(&grants, who, child.as_str()) >= Access::Read)
        };
        if !can_read_tree(path) {
            return Err(Error::NotFound(path.to_string()));
        }
        if let Ok(relative) = host.strip_prefix(ws.fs.root()) {
            let target = VfsPath::parse(&relative.to_string_lossy())?;
            if !can_read_tree(&target) {
                return Err(Error::NotFound(path.to_string()));
            }
        }
    }
    if host.starts_with(ws.fs.root().join(stilla_core::INTERNAL_DIR)) {
        return Err(Error::NotFound(path.to_string()));
    }
    Ok(host)
}

async fn repository_path_for_write(
    caller: &Caller,
    ws: &Workspace,
    path: &VfsPath,
) -> stilla_core::Result<PathBuf> {
    repository_for_write(&Who::of(caller, ws.org), ws, path).await
}

pub(crate) async fn repository_for_write(
    who: &Who,
    ws: &Workspace,
    path: &VfsPath,
) -> stilla_core::Result<PathBuf> {
    stilla_plugin_api::folder_passwords::Check::load(ws.org, None)
        .await?
        .require_tree(path)
        .await
        .map_err(|err| match err {
            Error::FolderLocked(_) => Error::NotFound(path.to_string()),
            _ => err,
        })?;
    let host = ws.fs.host_path(path).await?;
    let Ok(host) = tokio::fs::canonicalize(host).await else {
        return Err(Error::NotFound(path.to_string()));
    };
    if !who.admin {
        let grants = access::grants(ws.org).await;
        let can_write_tree = |root: &VfsPath| {
            access::decide(&grants, who, root.as_str()) == Access::Write
                && grants
                    .iter()
                    .filter_map(|grant| VfsPath::parse(&grant.path).ok())
                    .filter(|child| child.starts_with(root))
                    .all(|child| access::decide(&grants, who, child.as_str()) == Access::Write)
        };
        if !can_write_tree(path) {
            return Err(Error::NotFound(path.to_string()));
        }
        if let Ok(relative) = host.strip_prefix(ws.fs.root()) {
            let target = VfsPath::parse(&relative.to_string_lossy())?;
            if !can_write_tree(&target) {
                return Err(Error::NotFound(path.to_string()));
            }
        }
    }
    if host.starts_with(ws.fs.root().join(stilla_core::INTERNAL_DIR)) {
        return Err(Error::NotFound(path.to_string()));
    }
    Ok(host)
}

#[derive(Clone, Copy)]
enum GitOperation {
    Upload,
    Receive,
}

impl GitOperation {
    fn from_service(service: &str) -> Option<Self> {
        match service {
            "git-upload-pack" => Some(Self::Upload),
            "git-receive-pack" => Some(Self::Receive),
            _ => None,
        }
    }

    fn service(self) -> &'static str {
        match self {
            Self::Upload => "git-upload-pack",
            Self::Receive => "git-receive-pack",
        }
    }

    fn content_type(self, response: bool) -> &'static str {
        match (self, response) {
            (Self::Upload, false) => "application/x-git-upload-pack-request",
            (Self::Upload, true) => "application/x-git-upload-pack-result",
            (Self::Receive, false) => "application/x-git-receive-pack-request",
            (Self::Receive, true) => "application/x-git-receive-pack-result",
        }
    }
}

async fn advertise(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let Some(service) = req.query_string().strip_prefix("service=") else {
        return HttpResponse::Forbidden().build();
    };
    let Some(operation) = GitOperation::from_service(service) else {
        return HttpResponse::Forbidden().build();
    };
    transport(&state, &req, operation, None).await
}

async fn post(state: State<AppState>, req: HttpRequest, body: web::types::Payload) -> HttpResponse {
    let Some(operation) = req
        .path()
        .rsplit('/')
        .next()
        .and_then(GitOperation::from_service)
    else {
        return HttpResponse::NotFound().build();
    };
    if req
        .headers()
        .get("content-type")
        .and_then(|header| header.to_str().ok())
        != Some(operation.content_type(false))
    {
        return HttpResponse::UnsupportedMediaType().build();
    }
    transport(&state, &req, operation, Some(body)).await
}

pub(crate) fn transport_path(encoded: &str) -> stilla_core::Result<VfsPath> {
    encoded.split('/').try_fold(VfsPath::root(), |path, part| {
        let name = percent_decode_str(part)
            .decode_utf8()
            .map_err(|_| Error::InvalidPath("invalid Git repository URL".into()))?;
        path.join(&name)
    })
}

async fn transport(
    state: &AppState,
    req: &HttpRequest,
    operation: GitOperation,
    input: Option<web::types::Payload>,
) -> HttpResponse {
    let advertisement = input.is_none();
    let suffix = match (operation, advertisement) {
        (GitOperation::Upload, true) | (GitOperation::Receive, true) => "/info/refs",
        (GitOperation::Upload, false) => "/git-upload-pack",
        (GitOperation::Receive, false) => "/git-receive-pack",
    };
    let Some((org, tail)) = req
        .path()
        .strip_prefix("/git/")
        .and_then(|path| path.split_once('/'))
    else {
        return HttpResponse::NotFound().build();
    };
    let Some(repository) = tail.strip_suffix(suffix) else {
        return HttpResponse::NotFound().build();
    };
    let path = if repository == "repo.git" {
        VfsPath::root()
    } else if let Some(path) = repository.strip_suffix(".git") {
        vfs!(transport_path(path))
    } else {
        return HttpResponse::NotFound().build();
    };
    let Some(org) = workspace_id(state, org).await else {
        return HttpResponse::NotFound().build();
    };
    let caller = Caller::resolve(state, req).await;
    let Some(principal) = caller.principal.as_ref() else {
        return crate::fs::fail(Error::Unauthorized);
    };
    if principal.org_lock.is_some_and(|locked| locked != org)
        || (principal.membership(org).is_none() && !caller.global_admin)
    {
        return HttpResponse::NotFound().build();
    }

    let ws = vfs!(stilla_plugin_api::host().workspaces.get(state, org).await);
    let host = match operation {
        GitOperation::Upload => vfs!(repository_path(&caller, &ws, &path).await),
        GitOperation::Receive => vfs!(repository_path_for_write(&caller, &ws, &path).await),
    };
    let Ok(permit) = CLONES.try_acquire() else {
        return HttpResponse::ServiceUnavailable()
            .header("Retry-After", "5")
            .build();
    };
    let repo_root = host.clone();
    let Ok(Some(dir)) = tokio::task::spawn_blocking(move || local_git_dir(&host)).await else {
        return HttpResponse::NotFound().build();
    };

    let mut command = match operation {
        GitOperation::Upload => upload_pack(&dir),
        GitOperation::Receive => {
            let Some(command) = receive_pack(&repo_root, &dir) else {
                return HttpResponse::BadRequest().json(
                    &json!({"error": "This repository has unsupported Git filters or includes"}),
                );
            };
            command
        }
    };
    command.arg("--stateless-rpc");
    if advertisement {
        command.arg("--advertise-refs").stdin(Stdio::null());
    } else {
        command.stdin(Stdio::piped());
    }
    let Ok(mut child) = command.arg(".").spawn() else {
        return HttpResponse::ServiceUnavailable()
            .json(&json!({"error": "Git transport is unavailable"}));
    };
    let mut stdout = child.stdout.take().expect("configured stdout pipe");
    let input_pump: Option<Pin<Box<dyn Future<Output = std::io::Result<()>>>>> =
        if let Some(mut input) = input {
            let mut stdin = child.stdin.take().expect("configured stdin pipe");
            Some(Box::pin(async move {
                let deadline = tokio::time::Instant::now() + Duration::from_secs(600);
                let mut received = 0_u64;
                loop {
                    match tokio::time::timeout_at(deadline, input.next()).await {
                        Ok(Some(Ok(chunk))) => {
                            received = received.saturating_add(chunk.len() as u64);
                            if received > MAX_PACK_REQUEST {
                                return Err(std::io::Error::other("Git request exceeds 4 GiB"));
                            }
                            stdin.write_all(&chunk).await?;
                        }
                        Ok(Some(Err(error))) => {
                            tracing::debug!(%error, "Git request stream ended with an error");
                            return Err(std::io::Error::other(error.to_string()));
                        }
                        Ok(None) => break,
                        Err(_) => {
                            return Err(std::io::Error::new(
                                std::io::ErrorKind::TimedOut,
                                "Git request timed out",
                            ));
                        }
                    }
                }
                stdin.shutdown().await
            }))
        } else {
            None
        };
    let mut chunk = vec![0; 64 * 1024];
    let mut header = Vec::new();
    if advertisement {
        let first = match tokio::time::timeout(PACK_TIMEOUT, stdout.read(&mut chunk)).await {
            Ok(Ok(count)) if count > 0 => count,
            _ => return HttpResponse::BadGateway().build(),
        };
        header.extend_from_slice(
            format!(
                "{:04x}# service={}\n0000",
                15 + operation.service().len(),
                operation.service()
            )
            .as_bytes(),
        );
        header.extend_from_slice(&chunk[..first]);
    }
    let remainder = stream::try_unfold(
        (child, stdout, chunk, permit, input_pump),
        |(mut child, mut stdout, mut chunk, permit, mut input_pump)| async move {
            loop {
                let count = if let Some(pump) = input_pump.as_mut() {
                    tokio::select! {
                        read = tokio::time::timeout(PACK_TIMEOUT, stdout.read(&mut chunk)) => read??,
                        result = pump.as_mut() => {
                            if let Err(error) = result {
                                tracing::debug!(%error, "Git request body could not be forwarded");
                            }
                            input_pump = None;
                            continue;
                        }
                    }
                } else {
                    tokio::time::timeout(PACK_TIMEOUT, stdout.read(&mut chunk)).await??
                };
                if count > 0 {
                    return Ok(Some((
                        Bytes::copy_from_slice(&chunk[..count]),
                        (child, stdout, chunk, permit, input_pump),
                    )));
                }
                drop(input_pump.take());
                let status = tokio::time::timeout(PACK_TIMEOUT, child.wait()).await??;
                if status.success() {
                    return Ok(None);
                }
                return Err(std::io::Error::other("Git transport failed"));
            }
        },
    );
    let response =
        stream::once(async { Ok::<_, std::io::Error>(Bytes::from(header)) }).chain(remainder);
    let mime = if advertisement {
        if matches!(operation, GitOperation::Upload) {
            "application/x-git-upload-pack-advertisement"
        } else {
            "application/x-git-receive-pack-advertisement"
        }
    } else {
        operation.content_type(true)
    };
    HttpResponse::Ok()
        .header("Content-Type", mime)
        .header("Cache-Control", "no-store")
        .streaming(Box::pin(response))
}

pub(crate) fn upload_pack(dir: &Path) -> Command {
    // Only upload-pack, with no hooks from a protected Git config or lazy
    // network fetches. The repository is already checked against workspace ACLs.
    let mut command = safe_git(dir);
    command
        .arg("-c")
        .arg("uploadpack.allowFilter=false")
        .arg("-c")
        .arg("uploadpack.allowTipSHA1InWant=false")
        .arg("-c")
        .arg("uploadpack.allowReachableSHA1InWant=false")
        .arg("-c")
        .arg("uploadpack.allowAnySHA1InWant=false")
        .arg("-c")
        .arg("pack.threads=2")
        .arg("upload-pack")
        .arg("--strict");
    command
}

pub(crate) fn receive_pack(root: &Path, dir: &Path) -> Option<Command> {
    if dir.join("config.worktree").symlink_metadata().is_ok() {
        return None;
    }
    let config = git2::Config::open(&dir.join("config")).ok()?;
    let mut filters = BTreeSet::new();
    let mut entries = config.entries(None).ok()?;
    while let Some(entry) = entries.next() {
        let entry = entry.ok()?;
        let Some(name) = entry.name() else { continue };
        if (name.starts_with("include.") || name.starts_with("includeif."))
            && name.ends_with(".path")
        {
            return None;
        }
        let Some(filter) = name.strip_prefix("filter.").and_then(|name| {
            name.strip_suffix(".smudge")
                .or_else(|| name.strip_suffix(".process"))
        }) else {
            continue;
        };
        if filter.is_empty()
            || !filter
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        {
            return None;
        }
        filters.insert(filter.to_owned());
    }
    let mut command = safe_git(dir);
    command
        .arg("-c")
        .arg(if cfg!(windows) {
            "core.hooksPath=NUL"
        } else {
            "core.hooksPath=/dev/null"
        })
        .arg("-c")
        .arg("receive.fsckObjects=true")
        .arg("-c")
        .arg("core.fsmonitor=false")
        .arg("-c")
        .arg(if cfg!(windows) {
            "core.attributesFile=NUL"
        } else {
            "core.attributesFile=/dev/null"
        });
    if ordinary_dir(&root.join(".git")) {
        command
            .arg("-c")
            .arg(format!("core.worktree={}", root.display()))
            .arg("-c")
            .arg("core.bare=false")
            .arg("-c")
            .arg("receive.denyCurrentBranch=updateInstead");
    } else {
        command.arg("-c").arg("core.bare=true");
    }
    for filter in filters {
        for operation in ["smudge", "process"] {
            command
                .arg("-c")
                .arg(format!("filter.{filter}.{operation}="));
        }
    }
    command.arg("receive-pack");
    Some(command)
}

fn safe_git(dir: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .env_clear()
        .env(
            "PATH",
            std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()),
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .arg("-c")
        .arg("safe.directory=*")
        .current_dir(dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    command
}

fn ordinary_dir(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|meta| meta.is_dir())
}

fn ordinary_file(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|meta| meta.is_file())
}

pub(crate) fn local_git_dir(root: &Path) -> Option<PathBuf> {
    let dot_git = root.join(".git");
    let dir = if ordinary_dir(&dot_git) {
        dot_git
    } else {
        root.to_owned()
    };
    if !ordinary_dir(&dir.join("objects")) || !ordinary_file(&dir.join("HEAD")) {
        return None;
    }
    // Linked worktrees and alternate object databases can cross the VFS
    // boundary. Inspect the repository metadata before opening the object store.
    for path in [
        "commondir",
        "objects/info/alternates",
        "objects/info/http-alternates",
    ] {
        if dir.join(path).symlink_metadata().is_ok() {
            return None;
        }
    }
    let mut pending = vec![dir.clone()];
    while let Some(folder) = pending.pop() {
        for entry in folder.read_dir().ok()? {
            let entry = entry.ok()?;
            let kind = entry.file_type().ok()?;
            if kind.is_dir() {
                pending.push(entry.path());
            } else if !kind.is_file() {
                return None;
            }
        }
    }
    Some(dir)
}

fn scan(host: &Path, query: Query) -> Result<Output> {
    let dir = local_git_dir(host).ok_or_else(|| Error::NotFound("local Git repository".into()))?;
    let repo = Repository::open_ext(
        &dir,
        RepositoryOpenFlags::NO_SEARCH | RepositoryOpenFlags::BARE | RepositoryOpenFlags::NO_DOTGIT,
        std::iter::empty::<&Path>(),
    )?;
    let item = VfsPath::parse(&query.item)?;
    let path = item.as_str().trim_start_matches('/');
    let empty = query.revision.is_none() && repo.is_empty()?;
    let refs = references(&repo)?;
    let head = repo.find_reference("HEAD").ok().and_then(|head| {
        head.symbolic_target()
            .or_else(|| head.name())
            .map(str::to_owned)
    });
    if empty {
        return Ok(Output::Json(
            json!({ "refs": refs, "head": head, "empty": true, "ssh": crate::git_ssh::transport_info() }),
        ));
    }
    let commit = revision(&repo, query.revision.as_deref())?;
    let mut data = match query.view {
        View::Browse => browse(&repo, &commit, path)?,
        View::History => history(
            &repo,
            &commit,
            path,
            query.path_filter.as_deref(),
            query.author.as_deref(),
            query.message.as_deref(),
            query.offset,
        )?,
        View::Blame => blame(&repo, &commit, path)?,
        View::Commit => {
            let parent = commit.parent(0).ok();
            changes(&repo, parent.as_ref(), &commit, path)?
        }
        View::Compare => {
            if let Some(base) = query.base.as_deref().filter(|base| !base.is_empty()) {
                match revision(&repo, Some(base)) {
                    Ok(base) => changes(&repo, Some(&base), &commit, path)?,
                    Err(_) => json!({"compareError": "The base revision could not be found"}),
                }
            } else {
                json!({})
            }
        }
        View::Raw => {
            let file = blob(&repo, &commit, path)?;
            if file.size() > MAX_RAW {
                return Err(Error::TooLarge("Git download exceeds 32 MiB".into()).into());
            }
            return Ok(Output::Raw(file.content().to_vec()));
        }
    };
    data["refs"] = refs;
    data["ssh"] = json!(crate::git_ssh::transport_info());
    data["head"] = json!(head);
    data["commit"] = commit_data(&commit);
    Ok(Output::Json(data))
}

fn revision<'a>(repo: &'a Repository, name: Option<&str>) -> Result<Commit<'a>> {
    let invalid = || Error::NotFound("Git revision".into());
    match name {
        None | Some("HEAD") => Ok(repo.head()?.peel_to_commit()?),
        Some(name)
            if name.starts_with("refs/heads/")
                || name.starts_with("refs/tags/")
                || name.starts_with("refs/remotes/") =>
        {
            Ok(repo.find_reference(name)?.peel_to_commit()?)
        }
        Some(name) => {
            for namespace in ["heads", "tags", "remotes"] {
                if let Ok(reference) = repo.find_reference(&format!("refs/{namespace}/{name}")) {
                    return Ok(reference.peel_to_commit()?);
                }
            }
            if (7..=40).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Ok(repo.find_commit_by_prefix(name)?);
            }
            Err(invalid().into())
        }
    }
}

fn references(repo: &Repository) -> Result<Value> {
    let mut refs = Vec::new();
    for reference in repo.references()? {
        let reference = reference?;
        let Some(name) = reference.name() else {
            continue;
        };
        let Some((kind, label)) = [
            ("branch", "refs/heads/"),
            ("tag", "refs/tags/"),
            ("remote", "refs/remotes/"),
        ]
        .into_iter()
        .find_map(|(kind, prefix)| name.strip_prefix(prefix).map(|label| (kind, label))) else {
            continue;
        };
        if reference.symbolic_target().is_none() {
            refs.push((kind, label.to_owned(), name.to_owned()));
        }
    }
    refs.sort_unstable();
    Ok(json!(
        refs.into_iter()
            .map(|(kind, label, name)| json!({ "kind": kind, "label": label, "name": name }))
            .collect::<Vec<_>>()
    ))
}

fn commit_data(commit: &Commit<'_>) -> Value {
    json!({
        "id": commit.id().to_string(),
        "summary": commit.summary().unwrap_or("(untitled commit)"),
        "message": commit.message(),
        "author": commit.author().name().unwrap_or("Unknown"),
        "time": commit.time().seconds(),
        "parents": commit.parent_ids().map(|id| id.to_string()).collect::<Vec<_>>()
    })
}

fn subtree<'a>(repo: &'a Repository, tree: Tree<'a>, path: &str) -> Result<Tree<'a>> {
    if path.is_empty() {
        Ok(tree)
    } else {
        Ok(repo.find_tree(tree.get_path(Path::new(path))?.id())?)
    }
}

fn blob<'a>(repo: &'a Repository, commit: &Commit<'_>, path: &str) -> Result<git2::Blob<'a>> {
    if path.is_empty() {
        return Err(Error::BadRequest("Select a file".into()).into());
    }
    Ok(repo.find_blob(commit.tree()?.get_path(Path::new(path))?.id())?)
}

fn preview<'a>(blob: &'a git2::Blob<'_>) -> Option<&'a str> {
    if blob.size() > MAX_TEXT || blob.is_binary() {
        return None;
    }
    std::str::from_utf8(blob.content()).ok()
}

fn browse(repo: &Repository, commit: &Commit<'_>, path: &str) -> Result<Value> {
    let tree = commit.tree()?;
    if !path.is_empty() {
        let entry = tree.get_path(Path::new(path))?;
        match entry.kind() {
            Some(ObjectType::Blob) => {
                let blob = repo.find_blob(entry.id())?;
                return Ok(json!({ "kind": "file", "size": blob.size(), "text": preview(&blob) }));
            }
            Some(ObjectType::Commit) => {
                return Ok(json!({ "kind": "submodule", "target": entry.id().to_string() }));
            }
            _ => {}
        }
    }
    let tree = subtree(repo, tree, path)?;
    let mut readme = None;
    let mut entries = Vec::new();
    for entry in tree.iter() {
        let Some(name) = entry.name() else { continue };
        if VfsPath::root().join(name).is_err() {
            continue;
        }
        let kind = match entry.kind() {
            Some(ObjectType::Tree) => "directory",
            Some(ObjectType::Commit) => "submodule",
            Some(ObjectType::Blob) => {
                if readme.is_none()
                    && matches!(
                        name.to_ascii_lowercase().as_str(),
                        "readme" | "readme.md" | "readme.markdown" | "readme.txt"
                    )
                    && let Ok(blob) = repo.find_blob(entry.id())
                {
                    readme = preview(&blob).map(|text| json!({ "name": name, "text": text }));
                }
                "file"
            }
            _ => continue,
        };
        entries.push((kind, name.to_owned()));
    }
    entries.sort_by(|a, b| {
        (a.0 != "directory")
            .cmp(&(b.0 != "directory"))
            .then_with(|| a.1.cmp(&b.1))
    });
    Ok(json!({
        "kind": "directory",
        "entries": entries.into_iter().map(|(kind, name)| json!({ "kind": kind, "name": name })).collect::<Vec<_>>(),
        "readme": readme
    }))
}

fn entry_id(commit: &Commit<'_>, path: &Path) -> Result<Option<(Oid, i32)>> {
    match commit.tree()?.get_path(path) {
        Ok(entry) => Ok(Some((entry.id(), entry.filemode()))),
        Err(error) if error.code() == git2::ErrorCode::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn history(
    repo: &Repository,
    commit: &Commit<'_>,
    item_path: &str,
    path_filter: Option<&str>,
    author_filter: Option<&str>,
    message_filter: Option<&str>,
    offset: usize,
) -> Result<Value> {
    let path_value = path_filter.unwrap_or(item_path);
    if path_value.len() > 1024 {
        return Err(Error::BadRequest("The path filter is too long".into()).into());
    }
    let parsed_path = VfsPath::parse(path_value)?;
    let path = parsed_path.as_str().trim_start_matches('/');
    let author_filter = author_filter.unwrap_or_default().trim();
    let message_filter = message_filter.unwrap_or_default().trim();
    if author_filter.chars().count() > 200 || message_filter.chars().count() > 200 {
        return Err(
            Error::BadRequest("Commit filters are limited to 200 characters".into()).into(),
        );
    }
    let author_filter = author_filter.to_lowercase();
    let message_filter = message_filter.to_lowercase();
    let refs = references_by_target(repo)?;
    let mut walk = repo.revwalk()?;
    walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::TIME)?;
    walk.push(commit.id())?;
    let mut commits = Vec::new();
    let mut skipped = 0;
    for id in walk {
        let item = repo.find_commit(id?)?;
        if !path.is_empty() {
            let path = Path::new(path);
            let current = entry_id(&item, path)?;
            let mut changed = current.is_some() || item.parent_count() > 0;
            for parent in item.parents() {
                if entry_id(&parent, path)? == current {
                    changed = false;
                    break;
                }
            }
            if !changed {
                continue;
            }
        }
        let author = item.author();
        if !author_filter.is_empty()
            && !author
                .name()
                .unwrap_or_default()
                .to_lowercase()
                .contains(&author_filter)
            && !author
                .email()
                .unwrap_or_default()
                .to_lowercase()
                .contains(&author_filter)
        {
            continue;
        }
        if !message_filter.is_empty()
            && !item
                .message()
                .unwrap_or_default()
                .to_lowercase()
                .contains(&message_filter)
        {
            continue;
        }
        if skipped < offset {
            skipped += 1;
        } else {
            let mut data = commit_data(&item);
            data["refs"] = json!(refs.get(&item.id()).cloned().unwrap_or_default());
            commits.push(data);
            if commits.len() > PAGE {
                break;
            }
        }
    }
    let more = commits.len() > PAGE;
    commits.truncate(PAGE);
    let mut result = json!({ "commits": commits, "next": more.then(|| offset + PAGE) });
    if !item_path.is_empty()
        && let Ok(file) = blob(repo, commit, item_path)
        && preview(&file).is_some()
        && let Ok(blame) = blame(repo, commit, item_path)
    {
        result["fileHistory"] = json!({
            "text": blame["text"],
            "hunks": blame["hunks"],
        });
    }
    Ok(result)
}

fn references_by_target(repo: &Repository) -> Result<HashMap<Oid, Vec<Value>>> {
    let mut refs = HashMap::<Oid, Vec<Value>>::new();
    for reference in repo.references()? {
        let reference = reference?;
        let Some(name) = reference.name() else {
            continue;
        };
        let Some((kind, label)) = [
            ("branch", "refs/heads/"),
            ("tag", "refs/tags/"),
            ("remote", "refs/remotes/"),
        ]
        .into_iter()
        .find_map(|(kind, prefix)| name.strip_prefix(prefix).map(|label| (kind, label))) else {
            continue;
        };
        if let Ok(commit) = reference.peel_to_commit() {
            refs.entry(commit.id()).or_default().push(json!({
                "name": name,
                "label": label,
                "kind": kind,
            }));
        }
    }
    for labels in refs.values_mut() {
        labels.sort_by(|a, b| {
            a["label"]
                .as_str()
                .unwrap_or_default()
                .cmp(b["label"].as_str().unwrap_or_default())
        });
    }
    Ok(refs)
}

fn blame(repo: &Repository, commit: &Commit<'_>, path: &str) -> Result<Value> {
    let file = blob(repo, commit, path)?;
    let text = preview(&file)
        .ok_or_else(|| Error::BadRequest("Blame requires a previewable text file".into()))?;
    let blame = repo.blame_file(
        Path::new(path),
        Some(git2::BlameOptions::new().newest_commit(commit.id())),
    )?;
    let hunks = blame
        .iter()
        .map(|hunk| {
            let id = hunk.final_commit_id();
            let signature = hunk.final_signature();
            json!({
                "id": id.to_string(),
                "start": hunk.final_start_line(),
                "lines": hunk.lines_in_hunk(),
                "author": signature.name(),
                "time": signature.when().seconds()
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({ "text": text, "hunks": hunks }))
}

fn changes(
    repo: &Repository,
    base: Option<&Commit<'_>>,
    commit: &Commit<'_>,
    path: &str,
) -> Result<Value> {
    let before = base.map(Commit::tree).transpose()?;
    let after = commit.tree()?;
    let mut opts = git2::DiffOptions::new();
    opts.max_size(MAX_TEXT as i64);
    if !path.is_empty() {
        opts.disable_pathspec_match(true).pathspec(path);
    }
    let mut diff = repo.diff_tree_to_tree(before.as_ref(), Some(&after), Some(&mut opts))?;
    diff.find_similar(Some(git2::DiffFindOptions::new().renames(true)))?;
    let count = diff.deltas().len();
    let mut patch = String::new();
    let result = diff.print(git2::DiffFormat::Patch, |_, _, line| {
        let text = String::from_utf8_lossy(line.content());
        if patch.len() + text.len() + 1 > MAX_TEXT {
            return false;
        }
        if matches!(line.origin(), '+' | '-' | ' ') {
            patch.push(line.origin());
        }
        patch.push_str(&text);
        true
    });
    let truncated = match result {
        Ok(()) => false,
        Err(error) if error.code() == git2::ErrorCode::User => true,
        Err(error) => return Err(error.into()),
    };
    Ok(json!({
        "base": base.map(commit_data),
        "count": count,
        "patch": patch,
        "truncated": truncated
    }))
}
