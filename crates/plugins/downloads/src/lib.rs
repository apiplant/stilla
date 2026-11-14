//! `downloads`: get media into the workspace from a link or a search
//! (doc 19). Downloaders are pluggable ([`stilla_plugin_api::services::Downloader`]):
//! this plugin brings a direct link, the Internet Archive and yt-dlp.
//!
//! Routes (under `/p/downloads`):
//! - `GET  /search?q=&source=&kind=` → candidates (a link is offered to every
//!   downloader that takes it)
//! - `POST /start {source, id, folder, subfolder?, title?}` → a job
//! - `GET  /jobs?folder=` · `POST /cancel {id}` · `POST /resume {id}`
//!
//! A job downloads into a staging folder, then each file is adopted into the
//! target folder like an upload: versioned, indexed, announced. The server
//! refuses links to its own network (loopback, private, link-local) unless
//! `STILLA_DOWNLOADS_ALLOW_PRIVATE=1`.

pub mod mega;
pub mod social;
pub mod sources;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use ntex::web::{self, HttpRequest, HttpResponse};
use serde::{Deserialize, Serialize};
use serde_json::json;
use stilla_plugin_api::services::{self, DownloadCandidate, Fetch, ServiceCtx, safe_name};
use stilla_plugin_api::{
    AppState, Error, Manifest, Plugin, Registrar, Result, State, VfsPath, Workspace,
    error_response, host, query_param, request_workspace,
};
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

pub struct Downloads;

#[derive(Debug, Clone, Serialize)]
pub struct Job {
    pub id: Uuid,
    #[serde(skip)]
    pub org: Uuid,
    pub title: String,
    pub source: String,
    pub original_url: Option<String>,
    pub folder: String,
    /// queued, running, done, failed, cancelled
    pub status: String,
    pub received: u64,
    pub total: Option<u64>,
    /// When a program reports a percentage instead of bytes.
    pub percent: Option<f32>,
    pub files: Vec<String>,
    pub error: Option<String>,
    pub started: i64,
    /// The downloader's item identifier, kept in memory so failed jobs can resume.
    #[serde(skip)]
    item: String,
    /// Staged file to destination mappings make publishing safe to retry.
    #[serde(skip)]
    published: HashMap<String, String>,
    #[serde(skip)]
    cancel: Arc<AtomicBool>,
}

static JOBS: LazyLock<Mutex<HashMap<Uuid, Job>>> = LazyLock::new(Default::default);

fn update(id: Uuid, f: impl FnOnce(&mut Job)) {
    if let Some(j) = JOBS.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&id) {
        f(j);
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub use stilla_plugin_api::services::forbidden_ip as forbidden;

async fn check_url(url: &reqwest::Url) -> Result<()> {
    stilla_plugin_api::services::check_public_url(url).await
}

fn client() -> reqwest::Client {
    static C: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(services::USER_AGENT)
            .connect_timeout(Duration::from_secs(15))
            // Redirects are followed by hand, each hop checked.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("a download client")
    })
    .clone()
}

