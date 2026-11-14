//! MEGA links (mega.nz), through megadl-rs (github.com/apiplant/megadl-rs):
//! MEGA's own API and crypto, resumable and MAC-verified. A folder link lists
//! its files so you can pick; a file link is one download.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use megadl::download::Sink;
use stilla_plugin_api::services::{
    BoxFut, DownloadCandidate, Downloader, Fetch, KeyNeed, Progress, ServiceCtx, ServiceInfo,
};
use stilla_plugin_api::{Error, Result};

pub struct Mega;

fn is_mega(link: &str) -> bool {
    let l = link.to_ascii_lowercase();
    [
        "https://mega.nz/",
        "https://mega.co.nz/",
        "https://www.mega.nz/",
    ]
    .iter()
    .any(|p| l.starts_with(p))
}

fn err(e: String) -> Error {
    Error::BadRequest(format!("MEGA: {e}"))
}

/// `link` or `link|handle,handle` (files picked from a folder).
fn split(id: &str) -> (&str, Vec<String>) {
    match id.split_once('|') {
        Some((link, handles)) => (
            link,
            handles
                .split(',')
                .filter(|h| !h.is_empty())
                .map(str::to_string)
                .collect(),
        ),
        None => (id, vec![]),
    }
}

struct Report<'a> {
    progress: Progress<'a>,
    /// Bytes of the files finished before this one.
    before: u64,
    total: u64,
    current: u64,
    error: Option<String>,
}

impl Sink for Report<'_> {
    fn start(&mut self, _path: &Path, _remote: &str, _size: i64) {
        self.current = 0;
    }
    fn progress(&mut self, done: i64, _total: i64) {
        self.current = done.max(0) as u64;
        (self.progress)(self.before + self.current, Some(self.total));
    }
    fn done(&mut self, _path: &Path) {
        self.before += self.current;
        self.current = 0;
    }
    fn error(&mut self, path: &Path, message: &str) {
        self.error = Some(format!(
            "{}: {message}",
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        ));
    }
}

impl Downloader for Mega {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "mega",
            name: "MEGA",
            description: "Public mega.nz file and folder links (via megadl-rs). Paste a link; pick files from a folder.",
            kinds: vec!["file", "video", "audio", "game"],
            key: KeyNeed::None,
            key_help: "",
            homepage: "https://github.com/apiplant/megadl-rs",
            default_enabled: true,
        }
    }
    fn handles(&self, link: &str) -> bool {
        is_mega(link)
    }
    /// For a link: what is behind it (every file of a folder, and the whole).
    fn search<'a>(
        &'a self,
        _ctx: &'a ServiceCtx,
        query: &'a str,
        _kind: Option<&'a str>,
    ) -> BoxFut<'a, Result<Vec<DownloadCandidate>>> {
        Box::pin(async move {
            if !is_mega(query) {
                return Ok(vec![]);
            }
            let link = query.trim().to_string();
            tokio::task::spawn_blocking(move || {
                let resolved = megadl::resolve(&link, megadl::api::DEFAULT_API_URL).map_err(err)?;
                let entries = resolved.listing();
                let folder = matches!(resolved, megadl::Resolved::Folder { .. });
                let total: i64 = entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
                let mut out = Vec::new();
                if folder {
                    let root = entries
                        .first()
                        .map(|e| e.name.clone())
                        .unwrap_or_else(|| "Folder".into());
                    out.push(DownloadCandidate {
                        source: "mega".into(),
                        id: link.clone(),
                        title: format!("{root} (whole folder)"),
                        subtitle: format!("{} files", entries.iter().filter(|e| !e.is_dir).count()),
                        size: Some(total.max(0) as u64),
                        kind: Some("file".into()),
                        page: Some(link.clone()),
                        ..Default::default()
                    });
                }
                for e in entries.iter().filter(|e| !e.is_dir) {
                    out.push(DownloadCandidate {
                        source: "mega".into(),
                        id: if folder {
                            format!("{link}|{}", e.handle)
                        } else {
                            link.clone()
                        },
                        title: e.name.clone(),
                        subtitle: e.path.trim_start_matches('/').to_string(),
                        size: Some(e.size.max(0) as u64),
                        kind: Some("file".into()),
                        page: Some(link.clone()),
                        ..Default::default()
                    });
                }
                Ok(out)
            })
            .await
            .map_err(|e| Error::Io(std::io::Error::other(e)))?
        })
    }
    fn resolve<'a>(&'a self, _ctx: &'a ServiceCtx, id: &'a str) -> BoxFut<'a, Result<Vec<Fetch>>> {
        Box::pin(async move {
            if !is_mega(split(id).0) {
                return Err(Error::BadRequest("not a MEGA link".into()));
            }
            Ok(vec![Fetch::Native { id: id.to_string() }])
        })
    }
    fn fetch_native(
        &self,
        id: &str,
        dir: &Path,
        progress: Progress<'_>,
        cancel: &AtomicBool,
    ) -> Result<()> {
        let (link, handles) = split(id);
        let resolved = megadl::resolve(link, megadl::api::DEFAULT_API_URL).map_err(err)?;
        let jobs = resolved.plan(dir, &handles).map_err(err)?;
        let total: u64 = jobs.iter().map(|j| j.size.max(0) as u64).sum();
        let mut sink = Report {
            progress,
            before: 0,
            total,
            current: 0,
            error: None,
        };
        for job in &jobs {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::BadRequest("cancelled".into()));
            }
            if !megadl::download::sync_file(job, &mut sink, &|| cancel.load(Ordering::Relaxed)) {
                return Err(err(sink
                    .error
                    .take()
                    .unwrap_or_else(|| "download failed".into())));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_and_picks() {
        assert!(is_mega("https://mega.nz/file/abc#key"));
        assert!(!is_mega("https://example.org/mega.nz"));
        assert_eq!(
            split("https://mega.nz/folder/x#k|H1,H2"),
            (
                "https://mega.nz/folder/x#k",
                vec!["H1".to_string(), "H2".to_string()]
            )
        );
        assert_eq!(split("https://mega.nz/file/x#k").1.len(), 0);
    }
}
