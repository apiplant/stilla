//! Keeping the search index (and history) in step with the files (doc 04).
//!
//! Three ways a change reaches the index:
//!
//! 1. **Stilla's own writes** come through [`crate::Files`], whose events
//!    queue an `index` job per file (deduplicated while queued).
//! 2. **Edits made outside Stilla** are seen by a watcher per open workspace
//!    (`notify`, debounced). They are indexed, captured into history as
//!    `external`, and announced on the event stream, so open views update.
//! 3. **A `scan`** walks a workspace (or a folder) and reconciles it with the
//!    index by modification time: at start-up, after a move, and whenever
//!    the watcher could have missed something.
//!
//! Index writes are committed by a ticker, so a save is searchable within
//! about a second.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use notify::{RecursiveMode, Watcher};
use serde_json::json;
use stilla_core::{FileKind, FsEvent, INTERNAL_DIR, VfsPath};
use stilla_jobs::{Job, NewJob};
use stilla_search::{Entry, MAX_BODY};
use stilla_versions::Origin;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::files::OrgEvent;
use crate::{Stilla, Workspace};

/// Files larger than this are indexed by name only.
const MAX_TEXT_FILE: u64 = 2 * 1024 * 1024;
/// More watcher changes than this in one batch are handled by folder scans.
const BURST: usize = 200;
/// Trash older than this is purged (doc 06).
pub const TRASH_DAYS: i64 = 30;

/// Whether a file's contents are worth indexing as text.
pub fn is_text(mime: &str) -> bool {
    mime.starts_with("text/")
        || mime.contains("json")
        || mime.contains("yaml")
        || mime.contains("xml")
        || mime.contains("toml")
        || mime.starts_with("application/vnd.stilla.")
        || mime == "application/javascript"
        || mime == "application/x-sh"
}

/// The text (and links) of a file: a plugin's extractor when one matches,
/// else the file itself when it is text.
fn read_text(
    host: &Path,
    size: u64,
    mime: &str,
    extractor: Option<&Arc<dyn crate::extract::Extractor>>,
) -> (Option<String>, Option<Vec<Uuid>>) {
    if size > MAX_TEXT_FILE || !(is_text(mime) || extractor.is_some()) {
        return (None, None);
    }
    let Ok(bytes) = std::fs::read(host) else {
        return (None, None);
    };
    let name = host.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if let Some(found) = extractor.and_then(|e| e.extract(name, &bytes)) {
        let mut text = found.text;
        truncate(&mut text);
        return (Some(text), Some(found.links));
    }
    if !is_text(mime) {
        return (None, None);
    }
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    truncate(&mut text);
    (Some(text), None)
}

fn truncate(text: &mut String) {
    if text.len() > MAX_BODY {
        let mut end = MAX_BODY;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
}

/// The workspace path of a host path under `root`, unless it is something
/// never indexed (the internal directory, a temporary file, git's insides).
fn vfs_path(root: &Path, host: &Path) -> Option<VfsPath> {
    let rel = host.strip_prefix(root).ok()?;
    let mut segments = Vec::new();
    for c in rel.components() {
        let s = c.as_os_str().to_str()?;
        if s == ".git" || s.ends_with(".stilla-tmp") {
            return None;
        }
        segments.push(s);
    }
    if segments.first() == Some(&INTERNAL_DIR) {
        return None;
    }
    VfsPath::parse(&segments.join("/")).ok()
}

fn mtime_ms(md: &std::fs::Metadata) -> i64 {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Walk `start` (inside `root`), blocking: every entry with its metadata.
/// Symlinks that stay inside the root are followed and treated as the real
/// file or directory they point at (their target's metadata and contents are
/// used); links that escape the root, or are dangling, are skipped.
fn walk(root: &Path, start: &Path) -> Vec<(VfsPath, PathBuf, std::fs::Metadata)> {
    let mut out = Vec::new();
    let mut stack = vec![start.to_path_buf()];
    // Canonical paths already descended into, to avoid following a link cycle.
    let mut seen: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    seen.insert(std::fs::canonicalize(start).unwrap_or_else(|_| start.to_path_buf()));
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let host = entry.path();
            let Some(path) = vfs_path(root, &host) else {
                continue;
            };
            let Ok(sm) = std::fs::symlink_metadata(&host) else {
                continue;
            };
            // Resolve links: a link is followed even when its target sits
            // outside the root, so linked folders are indexed too.
            let (md, follow) = if sm.is_symlink() {
                match std::fs::canonicalize(&host) {
                    Ok(real) => match std::fs::metadata(&real) {
                        Ok(m) => (m, Some(real)),
                        Err(_) => continue,
                    },
                    Err(_) => continue,
                }
            } else {
                (sm, None)
            };
            if md.is_dir() {
                let target = follow.unwrap_or_else(|| host.clone());
                let canon = std::fs::canonicalize(&target).unwrap_or_else(|_| target.clone());
                if seen.insert(canon) {
                    stack.push(target);
                }
            }
            out.push((path, host, md));
        }
    }
    out
}