/// Download one URL into `file`, following up to 8 checked redirects.
async fn fetch_http(
    job: Uuid,
    url: &str,
    file: &Path,
    size_hint: Option<u64>,
    headers: &[(String, String)],
    cancel: &AtomicBool,
) -> Result<String> {
    let mut url =
        reqwest::Url::parse(url).map_err(|e| Error::BadRequest(format!("bad link: {e}")))?;
    let offset = tokio::fs::metadata(file)
        .await
        .map(|m| m.len())
        .unwrap_or(0);
    let mut hops = 0;
    let res = loop {
        check_url(&url).await?;
        let mut req = client().get(url.clone());
        if offset > 0 {
            req = req.header(reqwest::header::RANGE, format!("bytes={offset}-"));
        }
        for (k, v) in headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let res = req.send().await.map_err(services::net)?;
        if res.status().is_redirection() {
            hops += 1;
            let loc = res
                .headers()
                .get("location")
                .and_then(|l| l.to_str().ok())
                .ok_or_else(|| Error::BadRequest("a redirect without a location".into()))?;
            url = url
                .join(loc)
                .map_err(|e| Error::BadRequest(format!("bad redirect: {e}")))?;
            if hops > 8 {
                return Err(Error::BadRequest("too many redirects".into()));
            }
            continue;
        }
        if res.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE && offset > 0 {
            let complete = res
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.rsplit('/').next())
                .and_then(|v| v.parse::<u64>().ok())
                == Some(offset);
            if complete {
                update(job, |j| {
                    j.total = Some(j.total.unwrap_or(0) + offset);
                });
                return Ok(String::new());
            }
        }
        if !res.status().is_success() && res.status() != reqwest::StatusCode::PARTIAL_CONTENT {
            return Err(Error::BadRequest(format!(
                "the server answered {}",
                res.status()
            )));
        }
        break res;
    };
    // A better name from Content-Disposition.
    let name = res
        .headers()
        .get("content-disposition")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split("filename=").nth(1))
        .map(|n| safe_name(n.trim_matches(['"', ';', ' '])));
    let append = offset > 0 && res.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    if append {
        let starts_at_offset = res
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("bytes "))
            .and_then(|v| v.split_once('-'))
            .and_then(|(start, _)| start.parse::<u64>().ok())
            == Some(offset);
        if !starts_at_offset {
            return Err(Error::BadRequest(
                "the server returned an unexpected byte range".into(),
            ));
        }
    } else if offset > 0 {
        // The server ignored Range; restart this file and correct the displayed count.
        update(job, |j| j.received = j.received.saturating_sub(offset));
    }
    let range_total = res
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit('/').next())
        .and_then(|v| v.parse::<u64>().ok());
    let total = range_total
        .or_else(|| {
            res.content_length()
                .map(|length| length + if append { offset } else { 0 })
        })
        .or(size_hint);
    update(job, |j| {
        j.total = Some(j.total.unwrap_or(0) + total.unwrap_or(0)).filter(|t| *t > 0)
    });
    let mut opts = tokio::fs::OpenOptions::new();
    opts.create(true).write(true);
    if append {
        opts.append(true);
    } else {
        opts.truncate(true);
    }
    let mut out = opts.open(file).await.map_err(Error::Io)?;
    let mut stream = res.bytes_stream();
    while let Some(chunk) = stream.next().await {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::BadRequest("cancelled".into()));
        }
        let chunk = chunk.map_err(services::net)?;
        out.write_all(&chunk).await.map_err(Error::Io)?;
        let n = chunk.len() as u64;
        update(job, |j| j.received += n);
    }
    out.flush().await.map_err(Error::Io)?;
    Ok(name.unwrap_or_default())
}

/// Run a downloader's program in `dir`, reading `NN.N%` progress.
async fn fetch_command(
    job: Uuid,
    program: &str,
    args: &[String],
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<()> {
    let args: Vec<String> = args
        .iter()
        .map(|a| a.replace("{dir}", &dir.to_string_lossy()))
        .collect();
    let mut child = tokio::process::Command::new(program)
        .args(&args)
        .current_dir(dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(Error::Io)?;
    let stdout = child.stdout.take();
    let reader = async {
        if let Some(out) = stdout {
            use tokio::io::AsyncBufReadExt;
            let mut lines = tokio::io::BufReader::new(out).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                if let Some(p) = l
                    .split_whitespace()
                    .find_map(|w| w.strip_suffix('%')?.parse::<f32>().ok())
                {
                    update(job, |j| j.percent = Some(p.clamp(0.0, 100.0)));
                }
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
            }
        }
    };
    reader.await;
    if cancel.load(Ordering::Relaxed) {
        let _ = child.kill().await;
        return Err(Error::BadRequest("cancelled".into()));
    }
    let out = child.wait_with_output().await.map_err(Error::Io)?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("failed");
        return Err(Error::BadRequest(format!(
            "{}: {last}",
            Path::new(program)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        )));
    }
    Ok(())
}

