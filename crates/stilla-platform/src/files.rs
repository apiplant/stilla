//! The one way to change files (doc 16 "every write"): each operation goes to
//! the VFS, then history, then the file index, then the event stream.
//! HTTP routes and plugins both act through [`Files`], so nothing writes
//! around versioning.

use std::path::Path;
use std::sync::Arc;

use stilla_core::{FileKind, FileMeta, FsEvent, Result, VfsPath};
use stilla_db::{EventRow, StillaDb, TrashItem, Version};
use stilla_versions::{Origin, Versions};
use stilla_vfs::{PendingWrite, WriteOpts};
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::Workspace;

/// An event, with the workspace it happened in.
#[derive(Debug, Clone)]
pub struct OrgEvent {
    pub org: Uuid,
    pub event: FsEvent,
}

/// Who is acting, for history and the activity log.
#[derive(Debug, Clone, Copy)]
pub struct Actor<'a> {
    pub user: Option<Uuid>,
    pub source: &'a str,
}

#[derive(Clone)]
pub struct Files {
    pub db: StillaDb,
    pub versions: Versions,
    /// What each person may store (writes over it are refused).
    pub quota: Arc<crate::quota::Quota>,
    events: broadcast::Sender<OrgEvent>,
}

impl Files {
    pub fn new(db: StillaDb, versions: Versions, data_dir: &Path) -> Files {
        let (events, _) = broadcast::channel(1024);
        Files {
            quota: Arc::new(crate::quota::Quota::new(db.clone(), data_dir.to_path_buf())),
            db,
            versions,
            events,
        }
    }

    /// How much a write of `new` bytes at `path` adds (what it replaces
    /// is given back).
    async fn growth(ws: &Workspace, path: &VfsPath, new: u64) -> i64 {
        let old = match ws.fs.stat(path).await {
            Ok(m) if m.kind == FileKind::File => m.size,
            _ => 0,
        };
        new as i64 - old as i64
    }

    pub fn subscribe(&self) -> broadcast::Receiver<OrgEvent> {
        self.events.subscribe()
    }

    fn emit(&self, ws: &Workspace, event: FsEvent) {
        self.announce(ws.org, event);
    }

    /// Put an event on the stream for something Stilla did not do itself
    /// (an edit seen by the watcher).
    pub fn announce(&self, org: Uuid, event: FsEvent) {
        // No subscribers is not an error.
        let _ = self.events.send(OrgEvent { org, event });
    }

    async fn log(&self, ws: &Workspace, actor: Actor<'_>, row: EventRow<'_>) {
        if let Err(e) = self
            .db
            .record_event(
                ws.org,
                EventRow {
                    user: actor.user,
                    ..row
                },
            )
            .await
        {
            tracing::warn!(error = %e, "could not record a file event");
        }
    }

    /// Before replacing a file: capture what is there if history missed it
    /// (an edit made outside Stilla). Failures only warn; the write goes on.
    async fn capture_existing(&self, ws: &Workspace, path: &VfsPath) {
        if !matches!(ws.fs.exists(path).await, Ok(true)) {
            return;
        }
        let origin = Origin {
            author: None,
            source: "external",
        };
        if let Err(e) = self
            .versions
            .snapshot(ws.org, &ws.slug, &ws.fs, path, origin)
            .await
        {
            tracing::warn!(%path, error = %e, "could not capture the previous content");
        }
    }

