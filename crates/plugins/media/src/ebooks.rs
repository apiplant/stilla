//! Authenticated page rendering for the web and native ebook readers.

use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use ntex::web::{HttpRequest, HttpResponse};
use serde_json::json;
use stilla_plugin_api::{AppState, Error, FileKind, State, error_response, path_param};
use tempfile::TempDir;
use tokio::process::Command;
use tokio::sync::{Mutex, Semaphore};

const DIRECT: &[&str] = &["pdf", "epub", "kepub", "fb2", "cbz", "xps", "oxps"];
const CONVERT: &[&str] = &[
    "mobi", "azw", "azw3", "azw4", "prc", "pdb", "lit", "lrf", "fbz", "cbr", "cb7",
];

pub fn extensions() -> impl Iterator<Item = &'static str> {
    DIRECT.iter().chain(CONVERT).copied()
}

pub fn supports(ext: &str) -> bool {
    extensions().any(|format| format == ext)
}

#[derive(PartialEq, Eq)]
struct Source {
    path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
}

static CONVERTED: Mutex<VecDeque<(Source, Arc<TempDir>)>> = Mutex::const_new(VecDeque::new());
static RENDERERS: Semaphore = Semaphore::const_new(3);

async fn run(mut command: Command, limit: Duration) -> io::Result<Output> {
    command.stdin(Stdio::null()).kill_on_drop(true);
    tokio::time::timeout(limit, command.output())
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "ebook tool timed out"))?
}

fn tool_error(program: &str, error: io::Error) -> HttpResponse {
    let message = match error.kind() {
        io::ErrorKind::NotFound => format!("The server needs {program} to open this format."),
        io::ErrorKind::TimedOut => "The server took too long to open this book.".to_string(),
        _ => {
            tracing::warn!(%program, %error, "could not run ebook tool");
            "The server could not open this book.".to_string()
        }
    };
    HttpResponse::ServiceUnavailable().json(&json!({ "error": message }))
}

enum ConversionError {
    Tool(io::Error),
    Unreadable,
}

async fn converted(path: PathBuf, ext: &str) -> Result<Arc<TempDir>, ConversionError> {
    let metadata = tokio::fs::metadata(&path)
        .await
        .map_err(ConversionError::Tool)?;
    let source = Source {
        path,
        len: metadata.len(),
        modified: metadata.modified().ok(),
    };
    let mut cache = CONVERTED.lock().await;
    if let Some(index) = cache.iter().position(|(key, _)| key == &source) {
        let cached = cache.remove(index).expect("cached book");
        let dir = cached.1.clone();
        cache.push_front(cached);
        return Ok(dir);
    }

    let dir = Arc::new(tempfile::tempdir().map_err(ConversionError::Tool)?);
    let input = format!("source.{ext}");
    tokio::fs::copy(&source.path, dir.path().join(&input))
        .await
        .map_err(ConversionError::Tool)?;
    let mut command = Command::new("ebook-convert");
    command
        .current_dir(dir.path())
        .args([input.as_str(), "book.epub"])
        .env("QT_QPA_PLATFORM", "offscreen")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let result = run(command, Duration::from_secs(90))
        .await
        .map_err(ConversionError::Tool)?;
    if !result.status.success() {
        return Err(ConversionError::Unreadable);
    }
    let _ = tokio::fs::remove_file(dir.path().join(input)).await;
    cache.push_front((source, dir.clone()));
    cache.truncate(8);
    Ok(dir)
}

pub async fn read(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = match stilla_plugin_api::request_workspace(&state, &req).await {
        Ok(found) => found,
        Err(response) => return response,
    };
    let path = match path_param(&req) {
        Ok(path) => path,
        Err(error) => return error_response(error),
    };
    if let Err(error) = super::check_gallery(&ws, &caller, path.as_str()).await {
        return error_response(error);
    }
    let ext = super::names::ext(path.name());
    if !supports(&ext) {
        return error_response(Error::BadRequest(
            "This ebook format is unsupported.".into(),
        ));
    }
    let page = match stilla_plugin_api::query_param(&req, "page") {
        None => 0,
        Some(page) => match page.parse::<u32>() {
            Ok(page) if page > 0 => page,
            _ => return error_response(Error::BadRequest("Invalid ebook page number.".into())),
        },
    };
    let font = match stilla_plugin_api::query_param(&req, "font").as_deref() {
        None | Some("13") => 13,
        Some("17") => 17,
        Some("21") => 21,
        _ => return error_response(Error::BadRequest("Invalid ebook text size.".into())),
    };
    let input = match ws.fs.stat(&path).await {
        Ok(meta) if meta.kind == FileKind::File => ws.fs.host_path(&path).await,
        Ok(_) => Err(Error::BadRequest("Select an ebook file.".into())),
        Err(error) => Err(error),
    };
    let input = match input {
        Ok(path) => path,
        Err(error) => return error_response(error),
    };
    let conversion = if CONVERT.contains(&ext.as_str()) {
        match converted(input.clone(), &ext).await {
            Ok(dir) => Some(dir),
            Err(ConversionError::Tool(error)) => {
                return tool_error("Calibre (ebook-convert)", error);
            }
            Err(ConversionError::Unreadable) => return unreadable(),
        }
    } else {
        None
    };
    let input = conversion
        .as_ref()
        .map_or(input, |dir| dir.path().join("book.epub"));
    let _slot = RENDERERS.acquire().await.expect("ebook render queue");
    match render(&input, page, font).await {
        Ok(Some((mime, body))) => HttpResponse::Ok()
            .header("content-type", mime)
            .header("cache-control", "private, no-store")
            .body(body),
        Ok(None) => unreadable(),
        Err(error) => tool_error("MuPDF (mutool)", error),
    }
}

fn unreadable() -> HttpResponse {
    error_response(Error::BadRequest(
        "This book or page could not be opened. The file may be damaged, password-protected, or DRM-protected.".into(),
    ))
}

async fn render(input: &Path, page: u32, font: u8) -> io::Result<Option<(&'static str, Vec<u8>)>> {
    let dir = tempfile::tempdir()?;
    let script = dir.path().join("render.js");
    let png = dir.path().join("page.png");
    tokio::fs::write(&script, include_str!("ebook-render.js")).await?;
    let mut command = Command::new("mutool");
    command
        .arg("run")
        .arg(script)
        .arg(input)
        .arg(page.to_string())
        .arg(&png)
        .arg(font.to_string())
        .stderr(Stdio::null());
    let output = run(command, Duration::from_secs(30)).await?;
    if !output.status.success() {
        return Ok(None);
    }
    if page > 0 {
        Ok(Some(("image/png", tokio::fs::read(png).await?)))
    } else {
        let info: serde_json::Value =
            serde_json::from_slice(&output.stdout).map_err(io::Error::other)?;
        Ok(info["pages"]
            .as_u64()
            .filter(|pages| *pages > 0)
            .map(|_| ("application/json", output.stdout)))
    }
}