/// The file name to keep: the one we chose, with the extension the server's
/// name (Content-Disposition) reports when they differ.
pub fn keep_name(ours: &str, server: &str) -> String {
    let ours = safe_name(ours);
    if server.is_empty() || ours == "download" {
        return if server.is_empty() {
            ours
        } else {
            server.to_string()
        };
    }
    let ext = |n: &str| {
        n.rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .filter(|e| e.len() <= 5)
    };
    match (ext(&ours), ext(server)) {
        (Some(a), Some(b)) if a != b => format!(
            "{}.{b}",
            ours.rsplit_once('.').map(|(s, _)| s).unwrap_or(&ours)
        ),
        _ => ours,
    }
}

/// Run ffmpeg with `args`, writing `out`.
async fn ffmpeg(args: &[&str], out: &Path, cancel: &AtomicBool) -> Result<()> {
    let mut cmd = tokio::process::Command::new("ffmpeg");
    cmd.args(["-v", "error", "-nostdin", "-y"])
        .args(args)
        .arg(out)
        .kill_on_drop(true);
    let child = cmd.output();
    tokio::pin!(child);
    loop {
        tokio::select! {
            r = &mut child => {
                let r = r.map_err(Error::Io)?;
                if !r.status.success() {
                    let err = String::from_utf8_lossy(&r.stderr);
                    return Err(Error::BadRequest(format!("ffmpeg: {}", err.lines().last().unwrap_or("failed"))));
                }
                return Ok(());
            }
            _ = tokio::time::sleep(Duration::from_millis(500)) => {
                if cancel.load(Ordering::Relaxed) {
                    return Err(Error::BadRequest("cancelled".into()));
                }
            }
        }
    }
}

/// A path in `dir` for `name` that is not taken (`Name (2).ext`).
async fn free_path(ws: &Workspace, dir: &VfsPath, name: &str) -> Result<VfsPath> {
    let mut p = dir.join(name)?;
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    let mut n = 2;
    while ws.fs.exists(&p).await? {
        p = dir.join(&format!("{stem} ({n}){ext}"))?;
        n += 1;
    }
    Ok(p)
}