    /// After a file's content changed: version it, log it, announce it.
    async fn written(
        &self,
        ws: &Workspace,
        path: &VfsPath,
        existed: bool,
        actor: Actor<'_>,
    ) -> Option<Version> {
        let origin = Origin {
            author: actor.user,
            source: actor.source,
        };
        let version = match self
            .versions
            .snapshot(ws.org, &ws.slug, &ws.fs, path, origin)
            .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(%path, error = %e, "could not version a write");
                None
            }
        };
        let file_id = self.db.file_id(ws.org, path).await.ok();
        self.log(
            ws,
            actor,
            EventRow {
                file_id,
                kind: if existed { "modify" } else { "create" },
                to: Some(path),
                version_id: version.as_ref().map(|v| v.id),
                ..Default::default()
            },
        )
        .await;
        self.emit(
            ws,
            if existed {
                FsEvent::Modified { path: path.clone() }
            } else {
                FsEvent::Created {
                    path: path.clone(),
                    kind: FileKind::File,
                }
            },
        );
        if let Some(v) = &version {
            self.emit(
                ws,
                FsEvent::Versioned {
                    path: path.clone(),
                    seq: v.seq,
                },
            );
        }
        version
    }

    /// Start a streamed write; finish it with [`Files::commit`].
    pub async fn begin_write(
        &self,
        ws: &Workspace,
        path: &VfsPath,
        opts: WriteOpts,
    ) -> Result<PendingWrite> {
        ws.fs.create_writer(path, opts).await
    }

    pub async fn commit(
        &self,
        ws: &Workspace,
        path: &VfsPath,
        writer: PendingWrite,
        actor: Actor<'_>,
    ) -> Result<(FileMeta, bool)> {
        let growth = Self::growth(ws, path, writer.written()).await;
        self.quota.check(ws.org, growth).await?;
        let existed = ws.fs.exists(path).await?;
        if existed {
            self.capture_existing(ws, path).await;
        }
        let meta = writer.commit().await?;
        self.quota.adjust(ws.org, growth);
        self.written(ws, path, existed, actor).await;
        Ok((meta, existed))
    }

    /// Write a whole buffer.
    pub async fn write_all(
        &self,
        ws: &Workspace,
        path: &VfsPath,
        bytes: &[u8],
        opts: WriteOpts,
        actor: Actor<'_>,
    ) -> Result<FileMeta> {
        let mut writer = self.begin_write(ws, path, opts).await?;
        writer.write(bytes).await?;
        Ok(self.commit(ws, path, writer, actor).await?.0)
    }

    /// Put a staged file (a finished upload) in place.
    pub async fn adopt(
        &self,
        ws: &Workspace,
        path: &VfsPath,
        staged: &Path,
        opts: &WriteOpts,
        actor: Actor<'_>,
    ) -> Result<(FileMeta, bool)> {
        let size = tokio::fs::metadata(staged)
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        let growth = Self::growth(ws, path, size).await;
        self.quota.check(ws.org, growth).await?;
        let existed = ws.fs.exists(path).await?;
        if existed {
            self.capture_existing(ws, path).await;
        }
        let meta = ws.fs.adopt(path, staged, opts).await?;
        self.quota.adjust(ws.org, growth);
        self.written(ws, path, existed, actor).await;
        Ok((meta, existed))
    }

    pub async fn mkdir(
        &self,
        ws: &Workspace,
        path: &VfsPath,
        parents: bool,
        actor: Actor<'_>,
    ) -> Result<FileMeta> {
        let meta = if parents {
            ws.fs.mkdir_all(path).await?;
            ws.fs.stat(path).await?
        } else {
            ws.fs.mkdir(path).await?
        };
        self.log(
            ws,
            actor,
            EventRow {
                kind: "create",
                to: Some(path),
                ..Default::default()
            },
        )
        .await;
        self.emit(
            ws,
            FsEvent::Created {
                path: path.clone(),
                kind: FileKind::Dir,
            },
        );
        Ok(meta)
    }

    pub async fn rename(
        &self,
        ws: &Workspace,
        from: &VfsPath,
        to: &VfsPath,
        overwrite: bool,
        actor: Actor<'_>,
    ) -> Result<FileMeta> {
        if overwrite && from != to && ws.fs.exists(to).await? {
            self.db.delete_files(ws.org, to).await?;
        }
        let meta = ws.fs.rename(from, to, overwrite).await?;
        // History follows the file id (doc 16).
        self.db.move_files(ws.org, from, to).await?;
        let file_id = self.db.find_file(ws.org, to).await.ok().flatten();
        self.log(
            ws,
            actor,
            EventRow {
                file_id,
                kind: "move",
                from: Some(from),
                to: Some(to),
                ..Default::default()
            },
        )
        .await;
        self.emit(
            ws,
            FsEvent::Moved {
                from: from.clone(),
                to: to.clone(),
            },
        );
        Ok(meta)
    }

    pub async fn copy(
        &self,
        ws: &Workspace,
        from: &VfsPath,
        to: &VfsPath,
        overwrite: bool,
        actor: Actor<'_>,
    ) -> Result<FileMeta> {
        let src = ws.fs.host_path(from).await?;
        let size = tokio::task::spawn_blocking(move || {
            if src.is_dir() {
                crate::quota::measure(&src)
            } else {
                std::fs::metadata(&src).map(|m| m.len()).unwrap_or(0)
            }
        })
        .await
        .unwrap_or(0);
        self.quota.check(ws.org, size as i64).await?;
        let meta = ws.fs.copy(from, to, overwrite).await?;
        self.quota.forget(ws.org);
        // A copy starts a history of its own: version each copied file.
        let mut stack = vec![to.clone()];
        while let Some(path) = stack.pop() {
            match ws.fs.stat(&path).await?.kind {
                FileKind::File => {
                    self.written(ws, &path, false, actor).await;
                }
                FileKind::Dir => {
                    let listing = ws
                        .fs
                        .list(
                            &path,
                            &stilla_vfs::ListOpts {
                                hidden: true,
                                limit: 10_000,
                                ..Default::default()
                            },
                        )
                        .await?;
                    stack.extend(listing.entries.into_iter().map(|e| e.path));
                    self.emit(
                        ws,
                        FsEvent::Created {
                            path,
                            kind: FileKind::Dir,
                        },
                    );
                }
            }
        }
        Ok(meta)
    }

    /// Move a file or folder to the trash. Its file rows move with it, so
    /// its history and stars come back on restore.
    pub async fn trash(
        &self,
        ws: &Workspace,
        path: &VfsPath,
        actor: Actor<'_>,
    ) -> Result<TrashItem> {
        let meta = ws.fs.stat(path).await?;
        let size = match meta.kind {
            FileKind::File => meta.size,
            FileKind::Dir => ws.fs.disk_usage(path).await.unwrap_or(0),
        };
        let item = TrashItem {
            id: Uuid::new_v4(),
            original_path: path.to_string(),
            name: meta.name.clone(),
            kind: if meta.kind == FileKind::Dir {
                "dir"
            } else {
                "file"
            }
            .into(),
            size: size as i64,
            deleted_by: actor.user,
            deleted_at: String::new(),
        };
        // Capture an edit made outside Stilla before it disappears from view.
        if meta.kind == FileKind::File {
            self.capture_existing(ws, path).await;
        }
        let file_id = self.db.find_file(ws.org, path).await.ok().flatten();
        ws.fs.stash(path, &format!("trash/{}", item.id)).await?;
        self.db.trash_insert(ws.org, &item).await?;
        self.db
            .move_file_rows(ws.org, path.as_str(), &item.rows_prefix())
            .await?;
        self.log(
            ws,
            actor,
            EventRow {
                file_id,
                kind: "trash",
                from: Some(path),
                ..Default::default()
            },
        )
        .await;
        self.emit(ws, FsEvent::Deleted { path: path.clone() });
        Ok(item)
    }

    /// Bring a trashed item back to where it was (or `to`).
    pub async fn untrash(
        &self,
        ws: &Workspace,
        id: Uuid,
        to: Option<&VfsPath>,
        actor: Actor<'_>,
    ) -> Result<FileMeta> {
        let item = self.db.trash_get(ws.org, id).await?;
        let target = match to {
            Some(p) => p.clone(),
            None => VfsPath::parse(&item.original_path)?,
        };
        let meta = ws
            .fs
            .unstash(&format!("trash/{}", item.id), &target, true)
            .await?;
        self.db
            .move_file_rows(ws.org, &item.rows_prefix(), target.as_str())
            .await?;
        self.db.trash_remove(ws.org, id).await?;
        let file_id = self.db.find_file(ws.org, &target).await.ok().flatten();
        self.log(
            ws,
            actor,
            EventRow {
                file_id,
                kind: "untrash",
                to: Some(&target),
                ..Default::default()
            },
        )
        .await;
        self.emit(
            ws,
            FsEvent::Created {
                path: target.clone(),
                kind: meta.kind,
            },
        );
        Ok(meta)
    }

    /// Empty a trash item for good. Its versions stay until retention
    /// prunes them (doc 16: deleted files keep history for a while).
    pub async fn purge(&self, ws: &Workspace, id: Uuid) -> Result<()> {
        let item = self.db.trash_get(ws.org, id).await?;
        ws.fs.purge_stash(&format!("trash/{}", item.id)).await?;
        self.quota.forget(ws.org);
        self.db
            .delete_file_rows(ws.org, &item.rows_prefix())
            .await?;
        self.db.trash_remove(ws.org, id).await
    }

    /// Delete a file or folder. Its last content is already in history, so
    /// it stays restorable (doc 16).
    pub async fn delete(&self, ws: &Workspace, path: &VfsPath, actor: Actor<'_>) -> Result<()> {
        let file_id = self.db.find_file(ws.org, path).await.ok().flatten();
        ws.fs.delete(path).await?;
        self.quota.forget(ws.org);
        self.db.delete_files(ws.org, path).await?;
        self.log(
            ws,
            actor,
            EventRow {
                file_id,
                kind: "delete",
                from: Some(path),
                ..Default::default()
            },
        )
        .await;
        self.emit(ws, FsEvent::Deleted { path: path.clone() });
        Ok(())
    }

    /// Make a version the current content of its file, wherever the file
    /// lives now (or, deleted, where the version was taken; or `to`). The
    /// restore is itself a new version.
    pub async fn restore(
        &self,
        ws: &Workspace,
        version: &Version,
        to: Option<&VfsPath>,
        actor: Actor<'_>,
    ) -> Result<FileMeta> {
        let target = match to {
            Some(path) => path.clone(),
            None => match self.db.file_path(ws.org, version.file_id).await? {
                Some(current) => VfsPath::parse(&current)?,
                None => VfsPath::parse(&version.path)?,
            },
        };
        let opts = WriteOpts {
            create_parents: true,
            ..Default::default()
        };
        let mut writer = self.begin_write(ws, &target, opts).await?;
        self.versions
            .write_into(&ws.slug, version, &mut writer)
            .await?;
        let actor = Actor {
            source: "restore",
            ..actor
        };
        Ok(self.commit(ws, &target, writer, actor).await?.0)
    }
}

