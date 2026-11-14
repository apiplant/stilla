//! What the API says about a file.

use serde::Serialize;

use crate::VfsPath;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    File,
    Dir,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileMeta {
    pub path: VfsPath,
    pub name: String,
    pub kind: FileKind,
    /// Bytes; 0 for a directory.
    pub size: u64,
    /// Last modification, milliseconds since the Unix epoch.
    pub mtime: i64,
    /// For a directory, `inode/directory` or a directory kind
    /// (`inode/x-git-repo`, `inode/x-stilla-automation`).
    pub mime: String,
    /// A strong validator for `If-Match` / `If-None-Match`, quoted.
    pub etag: String,
    /// Handler ids, best first (filled by the plugin host; empty until then).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub handlers: Vec<String>,
    /// Starred by the caller (filled by the HTTP layer).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub starred: bool,
    /// Where the file lives on the host's disk (local provider) or its
    /// origin (mounted providers). `None` when there is nothing to show.
    /// Shown in the Files inspector; never used for access control.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_path: Option<String>,
}

/// One page of a directory listing.
#[derive(Debug, Clone, Serialize)]
pub struct Listing {
    pub path: VfsPath,
    pub entries: Vec<FileMeta>,
    /// Pass back as `cursor` for the next page; absent on the last.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    pub total: usize,
}

/// Something that happened to a file, as the event stream reports it
/// (doc 01). Paths are workspace paths.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FsEvent {
    Created { path: VfsPath, kind: FileKind },
    Modified { path: VfsPath },
    Deleted { path: VfsPath },
    Moved { from: VfsPath, to: VfsPath },
    Versioned { path: VfsPath, seq: i64 },
}

impl FsEvent {
    /// Every path the event touches.
    pub fn paths(&self) -> Vec<&VfsPath> {
        match self {
            FsEvent::Created { path, .. }
            | FsEvent::Modified { path }
            | FsEvent::Deleted { path }
            | FsEvent::Versioned { path, .. } => vec![path],
            FsEvent::Moved { from, to } => vec![from, to],
        }
    }
}