async fn run_job(
    job: Uuid,
    ws: Arc<Workspace>,
    user: Option<Uuid>,
    source: String,
    item: String,
    dest: VfsPath,
) -> Result<Vec<String>> {
    let cancel = JOBS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&job)
        .map(|j| j.cancel.clone())
        .unwrap_or_default();
    let d = services::services()
        .downloaders
        .iter()
        .find(|d| d.info().id == source)
        .cloned()
        .ok_or_else(|| Error::NotFound(format!("downloader {source}")))?;
    let settings = services::settings(ws.org).await;
    let ctx = ServiceCtx::new(
        settings.get(&source).and_then(|s| s.key.clone()),
        "en",
        Some(
            host()
                .data_dir
                .join("cache")
                .join("downloads")
                .join(&source),
        ),
    )
    .with_ytdlp(services::ytdlp_config(&settings));
    let fetches = d.resolve(&ctx, &item).await?;
    // Stage inside the workspace. Adoption also supports destinations on another disk.
    let staging: PathBuf = ws
        .fs
        .root()
        .join(stilla_plugin_api::INTERNAL_DIR)
        .join("tmp")
        .join("downloads")
        .join(job.to_string());
    tokio::fs::create_dir_all(&staging)
        .await
        .map_err(Error::Io)?;
    let retained = directory_bytes(&staging).await?;
    update(job, |j| {
        j.received = retained;
        j.total = None;
        j.percent = None;
    });
    let mut ready_to_publish = false;
    let result = async {
        for (index, f) in fetches.iter().enumerate() {
            match f {
                Fetch::Http {
                    url,
                    name,
                    size,
                    headers,
                } => {
                    let final_name = safe_name(name);
                    let final_path = staging.join(&final_name);
                    if let Ok(meta) = tokio::fs::metadata(&final_path).await {
                        update(job, |j| j.total = Some(j.total.unwrap_or(0) + meta.len()));
                        continue;
                    }
                    let tmp = staging.join(format!(".part-{index}"));
                    let better = fetch_http(job, url, &tmp, *size, headers, &cancel).await?;
                    // Our name (from the post) wins; the server's says the type.
                    let final_name = keep_name(name, &better);
                    tokio::fs::rename(&tmp, staging.join(final_name))
                        .await
                        .map_err(Error::Io)?;
                }
                Fetch::Command { program, args } => {
                    fetch_command(job, program, args, &staging, &cancel).await?
                }
                Fetch::Stream { url, name } => {
                    let parsed = reqwest::Url::parse(url)
                        .map_err(|e| Error::BadRequest(format!("bad link: {e}")))?;
                    check_url(&parsed).await?;
                    ffmpeg(
                        &["-i", url, "-c", "copy"],
                        &staging.join(safe_name(name)),
                        &cancel,
                    )
                    .await?;
                }
                Fetch::Merge { video, audio, name } => {
                    let v = staging.join(format!(".v-{index}"));
                    fetch_http(job, video, &v, None, &[], &cancel).await?;
                    let out = staging.join(safe_name(name));
                    // Audio is optional: a silent clip has none.
                    let a = staging.join(format!(".a-{index}"));
                    let have_audio = if let Some(u) = audio {
                        fetch_http(job, u, &a, None, &[], &cancel).await?;
                        true
                    } else {
                        false
                    };
                    if have_audio {
                        let (vs, as_) = (
                            v.to_string_lossy().into_owned(),
                            a.to_string_lossy().into_owned(),
                        );
                        ffmpeg(
                            &[
                                "-i", &vs, "-i", &as_, "-map", "0:v:0", "-map", "1:a:0", "-c",
                                "copy",
                            ],
                            &out,
                            &cancel,
                        )
                        .await?;
                        let _ = tokio::fs::remove_file(&a).await;
                        let _ = tokio::fs::remove_file(&v).await;
                    } else {
                        tokio::fs::rename(&v, &out).await.map_err(Error::Io)?;
                    }
                }
                Fetch::Native { id } => {
                    let (d, id, dir, cancel) =
                        (d.clone(), id.clone(), staging.clone(), cancel.clone());
                    tokio::task::spawn_blocking(move || {
                        let progress = move |done: u64, total: Option<u64>| {
                            update(job, |j| {
                                j.received = done;
                                j.total = total.or(j.total);
                            })
                        };
                        d.fetch_native(&id, &dir, &progress, &cancel)
                    })
                    .await
                    .map_err(|e| Error::Io(std::io::Error::other(e)))??;
                }
            }
        }
        ready_to_publish = true;
        // Into the workspace, one file at a time, like uploads.
        ws.fs.mkdir_all(&dest).await?;
        let mut added = Vec::new();
        let actor = stilla_plugin_api::Actor {
            user,
            source: "download",
        };
        // Folders a download made (a MEGA folder…) keep their shape.
        let mut stack = vec![(staging.clone(), dest.clone())];
        while let Some((dir, target_dir)) = stack.pop() {
            let mut rd = tokio::fs::read_dir(&dir).await.map_err(Error::Io)?;
            while let Some(e) = rd.next_entry().await.map_err(Error::Io)? {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                let ty = e.file_type().await.map_err(Error::Io)?;
                if ty.is_dir() {
                    let sub = target_dir.join(&safe_name(&name))?;
                    ws.fs.mkdir_all(&sub).await?;
                    stack.push((e.path(), sub));
                } else if ty.is_file() {
                    let relative = e
                        .path()
                        .strip_prefix(&staging)
                        .map_err(|e| Error::Io(std::io::Error::other(e)))?
                        .to_string_lossy()
                        .replace('\\', "/");
                    let previous = JOBS
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .get(&job)
                        .and_then(|j| j.published.get(&relative))
                        .cloned();
                    if let Some(path) = previous
                        && let Ok(path) = VfsPath::parse(&path)
                        && ws.fs.exists(&path).await?
                    {
                        added.push(path.to_string());
                        continue;
                    }
                    let target = free_path(&ws, &target_dir, &safe_name(&name)).await?;
                    host()
                        .files
                        .adopt(&ws, &target, &e.path(), &Default::default(), actor)
                        .await?;
                    let target = target.to_string();
                    added.push(target.clone());
                    update(job, |j| {
                        j.published.insert(relative, target);
                        j.files = added.clone();
                    });
                }
            }
        }
        if added.is_empty() {
            return Err(Error::NotFound("the download produced no files".into()));
        }
        Ok(added)
    }
    .await;
    if let Err(error) = result {
        if ready_to_publish {
            tracing::warn!(%job, path = %staging.display(), %error, "Retained completed download after publish failure");
            return Err(Error::Io(std::io::Error::other(format!(
                "{error}. Download files retained for recovery (job {job})"
            ))));
        }
        tracing::info!(%job, path = %staging.display(), %error, "Retained partial download for resume");
        return Err(error);
    }
    let _ = tokio::fs::remove_dir_all(&staging).await;
    result
}