/// Everything Stilla's routes and plugins share.
pub struct Stilla {
    pub data_dir: std::path::PathBuf,
    pub workspaces: crate::Workspaces,
    pub files: Files,
    pub jobs: stilla_jobs::Jobs,
    pub search: stilla_search::Search,
    pub thumbs: crate::thumbs::Thumbs,
    /// Text and link extractors contributed by plugins.
    pub extractors: std::sync::RwLock<Vec<Arc<dyn crate::extract::Extractor>>>,
}

impl Stilla {
    pub async fn boot(data_dir: &Path, db: apiplant_db::Db) -> anyhow::Result<Arc<Stilla>> {
        let db = StillaDb::new(db);
        db.migrate().await?;
        let versions = Versions::new(db.clone(), data_dir.join("versions"));
        Ok(Arc::new(Stilla {
            data_dir: data_dir.to_path_buf(),
            workspaces: crate::Workspaces::new(data_dir, db.clone()),
            jobs: stilla_jobs::Jobs::new(db.clone()),
            search: stilla_search::Search::new(data_dir.join("index")),
            thumbs: crate::thumbs::Thumbs::new(data_dir),
            extractors: std::sync::RwLock::new(Vec::new()),
            files: Files::new(db, versions, data_dir),
        }))
    }

    /// The extractor for a file, if a plugin has one.
    pub fn extractor_for(
        &self,
        name: &str,
        mime: &str,
    ) -> Option<Arc<dyn crate::extract::Extractor>> {
        self.extractors
            .read()
            .ok()?
            .iter()
            .find(|e| e.matches(name, mime))
            .cloned()
    }

    /// Start background work: indexing (watchers, event follower, commit
    /// ticker), the job workers, and the start-up scans.
    pub async fn start_background(
        self: &Arc<Self>,
        workers: usize,
    ) -> anyhow::Result<crate::Indexing> {
        let indexing = crate::Indexing::start(self.clone());
        self.jobs.start(workers).await?;
        indexing.schedule_startup().await?;
        Ok(indexing)
    }
}