struct Watchers {
    watchers: HashMap<Uuid, notify::RecommendedWatcher>,
}

#[derive(Clone)]
pub struct Indexing {
    stilla: Arc<Stilla>,
    watchers: Arc<Mutex<Watchers>>,
    changes: mpsc::UnboundedSender<(Uuid, PathBuf)>,
}

impl Indexing {
    /// Register the job handlers, start the watchers' debouncer, the event
    /// subscriber and the commit ticker. Call once, from the server's runtime.
    pub fn start(stilla: Arc<Stilla>) -> Indexing {
        let (tx, rx) = mpsc::unbounded_channel();
        let indexing = Indexing {
            stilla: stilla.clone(),
            watchers: Arc::new(Mutex::new(Watchers {
                watchers: HashMap::new(),
            })),
            changes: tx,
        };

        let jobs = &stilla.jobs;
        let me = indexing.clone();
        jobs.register("index", move |job| {
            let me = me.clone();
            async move { me.index_job(job).await }
        });
        let me = indexing.clone();
        jobs.register("scan", move |job| {
            let me = me.clone();
            async move { me.scan_job(job).await }
        });
        let me = indexing.clone();
        jobs.register("retention", move |_job| {
            let me = me.clone();
            async move { me.retention().await }
        });
        let me = indexing.clone();
        jobs.register("trash_purge", move |_job| {
            let me = me.clone();
            async move { me.purge_trash().await }
        });

        // Watch every workspace as it opens; let go when it is renamed or
        // deleted (its index goes with it: it is rebuilt by the next scan).
        let me = indexing.clone();
        stilla.workspaces.on_open(move |ws| me.watch(&ws));
        let me = indexing.clone();
        stilla.workspaces.on_close(move |org, dir| {
            if let Ok(mut w) = me.watchers.lock() {
                w.watchers.remove(&org);
            }
            if let Err(e) = me.stilla.search.destroy(dir) {
                tracing::warn!(dir, error = %e, "could not remove a search index");
            }
            let jobs = me.stilla.jobs.clone();
            tokio::spawn(async move {
                let _ = jobs.enqueue(scan(org, None)).await;
            });
        });

        tokio::spawn(indexing.clone().debounce(rx));
        tokio::spawn(indexing.clone().follow_events());
        let search = stilla.search.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_millis(300));
            loop {
                tick.tick().await;
                let s = search.clone();
                let _ = tokio::task::spawn_blocking(move || s.commit_all_due()).await;
            }
        });
        indexing
    }

    /// Queue a scan of every workspace and the daily trash purge.
    pub async fn schedule_startup(&self) -> anyhow::Result<()> {
        for org in self.stilla.workspaces.known().await? {
            self.stilla.jobs.enqueue(scan(org, None)).await?;
        }
        for daily in ["trash_purge", "retention"] {
            self.stilla
                .jobs
                .enqueue(
                    NewJob::new(daily, json!({}))
                        .dedupe(daily)
                        .delay(Duration::from_secs(60)),
                )
                .await?;
        }
        Ok(())
    }

    /// Prune history by the retention rules, every workspace; then again
    /// tomorrow.
    async fn retention(&self) -> anyhow::Result<()> {
        for org in self.stilla.workspaces.known().await? {
            let ws = self.stilla.workspaces.get_known(org).await?;
            let (versions, chunks) = self.stilla.files.versions.prune(org, &ws.slug).await?;
            if versions > 0 {
                tracing::info!(%org, versions, chunks, "pruned history");
            }
        }
        self.stilla
            .jobs
            .enqueue(
                NewJob::new("retention", json!({}))
                    .dedupe("retention")
                    .delay(Duration::from_secs(24 * 3600)),
            )
            .await?;
        Ok(())
    }

    fn watch(&self, ws: &Arc<Workspace>) {
        let org = ws.org;
        let tx = self.changes.clone();
        let made = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(event) = res {
                if matches!(event.kind, notify::EventKind::Access(_)) {
                    return;
                }
                for path in event.paths {
                    let _ = tx.send((org, path));
                }
            }
        });
        let mut watcher = match made {
            Ok(w) => w,
            Err(e) => {
                tracing::warn!(%org, error = %e, "cannot watch the workspace; changes made outside Stilla are found by scans only");
                return;
            }
        };
        if let Err(e) = watcher.watch(ws.fs.root(), RecursiveMode::Recursive) {
            tracing::warn!(%org, error = %e, "cannot watch the workspace; changes made outside Stilla are found by scans only");
            return;
        }
        if let Ok(mut w) = self.watchers.lock() {
            w.watchers.insert(org, watcher);
        }
    }

    /// Gather watcher events for half a second, then act on each path once.
    async fn debounce(self, mut rx: mpsc::UnboundedReceiver<(Uuid, PathBuf)>) {
        loop {
            let Some(first) = rx.recv().await else { return };
            let mut batch: HashSet<(Uuid, PathBuf)> = HashSet::from([first]);
            let deadline = tokio::time::sleep(Duration::from_millis(500));
            tokio::pin!(deadline);
            loop {
                tokio::select! {
                    _ = &mut deadline => break,
                    next = rx.recv() => match next {
                        Some(change) => { batch.insert(change); }
                        None => break,
                    }
                }
            }
            let mut by_org: HashMap<Uuid, Vec<PathBuf>> = HashMap::new();
            for (org, host) in batch {
                by_org.entry(org).or_default().push(host);
            }
            for (org, hosts) in by_org {
                let result = if hosts.len() > BURST {
                    self.external_burst(org, &hosts).await
                } else {
                    let mut r = Ok(());
                    for host in hosts {
                        if let Err(e) = self.external_change(org, &host).await {
                            r = Err(e);
                        }
                    }
                    r
                };
                if let Err(e) = result {
                    tracing::debug!(%org, error = %e, "watcher change ignored");
                }
            }
        }
    }

    /// Many changes at once (a copy, an unpacked archive, a sync client):
    /// one scan per affected folder rather than a job per file. New files
    /// are indexed; edits to known ones are still captured into history.
    async fn external_burst(&self, org: Uuid, hosts: &[PathBuf]) -> anyhow::Result<()> {
        let ws = self.stilla.workspaces.get_known(org).await?;
        let mut dirs: Vec<VfsPath> = hosts
            .iter()
            .filter_map(|h| vfs_path(ws.fs.root(), h))
            .map(|p| p.parent().unwrap_or_else(VfsPath::root))
            .collect();
        dirs.sort();
        dirs.dedup();
        // Drop folders inside another one in the set: its scan covers them.
        let top: Vec<VfsPath> = dirs
            .iter()
            .filter(|d| !dirs.iter().any(|o| o != *d && d.starts_with(o)))
            .cloned()
            .collect();
        for dir in top {
            self.stilla.jobs.enqueue(scan(org, Some(&dir))).await?;
            self.stilla
                .files
                .announce(org, FsEvent::Modified { path: dir });
        }
        Ok(())
    }

    async fn external_change(&self, org: Uuid, host: &Path) -> anyhow::Result<()> {
        let ws = self.stilla.workspaces.get_known(org).await?;
        let Some(path) = vfs_path(ws.fs.root(), host) else {
            return Ok(());
        };
        match tokio::fs::symlink_metadata(host).await {
            Ok(md) if md.is_symlink() => {
                // Resolve: a link inside the root is treated as the real file
                // or directory it points at.
                let real = tokio::fs::canonicalize(host).await.ok();
                if let Some(real) = real {
                    if real.is_dir() {
                        self.stilla.jobs.enqueue(scan(org, Some(&path))).await?;
                        self.stilla.files.announce(
                            org,
                            FsEvent::Created {
                                path,
                                kind: FileKind::Dir,
                            },
                        );
                    } else {
                        self.stilla.jobs.enqueue(index(org, &path, true)).await?;
                        self.stilla.files.announce(org, FsEvent::Modified { path });
                    }
                }
            }
            Ok(md) if md.is_dir() => {
                // A folder appeared (perhaps moved in whole): index its tree.
                self.stilla.jobs.enqueue(scan(org, Some(&path))).await?;
                self.stilla.files.announce(
                    org,
                    FsEvent::Created {
                        path,
                        kind: FileKind::Dir,
                    },
                );
            }
            Ok(_) => {
                self.stilla.jobs.enqueue(index(org, &path, true)).await?;
                self.stilla.files.announce(org, FsEvent::Modified { path });
            }
            Err(_) => {
                self.stilla.search.remove(&ws.slug, &path)?;
                self.stilla.files.announce(org, FsEvent::Deleted { path });
            }
        }
        Ok(())
    }

    /// Stilla's own changes, from the event stream.
    async fn follow_events(self) {
        let mut rx = self.stilla.files.subscribe();
        loop {
            let OrgEvent { org, event } = match rx.recv().await {
                Ok(e) => e,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    // Missed some: a scan of everything catches up.
                    for org in self.stilla.workspaces.known().await.unwrap_or_default() {
                        let _ = self.stilla.jobs.enqueue(scan(org, None)).await;
                    }
                    continue;
                }
                Err(_) => return,
            };
            let result = async {
                match &event {
                    FsEvent::Created {
                        path,
                        kind: FileKind::File,
                    }
                    | FsEvent::Modified { path } => {
                        self.stilla.jobs.enqueue(index(org, path, false)).await?;
                    }
                    FsEvent::Created {
                        path,
                        kind: FileKind::Dir,
                    } => {
                        self.stilla.jobs.enqueue(scan(org, Some(path))).await?;
                    }
                    FsEvent::Deleted { path } => {
                        let ws = self.stilla.workspaces.get_known(org).await?;
                        self.stilla.search.remove(&ws.slug, path)?;
                    }
                    FsEvent::Moved { from, to } => {
                        let ws = self.stilla.workspaces.get_known(org).await?;
                        self.stilla.search.remove(&ws.slug, from)?;
                        self.stilla.jobs.enqueue(scan(org, Some(to))).await?;
                    }
                    FsEvent::Versioned { .. } => {}
                }
                anyhow::Ok(())
            }
            .await;
            if let Err(e) = result {
                tracing::warn!(%org, error = %e, "could not queue indexing");
            }
        }
    }

    async fn index_job(&self, job: Job) -> anyhow::Result<()> {
        let org = job
            .org
            .ok_or_else(|| anyhow::anyhow!("index job without a workspace"))?;
        let path = VfsPath::parse(job.payload["path"].as_str().unwrap_or_default())?;
        let external = job.payload["external"].as_bool().unwrap_or(false);
        let ws = self.stilla.workspaces.get_known(org).await?;
        let meta = match ws.fs.stat(&path).await {
            Ok(meta) => meta,
            Err(stilla_core::Error::NotFound(_)) => {
                self.stilla.search.remove(&ws.slug, &path)?;
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };
        if external && meta.kind == FileKind::File {
            // Edited outside Stilla: keep the new content in its history
            // (identical content is not stored twice).
            let origin = Origin {
                author: None,
                source: "external",
            };
            if let Err(e) = self
                .stilla
                .files
                .versions
                .snapshot(ws.org, &ws.slug, &ws.fs, &path, origin)
                .await
            {
                tracing::warn!(%path, error = %e, "could not capture an external edit");
            }
        }
        let host = ws.fs.host_path(&path).await?;
        let (search, slug) = (self.stilla.search.clone(), ws.slug.clone());
        let extractor = self.stilla.extractor_for(path.name(), &meta.mime);
        let links = tokio::task::spawn_blocking(move || {
            let (body, links) = match meta.kind {
                FileKind::File => read_text(&host, meta.size, &meta.mime, extractor.as_ref()),
                FileKind::Dir => (None, None),
            };
            search
                .upsert(
                    &slug,
                    &Entry {
                        path: meta.path,
                        kind: meta.kind,
                        mime: meta.mime,
                        size: meta.size,
                        mtime: meta.mtime,
                        body,
                    },
                )
                .map(|()| links)
        })
        .await??;
        if let Some(links) = links {
            let src = self.stilla.files.db.file_id(org, &path).await?;
            self.stilla.files.db.set_links(org, src, &links).await?;
        }
        Ok(())
    }

    /// Reconcile a workspace (or one folder of it) with its index.
    async fn scan_job(&self, job: Job) -> anyhow::Result<()> {
        let org = job
            .org
            .ok_or_else(|| anyhow::anyhow!("scan job without a workspace"))?;
        let ws = self.stilla.workspaces.get_known(org).await?;
        let start = match job.payload["path"].as_str() {
            Some(p) => VfsPath::parse(p)?,
            None => VfsPath::root(),
        };
        let start_host = ws.fs.host_path(&start).await?;
        let (search, slug, root) = (
            self.stilla.search.clone(),
            ws.slug.clone(),
            ws.fs.root().to_path_buf(),
        );
        let stilla = self.stilla.clone();
        type Scanned = (Vec<VfsPath>, Vec<(VfsPath, Vec<Uuid>)>);
        let (changed, linked): Scanned =
            tokio::task::spawn_blocking(move || -> anyhow::Result<Scanned> {
                let mut linked = Vec::new();
                let indexed = search.indexed(&slug)?;
                let mut seen = HashSet::new();
                let mut changed = Vec::new();
                let mut count = 0usize;
                for (path, host, md) in walk(&root, &start_host) {
                    seen.insert(path.as_str().to_string());
                    let mtime = mtime_ms(&md);
                    let previous = indexed.get(path.as_str()).copied();
                    if previous == Some(mtime) {
                        continue;
                    }
                    let kind = if md.is_dir() {
                        FileKind::Dir
                    } else {
                        FileKind::File
                    };
                    let mime = match kind {
                        FileKind::Dir => "inode/directory".to_string(),
                        FileKind::File => stilla_vfs::file_mime(path.name()),
                    };
                    let (body, links) = match kind {
                        FileKind::File => read_text(
                            &host,
                            md.len(),
                            &mime,
                            stilla.extractor_for(path.name(), &mime).as_ref(),
                        ),
                        FileKind::Dir => (None, None),
                    };
                    if let Some(links) = links {
                        linked.push((path.clone(), links));
                    }
                    search.upsert(
                        &slug,
                        &Entry {
                            path: path.clone(),
                            kind,
                            mime,
                            size: if md.is_dir() { 0 } else { md.len() },
                            mtime,
                            body,
                        },
                    )?;
                    // Known before and changed since: edited outside Stilla
                    // while nobody watched.
                    if previous.is_some() && kind == FileKind::File {
                        changed.push(path);
                    }
                    count += 1;
                    if count % 2000 == 0 {
                        search.commit_due(&slug, true)?;
                    }
                }
                // Whatever the index has under `start` that is gone from disk.
                for path in indexed.keys() {
                    let Ok(p) = VfsPath::parse(path) else {
                        continue;
                    };
                    if p.starts_with(&start) && p != start && !seen.contains(path) {
                        search.remove(&slug, &p)?;
                    }
                }
                search.commit_due(&slug, true)?;
                Ok((changed, linked))
            })
            .await??;
        for (path, links) in linked {
            let src = self.stilla.files.db.file_id(org, &path).await?;
            self.stilla.files.db.set_links(org, src, &links).await?;
        }
        for path in changed {
            self.stilla.jobs.enqueue(index(org, &path, true)).await?;
        }
        Ok(())
    }

    async fn purge_trash(&self) -> anyhow::Result<()> {
        for (org, item) in self.stilla.files.db.trash_expired(TRASH_DAYS).await? {
            let ws = self.stilla.workspaces.get_known(org).await?;
            self.stilla.files.purge(&ws, item.id).await?;
            tracing::info!(%org, name = item.name, "purged from the trash");
        }
        // Again tomorrow.
        self.stilla
            .jobs
            .enqueue(
                NewJob::new("trash_purge", json!({}))
                    .dedupe("trash_purge")
                    .delay(Duration::from_secs(24 * 3600)),
            )
            .await?;
        Ok(())
    }
}

fn index(org: Uuid, path: &VfsPath, external: bool) -> NewJob {
    NewJob::new("index", json!({ "path": path, "external": external }))
        .org(org)
        .dedupe(format!("index:{org}:{path}"))
}

fn scan(org: Uuid, path: Option<&VfsPath>) -> NewJob {
    let key = format!("scan:{org}:{}", path.map(VfsPath::as_str).unwrap_or("/"));
    NewJob::new("scan", json!({ "path": path }))
        .org(org)
        .dedupe(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_paths_map_to_workspace_paths() {
        let root = Path::new("/srv/ws");
        let p = |s: &str| vfs_path(root, Path::new(s)).map(|p| p.to_string());
        assert_eq!(p("/srv/ws/Notes/a.md").as_deref(), Some("/Notes/a.md"));
        assert_eq!(p("/srv/ws/.stilla/trash/x"), None);
        assert_eq!(p("/srv/ws/repo/.git/HEAD"), None);
        assert_eq!(p("/srv/ws/.a.md.123.stilla-tmp"), None);
        assert_eq!(p("/elsewhere/a"), None);
    }
}