async fn directory_bytes(dir: &Path) -> Result<u64> {
    let mut total = 0_u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(path) = stack.pop() {
        let mut rd = tokio::fs::read_dir(path).await.map_err(Error::Io)?;
        while let Some(entry) = rd.next_entry().await.map_err(Error::Io)? {
            let ty = entry.file_type().await.map_err(Error::Io)?;
            if ty.is_dir() {
                stack.push(entry.path());
            } else if ty.is_file() {
                total = total.saturating_add(entry.metadata().await.map_err(Error::Io)?.len());
            }
        }
    }
    Ok(total)
}

macro_rules! ws_or_refuse {
    ($state:expr, $req:expr) => {
        match request_workspace(&$state, &$req).await {
            Ok(found) => found,
            Err(refusal) => return refusal,
        }
    };
}

fn usable(
    d: &Arc<dyn services::Downloader>,
    settings: &HashMap<String, services::ServiceSetting>,
) -> bool {
    let info = d.info();
    d.available() && services::usable(&info, settings.get(info.id))
}

fn facebook_video_link(value: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(value) else {
        return false;
    };
    let host = url.host_str().unwrap_or("");
    let host = host.strip_prefix("www.").unwrap_or(host);
    let host = host.strip_prefix("m.").unwrap_or(host);
    let host = host.strip_prefix("mobile.").unwrap_or(host);
    if !matches!(host, "facebook.com" | "fb.com" | "fb.watch") {
        return false;
    }
    let path = url.path();
    host == "fb.watch"
        || path.starts_with("/share/r/")
        || path.starts_with("/reel/")
        || path.starts_with("/watch")
        || path.split('/').any(|part| part == "videos")
}

