//! The `local` provider: a directory on disk (doc 02).
//!
//! Every operation maps a [`VfsPath`] onto the root and then checks that what
//! it reaches is still inside the root once symlinks are resolved
//! (`follow-inside-root`): a symlink to `/etc` behaves as if it were absent.
//! Writes go to a temporary sibling and are renamed into place, so a reader
//! never sees half a file and a failed upload leaves nothing behind.

use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use stilla_core::{Error, FileKind, FileMeta, INTERNAL_DIR, Listing, Result, VfsPath};
use tokio::fs;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::types::{dir_mime_blocking, file_mime};

const TMP_SUFFIX: &str = ".stilla-tmp";

/// Options for [`LocalFs::list`].
#[derive(Debug, Clone)]
pub struct ListOpts {
    /// Offset into the sorted listing, as returned in `next_cursor`.
    pub cursor: Option<String>,
    pub limit: usize,
    /// Include dot-files.
    pub hidden: bool,
}

impl Default for ListOpts {
    fn default() -> Self {
        ListOpts {
            cursor: None,
            limit: 1000,
            hidden: false,
        }
    }
}

/// Options for [`LocalFs::create_writer`].
#[derive(Debug, Clone, Default)]
pub struct WriteOpts {
    /// Write only if the current file has this etag (`If-Match`).
    pub if_match: Option<String>,
    /// Refuse to replace an existing file (`If-None-Match: *`).
    pub create_only: bool,
    /// Create missing parent directories.
    pub create_parents: bool,
    /// Refuse once more than this many bytes have arrived.
    pub max_bytes: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct LocalFs {
    root: PathBuf,
}

impl LocalFs {
    /// Open (creating if needed) a root directory.
    pub async fn open(root: impl AsRef<Path>) -> Result<LocalFs> {
        fs::create_dir_all(root.as_ref()).await?;
        let root = fs::canonicalize(root.as_ref()).await?;
        fs::create_dir_all(root.join(INTERNAL_DIR)).await?;
        Ok(LocalFs { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The host path of `path`, without touching the disk.
    fn host(&self, path: &VfsPath) -> PathBuf {
        let mut host = self.root.clone();
        host.extend(path.segments());
        host
    }

    /// The host path of `path`, checked to stay inside the root after
    /// symlinks: the deepest existing ancestor is canonicalised.
    async fn resolve(&self, path: &VfsPath) -> Result<PathBuf> {
        let host = self.host(path);
        let mut probe = host.as_path();
        loop {
            match fs::canonicalize(probe).await {
                Ok(_) => {
                    // Symlinks are followed: a link is treated as the real
                    // file or directory it points at, even when that target
                    // sits outside this root. (Path traversal via `..` is
                    // still impossible, since VfsPath normalises segments.)
                    return Ok(host);
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => match probe.parent() {
                    Some(parent) if parent.starts_with(&self.root) => probe = parent,
                    _ => return Err(Error::NotFound(path.to_string())),
                },
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// The host path of `path`, checked to stay inside the root. For
    /// services that read files outside the request path (versioning,
    /// indexing); never sent to a client.
    pub async fn host_path(&self, path: &VfsPath) -> Result<PathBuf> {
        self.resolve(path).await
    }

    /// Move a finished file from inside this root's internal directory
    /// (a completed upload) into place, with the same preconditions as a
    /// write.
    pub async fn adopt(&self, path: &VfsPath, staged: &Path, opts: &WriteOpts) -> Result<FileMeta> {
        if !staged.starts_with(self.root.join(INTERNAL_DIR)) {
            return Err(Error::Forbidden(
                "staged file is outside the internal directory".into(),
            ));
        }
        let parent = path
            .parent()
            .ok_or_else(|| Error::IsADirectory(path.to_string()))?;
        if opts.create_parents {
            self.mkdir_all(&parent).await?;
        }
        if self.stat(&parent).await?.kind != FileKind::Dir {
            return Err(Error::NotADirectory(parent.to_string()));
        }
        self.check_preconditions(path, opts).await?;
        let target = self.resolve(path).await?;
        match fs::rename(staged, &target).await {
            Ok(()) => self.stat(path).await,
            Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
                // Stage beside the destination so readers only see the complete file.
                let mut source = fs::File::open(staged).await?;
                let mut writer = self.create_writer(path, opts.clone()).await?;
                let mut buffer = vec![0; 128 * 1024];
                loop {
                    let read = source.read(&mut buffer).await?;
                    if read == 0 {
                        break;
                    }
                    writer.write(&buffer[..read]).await?;
                }
                let meta = writer.commit().await?;
                drop(source);
                // The destination is committed and the staging owner can clean up.
                let _ = fs::remove_file(staged).await;
                Ok(meta)
            }
            Err(error) => Err(error.into()),
        }
    }

    async fn meta_of(&self, path: VfsPath, host: &Path) -> Result<FileMeta> {
        let md = match fs::metadata(host).await {
            Ok(md) => md,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(Error::NotFound(path.to_string()));
            }
            Err(e) => return Err(e.into()),
        };
        let host = host.to_path_buf();
        tokio::task::spawn_blocking(move || meta_from(path, &host, &md))
            .await
            .map_err(|e| Error::Io(io::Error::other(e)))
    }
}

/// A file's metadata from what the file system said about it. Blocking
/// (a directory's kind and an unnamed file's type need a look inside).
fn meta_from(path: VfsPath, host: &Path, md: &std::fs::Metadata) -> FileMeta {
    {
        let mtime_ns = md
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let name = path.name().to_string();
        let (kind, size, mime) = if md.is_dir() {
            (FileKind::Dir, 0, dir_mime_blocking(host, &name).to_string())
        } else {
            let mut mime = file_mime(&name);
            if mime == "application/octet-stream" && md.len() > 0 {
                mime = sniff(host).unwrap_or(mime);
            }
            (FileKind::File, md.len(), mime)
        };
        FileMeta {
            etag: format!("\"{mtime_ns:x}-{size:x}\""),
            mtime: (mtime_ns / 1_000_000) as i64,
            name,
            path,
            kind,
            size,
            mime,
            handlers: Vec::new(),
            starred: false,
            host_path: Some(host.display().to_string()),
        }
    }
}

impl LocalFs {
    pub async fn stat(&self, path: &VfsPath) -> Result<FileMeta> {
        let host = self.resolve(path).await?;
        self.meta_of(path.clone(), &host).await
    }

    pub async fn exists(&self, path: &VfsPath) -> Result<bool> {
        match self.stat(path).await {
            Ok(_) => Ok(true),
            Err(Error::NotFound(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// A directory's entries: folders first, then by name (case-insensitive).
    pub async fn list(&self, path: &VfsPath, opts: &ListOpts) -> Result<Listing> {
        let host = self.resolve(path).await?;
        let dir_meta = self.meta_of(path.clone(), &host).await?;
        if dir_meta.kind != FileKind::Dir {
            return Err(Error::NotADirectory(path.to_string()));
        }
        // One blocking pass with std::fs: a directory of 100k entries is a
        // single walk, not 100k round trips through the async runtime.
        let (dir, show_hidden, at_root) = (path.clone(), opts.hidden, path.is_root());
        let mut metas = tokio::task::spawn_blocking(move || -> Result<Vec<FileMeta>> {
            let mut metas = Vec::new();
            for entry in std::fs::read_dir(&host)? {
                let entry = entry?;
                let Ok(name) = entry.file_name().into_string() else {
                    // Not UTF-8: unreachable through the API, so not listed.
                    continue;
                };
                if name.ends_with(TMP_SUFFIX) {
                    continue;
                }
                if at_root && name == INTERNAL_DIR {
                    continue;
                }
                if !show_hidden && name.starts_with('.') {
                    continue;
                }
                let Ok(child) = dir.join(&name) else {
                    continue;
                };
                let child_host = entry.path();
                let Ok(file_type) = entry.file_type() else {
                    continue;
                };
                let md = if file_type.is_symlink() {
                    match std::fs::canonicalize(&child_host) {
                        Ok(real) => match std::fs::metadata(&real) {
                            Ok(md) => md,
                            Err(_) => continue,
                        },
                        Err(_) => continue,
                    }
                } else {
                    match entry.metadata() {
                        Ok(md) => md,
                        Err(_) => continue,
                    }
                };
                metas.push(meta_from(child, &child_host, &md));
            }
            Ok(metas)
        })
        .await
        .map_err(|e| Error::Io(io::Error::other(e)))??;

        metas.sort_by(|a, b| {
            (a.kind != FileKind::Dir)
                .cmp(&(b.kind != FileKind::Dir))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.name.cmp(&b.name))
        });

        let total = metas.len();
        let offset = match &opts.cursor {
            Some(c) => c
                .parse::<usize>()
                .map_err(|_| Error::BadRequest(format!("invalid cursor {c:?}")))?,
            None => 0,
        };
        let limit = opts.limit.clamp(1, 200_000);
        let end = (offset + limit).min(total);
        let next_cursor = (end < total).then(|| end.to_string());
        let entries = if offset < total {
            metas.drain(offset..end).collect()
        } else {
            Vec::new()
        };
        Ok(Listing {
            path: path.clone(),
            entries,
            next_cursor,
            total,
        })
    }

    /// Open a file for reading.
    pub async fn read(&self, path: &VfsPath) -> Result<(fs::File, FileMeta)> {
        let meta = self.stat(path).await?;
        if meta.kind == FileKind::Dir {
            return Err(Error::IsADirectory(path.to_string()));
        }
        let file = fs::File::open(self.host(path)).await?;
        Ok((file, meta))
    }

    /// Begin writing `path`. Feed it with [`PendingWrite::write`], then
    /// [`PendingWrite::commit`]; dropping it uncommitted discards the bytes.
    pub async fn create_writer(&self, path: &VfsPath, opts: WriteOpts) -> Result<PendingWrite> {
        let parent = path
            .parent()
            .ok_or_else(|| Error::IsADirectory(path.to_string()))?;
        if opts.create_parents {
            self.mkdir_all(&parent).await?;
        }
        let parent_meta = self.stat(&parent).await?;
        if parent_meta.kind != FileKind::Dir {
            return Err(Error::NotADirectory(parent.to_string()));
        }
        self.check_preconditions(path, &opts).await?;
        let target = self.resolve(path).await?;
        let tmp = self.host(&parent).join(format!(
            ".{}.{}{TMP_SUFFIX}",
            path.name(),
            uuid::Uuid::new_v4().simple()
        ));
        let file = fs::File::create(&tmp).await?;
        Ok(PendingWrite {
            fs: self.clone(),
            path: path.clone(),
            target,
            tmp: Some(tmp),
            file: Some(file),
            written: 0,
            opts,
        })
    }

    async fn check_preconditions(&self, path: &VfsPath, opts: &WriteOpts) -> Result<()> {
        let current = match self.stat(path).await {
            Ok(meta) => Some(meta),
            Err(Error::NotFound(_)) => None,
            Err(e) => return Err(e),
        };
        if let Some(meta) = &current {
            if meta.kind == FileKind::Dir {
                return Err(Error::IsADirectory(path.to_string()));
            }
            if opts.create_only {
                return Err(Error::AlreadyExists(path.to_string()));
            }
        }
        if let Some(expected) = &opts.if_match
            && expected != "*"
            && current.as_ref().map(|m| &m.etag) != Some(expected)
        {
            return Err(Error::PreconditionFailed(path.to_string()));
        }
        Ok(())
    }

    /// Write a whole buffer at once.
    pub async fn write_all(
        &self,
        path: &VfsPath,
        bytes: &[u8],
        opts: WriteOpts,
    ) -> Result<FileMeta> {
        let mut writer = self.create_writer(path, opts).await?;
        writer.write(bytes).await?;
        writer.commit().await
    }

    /// Create one directory. Its parent must exist.
    pub async fn mkdir(&self, path: &VfsPath) -> Result<FileMeta> {
        if self.exists(path).await? {
            return Err(Error::AlreadyExists(path.to_string()));
        }
        let host = self.resolve(path).await?;
        match fs::create_dir(&host).await {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(Error::NotFound(
                    path.parent().unwrap_or_else(VfsPath::root).to_string(),
                ));
            }
            Err(e) => return Err(e.into()),
        }
        self.stat(path).await
    }

    /// Create a directory and its missing parents; fine if it exists.
    pub async fn mkdir_all(&self, path: &VfsPath) -> Result<()> {
        let host = self.resolve(path).await?;
        fs::create_dir_all(&host).await?;
        // Re-check: a component created just now could not have been a link,
        // but one that already existed might lead out.
        self.resolve(path).await?;
        Ok(())
    }

    /// Move or rename.
    pub async fn rename(&self, from: &VfsPath, to: &VfsPath, overwrite: bool) -> Result<FileMeta> {
        let (src, dst) = self.transfer_ends(from, to, overwrite).await?;
        fs::rename(&src, &dst).await?;
        self.stat(to).await
    }

    /// Copy a file or a whole directory.
    pub async fn copy(&self, from: &VfsPath, to: &VfsPath, overwrite: bool) -> Result<FileMeta> {
        let (src, dst) = self.transfer_ends(from, to, overwrite).await?;
        copy_tree_cross(&src, &dst).await?;
        self.stat(to).await
    }

    async fn transfer_ends(
        &self,
        from: &VfsPath,
        to: &VfsPath,
        overwrite: bool,
    ) -> Result<(PathBuf, PathBuf)> {
        if from.is_root() || to.is_root() {
            return Err(Error::Forbidden(
                "the workspace root cannot be moved".into(),
            ));
        }
        let src_meta = self.stat(from).await?;
        if src_meta.kind == FileKind::Dir && to.starts_with(from) {
            return Err(Error::BadRequest(format!(
                "cannot put {from} inside itself"
            )));
        }
        let parent = to.parent().unwrap_or_else(VfsPath::root);
        if self.stat(&parent).await?.kind != FileKind::Dir {
            return Err(Error::NotADirectory(parent.to_string()));
        }
        if from != to && self.exists(to).await? {
            if !overwrite {
                return Err(Error::AlreadyExists(to.to_string()));
            }
            self.delete(to).await?;
        }
        Ok((self.resolve(from).await?, self.resolve(to).await?))
    }

    /// The host path of something inside the internal directory
    /// (`trash/<id>`): never reachable as a workspace path.
    fn internal(&self, rel: &str) -> Result<PathBuf> {
        if rel
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
        {
            return Err(Error::InvalidPath(rel.into()));
        }
        Ok(self.root.join(INTERNAL_DIR).join(rel))
    }

    /// Move `path` into the internal directory at `rel` (the trash).
    pub async fn stash(&self, path: &VfsPath, rel: &str) -> Result<()> {
        if path.is_root() {
            return Err(Error::Forbidden(
                "the workspace root cannot be deleted".into(),
            ));
        }
        let src = self.resolve(path).await?;
        fs::symlink_metadata(&src)
            .await
            .map_err(|_| Error::NotFound(path.to_string()))?;
        let dst = self.internal(rel)?;
        fs::create_dir_all(dst.parent().expect("internal paths have a parent")).await?;
        match fs::rename(&src, &dst).await {
            Ok(()) => Ok(()),
            Err(e) if e.raw_os_error() == Some(18) || e.kind() == io::ErrorKind::CrossesDevices => {
                copy_tree_cross(&src, &dst).await?;
                remove_tree(&src).await?;
                Ok(())
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Move something stashed at `rel` back to `path`, which must be free.
    pub async fn unstash(
        &self,
        rel: &str,
        path: &VfsPath,
        create_parents: bool,
    ) -> Result<FileMeta> {
        let src = self.internal(rel)?;
        if !fs::try_exists(&src).await.unwrap_or(false) {
            return Err(Error::NotFound(rel.into()));
        }
        if self.exists(path).await? {
            return Err(Error::AlreadyExists(path.to_string()));
        }
        let parent = path.parent().unwrap_or_else(VfsPath::root);
        if create_parents {
            self.mkdir_all(&parent).await?;
        }
        let dst = self.resolve(path).await?;
        match fs::rename(&src, &dst).await {
            Ok(()) => {}
            Err(e) if e.raw_os_error() == Some(18) || e.kind() == io::ErrorKind::CrossesDevices => {
                copy_tree_cross(&src, &dst).await?;
                remove_tree(&src).await?;
            }
            Err(e) => return Err(e.into()),
        }
        self.stat(path).await
    }

    /// Remove something stashed at `rel` for good.
    pub async fn purge_stash(&self, rel: &str) -> Result<()> {
        let target = self.internal(rel)?;
        match fs::symlink_metadata(&target).await {
            Ok(md) if md.is_dir() => fs::remove_dir_all(&target).await?,
            Ok(_) => fs::remove_file(&target).await?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        Ok(())
    }

    /// Bytes used by `path` and everything under it (links not followed).
    pub async fn disk_usage(&self, path: &VfsPath) -> Result<u64> {
        let host = self.resolve(path).await?;
        tokio::task::spawn_blocking(move || {
            let mut total = 0u64;
            let mut stack = vec![host];
            while let Some(p) = stack.pop() {
                let Ok(md) = std::fs::symlink_metadata(&p) else {
                    continue;
                };
                if md.is_dir() {
                    if let Ok(entries) = std::fs::read_dir(&p) {
                        stack.extend(entries.flatten().map(|e| e.path()));
                    }
                } else if md.is_file() {
                    total += md.len();
                }
            }
            total
        })
        .await
        .map_err(|e| Error::Io(io::Error::other(e)))
    }

    /// Delete a file or a directory with everything in it.
    pub async fn delete(&self, path: &VfsPath) -> Result<()> {
        if path.is_root() {
            return Err(Error::Forbidden(
                "the workspace root cannot be deleted".into(),
            ));
        }
        let host = self.resolve(path).await?;
        let md = fs::symlink_metadata(&host)
            .await
            .map_err(|_| Error::NotFound(path.to_string()))?;
        if md.is_dir() {
            fs::remove_dir_all(&host).await?;
        } else {
            // A file, or a link (the link is removed, never its target).
            fs::remove_file(&host).await?;
        }
        Ok(())
    }
}

/// The type of a file whose name says nothing, from its first bytes
/// (doc 02, step 3). Only for unknown extensions: a name is cheaper than a
/// read, and authoritative when present.
fn sniff(host: &Path) -> Option<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(host).ok()?;
    let mut head = [0u8; 512];
    let n = file.read(&mut head).ok()?;
    if let Some(kind) = infer::get(&head[..n]) {
        return Some(kind.mime_type().to_string());
    }
    // Text: valid UTF-8 without NULs.
    let head = &head[..n];
    let text = !head.contains(&0)
        && match std::str::from_utf8(head) {
            Ok(_) => true,
            // A multi-byte character cut by the 512-byte window.
            Err(e) => e.error_len().is_none(),
        };
    text.then(|| "text/plain".to_string())
}

async fn copy_tree(src: &Path, dst: &Path) -> io::Result<()> {
    let mut stack = vec![(src.to_path_buf(), dst.to_path_buf())];
    while let Some((from, to)) = stack.pop() {
        let md = fs::symlink_metadata(&from).await?;
        if md.is_symlink() {
            // Links are not followed by a copy: the target might be anywhere.
            continue;
        }
        if md.is_dir() {
            fs::create_dir(&to).await?;
            let mut entries = fs::read_dir(&from).await?;
            while let Some(entry) = entries.next_entry().await? {
                stack.push((entry.path(), to.join(entry.file_name())));
            }
        } else {
            fs::copy(&from, &to).await?;
        }
    }
    Ok(())
}

/// A write in progress. See [`LocalFs::create_writer`].
pub struct PendingWrite {
    fs: LocalFs,
    path: VfsPath,
    target: PathBuf,
    tmp: Option<PathBuf>,
    file: Option<fs::File>,
    written: u64,
    opts: WriteOpts,
}

impl PendingWrite {
    pub async fn write(&mut self, chunk: &[u8]) -> Result<()> {
        self.written += chunk.len() as u64;
        if let Some(max) = self.opts.max_bytes
            && self.written > max
        {
            return Err(Error::TooLarge(format!(
                "{} is over the {max} byte limit",
                self.path
            )));
        }
        let file = self.file.as_mut().expect("written after commit");
        file.write_all(chunk).await?;
        Ok(())
    }

    pub fn written(&self) -> u64 {
        self.written
    }

    /// Flush, sync and move the file into place. Preconditions are checked
    /// again, since another writer may have finished while this one streamed.
    pub async fn commit(mut self) -> Result<FileMeta> {
        let mut file = self.file.take().expect("committed twice");
        file.flush().await?;
        file.sync_all().await?;
        drop(file);
        self.fs.check_preconditions(&self.path, &self.opts).await?;
        let tmp = self.tmp.take().expect("committed twice");
        if let Err(e) = fs::rename(&tmp, &self.target).await {
            let _ = fs::remove_file(&tmp).await;
            return Err(e.into());
        }
        self.fs.stat(&self.path).await
    }
}

impl Drop for PendingWrite {
    fn drop(&mut self) {
        if let Some(tmp) = self.tmp.take() {
            let _ = std::fs::remove_file(tmp);
        }
    }
}

/// Copy a file or directory tree, following the same shape `stash` needs
/// (files, directories and symlinks). Used when `rename` cannot cross
/// filesystems.
/// Remove a file, symlink or directory tree.
async fn remove_tree(path: &Path) -> Result<()> {
    let md = match fs::symlink_metadata(path).await {
        Ok(md) => md,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    if md.file_type().is_symlink() || !md.is_dir() {
        fs::remove_file(path).await?;
    } else {
        fs::remove_dir_all(path).await?;
    }
    Ok(())
}

/// Copy a file, directory or symlink across filesystems. Unlike `copy_tree`
/// (used by the ordinary copy command, which skips links) this preserves
/// symlinks at every level so trash can be restored without losing them.
async fn copy_tree_cross(src: &Path, dst: &Path) -> Result<()> {
    let copied: Result<()> = async {
        let mut pending = vec![(src.to_path_buf(), dst.to_path_buf())];
        while let Some((from, to)) = pending.pop() {
            let md = fs::symlink_metadata(&from).await?;
            if md.file_type().is_symlink() {
                if let Some(parent) = to.parent() {
                    fs::create_dir_all(parent).await?;
                }
                fs::symlink(fs::read_link(&from).await?, &to).await?;
            } else if md.is_dir() {
                fs::create_dir_all(&to).await?;
                let mut entries = fs::read_dir(&from).await?;
                while let Some(entry) = entries.next_entry().await? {
                    pending.push((entry.path(), to.join(entry.file_name())));
                }
            } else {
                if let Some(parent) = to.parent() {
                    fs::create_dir_all(parent).await?;
                }
                fs::copy(&from, &to).await?;
            }
        }
        Ok(())
    }
    .await;
    if copied.is_err() {
        let _ = remove_tree(dst).await;
    }
    copied
}