async fn search(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let q = query_param(&req, "q")
        .unwrap_or_default()
        .trim()
        .to_string();
    if q.is_empty() {
        return HttpResponse::Ok().json(&json!({ "candidates": [], "errors": [] }));
    }
    let only = query_param(&req, "source").filter(|s| !s.is_empty());
    let kind = query_param(&req, "kind").filter(|s| !s.is_empty());
    let settings = services::settings(ws.org).await;
    let all: Vec<_> = services::services()
        .downloaders
        .iter()
        .filter(|d| usable(d, &settings) && only.as_deref().is_none_or(|o| o == d.info().id))
        .cloned()
        .collect();
    let link = q.starts_with("http://") || q.starts_with("https://");
    let mut candidates: Vec<DownloadCandidate> = Vec::new();
    let mut errors = Vec::new();
    for d in all {
        let info = d.info();
        if link {
            if d.handles(&q) {
                // A downloader may list what is behind the link (a folder,
                // a post's pictures). If it fails, try the next source.
                let ctx = ServiceCtx::new(
                    settings.get(info.id).and_then(|s| s.key.clone()),
                    "en",
                    None,
                )
                .with_ytdlp(services::ytdlp_config(&settings));
                match d.search(&ctx, &q, kind.as_deref()).await {
                    Ok(listed) if !listed.is_empty() => {
                        candidates.extend(listed);
                        continue;
                    }
                    Err(_e) => {
                        // A URL is offered to every source that might handle it.
                        // Unsupported links are normal here; one source's failure
                        // should not obscure a result from another source.
                        continue;
                    }
                    Ok(_) => {}
                }
                candidates.push(DownloadCandidate {
                    source: info.id.into(),
                    id: q.clone(),
                    title: sources::name_from_url(&q),
                    subtitle: format!("{} — {}", info.name, q),
                    page: Some(q.clone()),
                    ..Default::default()
                });
            }
            continue;
        }
        let ctx = ServiceCtx::new(
            settings.get(info.id).and_then(|s| s.key.clone()),
            "en",
            Some(
                host()
                    .data_dir
                    .join("cache")
                    .join("downloads")
                    .join(info.id),
            ),
        )
        .with_ytdlp(services::ytdlp_config(&settings));
        match d.search(&ctx, &q, kind.as_deref()).await {
            Ok(list) => candidates.extend(list),
            Err(e) => errors.push(json!({ "source": info.id, "error": e.to_string() })),
        }
    }
    let instagram_reel = reqwest::Url::parse(&q).ok().is_some_and(|url| {
        matches!(
            url.host_str(),
            Some("instagram.com" | "www.instagram.com" | "m.instagram.com")
        ) && url.path().starts_with("/reel/")
    });
    if instagram_reel && only.is_none() && candidates.iter().any(|c| c.source == "ytdlp") {
        candidates.retain(|c| c.source == "ytdlp");
        errors.retain(|error| error["source"] == "ytdlp");
        return HttpResponse::Ok().json(&json!({ "candidates": candidates, "errors": errors }));
    }
    // Facebook's public share/reel page often exposes only its poster image
    // through OpenGraph. Prefer yt-dlp's video result when it can extract one.
    if facebook_video_link(&q) && only.is_none() {
        if candidates.iter().any(|c| c.source == "ytdlp") {
            candidates.retain(|c| c.source == "ytdlp");
            errors.retain(|error| error["source"] == "ytdlp");
            return HttpResponse::Ok().json(&json!({ "candidates": candidates, "errors": errors }));
        }
        // OpenGraph often has only the poster for a Reel. Don't present that
        // image as if it were the clip when yt-dlp could not extract a video.
        candidates.retain(|c| c.source != "social" || c.kind.as_deref() != Some("file"));
    }
    // A link one downloader understands: drop the generic "this link" results.
    if link
        && candidates
            .iter()
            .any(|c| c.source != "link" && c.source != "ytdlp")
    {
        candidates.retain(|c| c.source != "link" && c.source != "ytdlp");
    }
    HttpResponse::Ok().json(&json!({ "candidates": candidates, "errors": errors }))
}

#[derive(Deserialize)]
struct StartBody {
    source: String,
    id: String,
    #[serde(default)]
    original_url: Option<String>,
    /// The folder to download into (a workspace path).
    folder: String,
    /// A folder to make inside it (`Night of the Living Dead (1968)`).
    #[serde(default)]
    subfolder: Option<String>,
    #[serde(default)]
    title: Option<String>,
}

async fn start(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<StartBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let settings = services::settings(ws.org).await;
    if !services::services()
        .downloaders
        .iter()
        .any(|d| d.info().id == body.source && usable(d, &settings))
    {
        return error_response(Error::BadRequest(format!(
            "{} is not available here",
            body.source
        )));
    }
    let mut dest = match VfsPath::parse(&body.folder) {
        Ok(p) => p,
        Err(e) => return error_response(e),
    };
    if let Err(e) = stilla_plugin_api::access::require(
        &caller,
        ws.org,
        &dest,
        stilla_plugin_api::access::Access::Write,
    )
    .await
    {
        return error_response(e);
    }
    if let Some(sub) = body
        .subfolder
        .as_deref()
        .map(safe_name)
        .filter(|s| !s.is_empty() && s != "download")
    {
        dest = match dest.join(&sub) {
            Ok(p) => p,
            Err(e) => return error_response(e),
        };
    }
    let id = Uuid::new_v4();
    let source_id = if body.source == "mega" {
        body.id
            .split_once('|')
            .map_or(body.id.as_str(), |(url, _)| url)
    } else {
        &body.id
    };
    let original_url = body
        .original_url
        .as_deref()
        .into_iter()
        .chain([source_id])
        .find_map(|value| {
            let value = value.trim();
            if value.len() > 8192 || value.chars().any(char::is_control) {
                return None;
            }
            let url = reqwest::Url::parse(value).ok()?;
            matches!(url.scheme(), "http" | "https").then(|| value.to_owned())
        });
    let job = Job {
        id,
        org: ws.org,
        title: body
            .title
            .clone()
            .unwrap_or_else(|| sources::name_from_url(&body.id)),
        source: body.source.clone(),
        original_url,
        folder: dest.to_string(),
        status: "running".into(),
        received: 0,
        total: None,
        percent: None,
        files: vec![],
        error: None,
        started: now_ms(),
        item: body.id.clone(),
        published: HashMap::new(),
        cancel: Arc::new(AtomicBool::new(false)),
    };
    {
        let mut jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
        // Keep the last 100 finished ones.
        if jobs.len() > 150 {
            let mut done: Vec<_> = jobs
                .values()
                .filter(|j| j.status != "running")
                .map(|j| (j.started, j.id))
                .collect();
            done.sort();
            for (_, k) in done.into_iter().take(50) {
                jobs.remove(&k);
            }
        }
        jobs.insert(id, job.clone());
    }
    tracing::info!(job = %job.id, workspace = %job.org, source = %job.source,
        title = ?job.title, original_url = ?job.original_url, "Download started");
    let (source, item, user) = (body.source.clone(), body.id.clone(), caller.user_id());
    ntex::rt::spawn(async move {
        let r = run_job(id, ws, user, source, item, dest).await;
        update(id, |j| match r {
            Ok(files) => {
                j.status = "done".into();
                j.files = files;
                j.percent = Some(100.0);
            }
            Err(e) => {
                tracing::warn!(job = %j.id, workspace = %j.org, original_url = ?j.original_url,
                    error = %e, "Download did not complete");
                j.status = if j.cancel.load(Ordering::Relaxed) {
                    "cancelled".into()
                } else {
                    "failed".into()
                };
                j.error = Some(e.to_string());
            }
        });
    });
    HttpResponse::Ok().json(&json!({ "job": job }))
}

async fn jobs(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let folder = match query_param(&req, "folder") {
        Some(folder) => match VfsPath::parse(&folder) {
            Ok(folder) => Some(folder),
            Err(e) => return error_response(e),
        },
        None => None,
    };
    let mut list: Vec<Job> = JOBS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .values()
        .filter(|j| {
            j.org == ws.org
                && folder.as_ref().is_none_or(|folder| {
                    VfsPath::parse(&j.folder).is_ok_and(|job_folder| job_folder.starts_with(folder))
                })
        })
        .cloned()
        .collect();
    list.sort_by_key(|j| std::cmp::Reverse(j.started));
    list.truncate(50);
    HttpResponse::Ok().json(&json!({ "jobs": list }))
}

#[derive(Deserialize)]
struct ResumeBody {
    id: Uuid,
}

async fn resume(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<ResumeBody>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let prior = {
        let jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
        match jobs.get(&body.id).filter(|j| j.org == ws.org) {
            Some(job) if matches!(job.status.as_str(), "failed" | "cancelled") => job.clone(),
            Some(_) => {
                return error_response(Error::BadRequest("download is not resumable yet".into()));
            }
            None => return error_response(Error::NotFound("job".into())),
        }
    };
    let dest = match VfsPath::parse(&prior.folder) {
        Ok(dest) => dest,
        Err(e) => return error_response(e),
    };
    if let Err(e) = stilla_plugin_api::access::require(
        &caller,
        ws.org,
        &dest,
        stilla_plugin_api::access::Access::Write,
    )
    .await
    {
        return error_response(e);
    }
    let settings = services::settings(ws.org).await;
    if !services::services()
        .downloaders
        .iter()
        .any(|d| d.info().id == prior.source && usable(d, &settings))
    {
        return error_response(Error::BadRequest(format!(
            "{} is not available here",
            prior.source
        )));
    }
    let job = {
        let mut jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(job) = jobs
            .get_mut(&body.id)
            .filter(|j| j.org == ws.org && matches!(j.status.as_str(), "failed" | "cancelled"))
        else {
            return error_response(Error::BadRequest("download is already running".into()));
        };
        job.status = "running".into();
        job.received = 0;
        job.total = None;
        job.percent = None;
        job.error = None;
        job.started = now_ms();
        job.cancel = Arc::new(AtomicBool::new(false));
        job.clone()
    };
    let (id, source, item, user) = (
        job.id,
        job.source.clone(),
        job.item.clone(),
        caller.user_id(),
    );
    let dest = dest.clone();
    ntex::rt::spawn(async move {
        let r = run_job(id, ws, user, source, item, dest).await;
        update(id, |j| match r {
            Ok(files) => {
                j.status = "done".into();
                j.files = files;
                j.percent = Some(100.0);
            }
            Err(e) => {
                tracing::warn!(job = %j.id, workspace = %j.org, original_url = ?j.original_url,
                    error = %e, "Download did not complete");
                j.status = if j.cancel.load(Ordering::Relaxed) {
                    "cancelled".into()
                } else {
                    "failed".into()
                };
                j.error = Some(e.to_string());
            }
        });
    });
    HttpResponse::Ok().json(&json!({ "job": job }))
}

#[derive(Deserialize)]
struct CancelBody {
    id: Uuid,
}

async fn cancel(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<CancelBody>,
) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let mut found = false;
    update(body.id, |j| {
        if j.org == ws.org {
            j.cancel.store(true, Ordering::Relaxed);
            found = true;
        }
    });
    if !found {
        return error_response(Error::NotFound("job".into()));
    }
    HttpResponse::Ok().json(&json!({ "ok": true }))
}

impl Plugin for Downloads {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: "downloads",
            name: "Downloads",
            version: env!("CARGO_PKG_VERSION"),
            api: stilla_plugin_api::API_VERSION,
        }
    }
    fn register(&self, r: &mut Registrar) {
        r.downloader(mega::Mega)
            .downloader(social::Social)
            .downloader(sources::DirectLink)
            .downloader(sources::InternetArchive)
            .downloader(sources::YtDlp)
            .routes(|cfg| {
                cfg.route("/search", web::get().to(search));
                cfg.route("/start", web::post().to(start));
                cfg.route("/jobs", web::get().to(jobs));
                cfg.route("/cancel", web::post().to(cancel));
                cfg.route("/resume", web::post().to(resume));
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facebook_video_links() {
        assert!(facebook_video_link(
            "https://www.facebook.com/share/r/1GYtyxjgJb/"
        ));
        assert!(facebook_video_link("https://www.facebook.com/reel/123"));
        assert!(facebook_video_link("https://m.facebook.com/watch/?v=123"));
        assert!(facebook_video_link("https://fb.watch/abc123/"));
        assert!(!facebook_video_link(
            "https://www.facebook.com/photo/?fbid=123"
        ));
        assert!(!facebook_video_link("https://example.org/reel/123"));
    }

    #[test]
    fn names_we_chose_win() {
        assert_eq!(
            keep_name("Bluesky - a - b [1] (2).jpg", "bafkreixyz.webp"),
            "Bluesky - a - b [1] (2).webp"
        );
        assert_eq!(keep_name("film.mp4", "film.mp4"), "film.mp4");
        assert_eq!(keep_name("x.mp4", ""), "x.mp4");
        assert_eq!(keep_name("", "server.zip"), "server.zip");
    }

    #[test]
    fn own_network_is_refused() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.0.1",
            "172.16.5.4",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(forbidden(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["93.184.216.34", "2606:4700::1111"] {
            assert!(!forbidden(ip.parse().unwrap()), "{ip}");
        }
    }
}
