//! Mounts (doc 02 "Mounts"): folders whose contents come from a plugin — a
//! podcast feed, a YouTube channel — instead of the disk.
//!
//! A mount is a file: `Podcasts.mount` (TOML: `provider = "podcast-rss"`
//! and the provider's settings) shows a read-only folder `Podcasts` next to
//! it. Editing the file changes the mount; deleting it removes the folder.
//! Mounted folders are not indexed, listings are cached for a minute, and
//! files are streamed through the server (`MountFile::Proxy`), with ranges.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant};

pub use stilla_plugin_abi::wire::{MountEntry, MountFile, MountInfo, MountRequest};

use stilla_core::{Error, FileKind, FileMeta, Listing, Result, VfsPath};
use stilla_platform::Workspace;

use crate::services::BoxFut;

pub const MOUNT_EXT: &str = ".mount";
/// The mime of a mounted folder (a directory the file manager opens like any other).
pub const MOUNT_DIR_MIME: &str = "inode/x-stilla-mount";

pub trait MountProvider: Send + Sync {
    fn info(&self) -> MountInfo;
    /// The entries of a folder inside the mount (`req.path`, `""` at the top).
    fn list<'a>(&'a self, req: &'a MountRequest) -> BoxFut<'a, Result<Vec<MountEntry>>>;
    /// How to read one file.
    fn open<'a>(&'a self, req: &'a MountRequest) -> BoxFut<'a, Result<MountFile>>;
}

static PROVIDERS: LazyLock<RwLock<Vec<Arc<dyn MountProvider>>>> = LazyLock::new(Default::default);

pub(crate) fn add(p: Arc<dyn MountProvider>) {
    PROVIDERS.write().unwrap_or_else(|e| e.into_inner()).push(p);
}

/// Every mount provider plugins added.
pub fn providers() -> Vec<Arc<dyn MountProvider>> {
    PROVIDERS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn provider(id: &str) -> Option<Arc<dyn MountProvider>> {
    providers().into_iter().find(|p| p.info().id == id)
}

/// A path that lies inside a mount.
#[derive(Debug, Clone)]
pub struct Mounted {
    /// The `.mount` file (for a mount in the table: the mount's own path).
    pub file: VfsPath,
    /// From the workspace's mount table (`.stilla/mounts.toml`), not a file.
    pub table: bool,
    /// The folder it shows (`file` without `.mount`).
    pub root: VfsPath,
    /// The path inside the mount, `""` at its top.
    pub rel: String,
    pub provider: String,
    pub config: serde_json::Value,
}

/// Read a `.mount` file: `(provider, settings)`.
pub fn parse_mount(text: &str) -> Result<(String, serde_json::Value)> {
    let table: toml::Table = toml::from_str(text)
        .map_err(|e| Error::BadRequest(format!("not a valid mount file: {e}")))?;
    let mut v = serde_json::to_value(table).map_err(|e| Error::BadRequest(e.to_string()))?;
    let provider = v
        .get("provider")
        .and_then(|p| p.as_str())
        .ok_or_else(|| Error::BadRequest("a mount file needs `provider = \"…\"`".into()))?
        .to_string();
    if let Some(o) = v.as_object_mut() {
        o.remove("provider");
    }
    Ok((provider, v))
}

async fn read_mount(ws: &Workspace, file: &VfsPath) -> Result<(String, serde_json::Value)> {
    let host = ws.fs.host_path(file).await?;
    let meta = tokio::fs::metadata(&host).await.map_err(Error::Io)?;
    if !meta.is_file() || meta.len() > 64 * 1024 {
        return Err(Error::BadRequest("not a mount file".into()));
    }
    parse_mount(&tokio::fs::read_to_string(&host).await.map_err(Error::Io)?)
}

/// Whether `path` is inside a mount (and which), looking for `<name>.mount`
/// next to each folder on the way that is not on disk.
pub async fn resolve(ws: &Workspace, path: &VfsPath) -> Result<Option<Mounted>> {
    // The table first: the deepest mount containing the path whose folder is
    // not on disk (a real folder always wins).
    let mut best: Option<TableMount> = None;
    for m in table(ws).await {
        if path.starts_with(&m.path)
            && best
                .as_ref()
                .is_none_or(|b| m.path.as_str().len() > b.path.as_str().len())
            && !ws.fs.exists(&m.path).await.unwrap_or(false)
        {
            best = Some(m);
        }
    }
    if let Some(m) = best {
        let rel = path
            .as_str()
            .strip_prefix(m.path.as_str())
            .unwrap_or("")
            .trim_start_matches('/')
            .to_string();
        return Ok(Some(Mounted {
            file: m.path.clone(),
            table: true,
            root: m.path,
            rel,
            provider: m.provider,
            config: m.config,
        }));
    }
    let parts: Vec<&str> = path.as_str().split('/').filter(|s| !s.is_empty()).collect();
    let mut at = String::new();
    for (i, part) in parts.iter().enumerate() {
        let here = format!("{at}/{part}");
        let here_path = VfsPath::parse(&here)?;
        if ws.fs.exists(&here_path).await.unwrap_or(false) {
            at = here;
            continue;
        }
        let file = VfsPath::parse(&format!("{here}{MOUNT_EXT}"))?;
        if !ws.fs.exists(&file).await.unwrap_or(false) {
            return Ok(None);
        }
        let (provider, config) = read_mount(ws, &file).await?;
        return Ok(Some(Mounted {
            file,
            table: false,
            root: here_path,
            rel: parts[i + 1..].join("/"),
            provider,
            config,
        }));
    }
    Ok(None)
}

/// A clear refusal for writes into a mount.
pub async fn refuse_writes(ws: &Workspace, path: &VfsPath) -> Result<()> {
    if resolve(ws, path).await?.is_some() {
        return Err(Error::Forbidden(
            "this folder comes from a mount and is read-only".into(),
        ));
    }
    Ok(())
}

type CacheKey = (uuid::Uuid, String, String);
type Cached = HashMap<CacheKey, (Instant, Vec<MountEntry>)>;
static CACHE: LazyLock<Mutex<Cached>> = LazyLock::new(Default::default);
const TTL: Duration = Duration::from_secs(60);
const DEADLINE: Duration = Duration::from_secs(90);

fn find(m: &Mounted) -> Result<Arc<dyn MountProvider>> {
    provider(&m.provider).ok_or_else(|| {
        Error::NotFound(format!(
            "no mount provider \"{}\" (is its plugin installed and enabled?)",
            m.provider
        ))
    })
}

fn clean(name: &str) -> Option<String> {
    let n = crate::services::safe_name(name);
    (n != "." && n != ".." && !n.is_empty()).then_some(n)
}

/// The entries of a mounted folder (cached for a minute).
pub async fn entries(ws: &Workspace, m: &Mounted, fresh: bool) -> Result<Vec<MountEntry>> {
    let key = (ws.org, m.file.as_str().to_string(), m.rel.clone());
    if !fresh
        && let Some((at, list)) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).get(&key)
        && at.elapsed() < TTL
    {
        return Ok(list.clone());
    }
    let p = find(m)?;
    let req = MountRequest {
        config: m.config.clone(),
        path: m.rel.clone(),
    };
    let list = tokio::time::timeout(DEADLINE, p.list(&req))
        .await
        .map_err(|_| Error::Io(std::io::Error::other("the mount took too long to answer")))??;
    let list: Vec<MountEntry> = list
        .into_iter()
        .filter_map(|mut e| {
            e.name = clean(&e.name)?;
            Some(e)
        })
        .collect();
    CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, (Instant::now(), list.clone()));
    Ok(list)
}

fn meta_of(dir: &VfsPath, e: &MountEntry) -> Result<FileMeta> {
    let path = dir.join(&e.name)?;
    let mtime = e.mtime.unwrap_or(0);
    let size = e.size.unwrap_or(0);
    Ok(FileMeta {
        name: e.name.clone(),
        kind: if e.dir { FileKind::Dir } else { FileKind::File },
        size: if e.dir { 0 } else { size },
        mtime,
        mime: if e.dir {
            "inode/directory".into()
        } else {
            e.mime
                .clone()
                .unwrap_or_else(|| stilla_vfs::file_mime(&e.name))
        },
        etag: format!(
            "\"m-{}\"",
            &blake3::hash(format!("{}|{size}|{mtime}", path.as_str()).as_bytes()).to_hex()[..16]
        ),
        path,
        handlers: Vec::new(),
        starred: false,
        host_path: None,
    })
}

/// The folder a mount shows, as the file manager sees it.
pub fn root_meta(m_root: &VfsPath, file_meta: &FileMeta) -> FileMeta {
    FileMeta {
        path: m_root.clone(),
        name: m_root.name().to_string(),
        kind: FileKind::Dir,
        size: 0,
        mtime: file_meta.mtime,
        mime: MOUNT_DIR_MIME.into(),
        etag: format!("\"mount-{}\"", file_meta.etag.trim_matches('"')),
        handlers: Vec::new(),
        starred: false,
        host_path: None,
    }
}

pub async fn list(ws: &Workspace, m: &Mounted, fresh: bool) -> Result<Listing> {
    let dir = if m.rel.is_empty() {
        m.root.clone()
    } else {
        VfsPath::parse(&format!("{}/{}", m.root.as_str(), m.rel))?
    };
    let mut entries: Vec<FileMeta> = entries(ws, m, fresh)
        .await?
        .iter()
        .filter_map(|e| meta_of(&dir, e).ok())
        .collect();
    entries.sort_by(|a, b| {
        (a.kind != FileKind::Dir)
            .cmp(&(b.kind != FileKind::Dir))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(Listing {
        path: dir,
        total: entries.len(),
        entries,
        next_cursor: None,
    })
}

/// One path inside a mount: the mount's folder itself, or an entry of its parent.
pub async fn stat(ws: &Workspace, m: &Mounted) -> Result<FileMeta> {
    if m.rel.is_empty() {
        if m.table {
            return Ok(table_root_meta(ws, &m.root).await);
        }
        let file_meta = ws.fs.stat(&m.file).await?;
        return Ok(root_meta(&m.root, &file_meta));
    }
    let (parent_rel, name) = match m.rel.rsplit_once('/') {
        Some((p, n)) => (p.to_string(), n.to_string()),
        None => (String::new(), m.rel.clone()),
    };
    let parent = Mounted {
        rel: parent_rel,
        ..m.clone()
    };
    let dir = if parent.rel.is_empty() {
        m.root.clone()
    } else {
        VfsPath::parse(&format!("{}/{}", m.root.as_str(), parent.rel))?
    };
    let list = entries(ws, &parent, false).await?;
    let e = list
        .iter()
        .find(|e| e.name == name)
        .ok_or_else(|| Error::NotFound(m.rel.clone()))?;
    meta_of(&dir, e)
}

/// The extra facts (title, duration, thumbnail…) a provider gave an entry.
pub async fn extra(ws: &Workspace, m: &Mounted) -> Option<serde_json::Value> {
    let (parent_rel, name) = m
        .rel
        .rsplit_once('/')
        .map(|(p, n)| (p.to_string(), n.to_string()))
        .unwrap_or((String::new(), m.rel.clone()));
    let parent = Mounted {
        rel: parent_rel,
        ..m.clone()
    };
    entries(ws, &parent, false)
        .await
        .ok()?
        .into_iter()
        .find(|e| e.name == name)
        .map(|e| e.extra)
}

pub async fn open(m: &Mounted) -> Result<MountFile> {
    let p = find(m)?;
    let req = MountRequest {
        config: m.config.clone(),
        path: m.rel.clone(),
    };
    tokio::time::timeout(DEADLINE, p.open(&req))
        .await
        .map_err(|_| Error::Io(std::io::Error::other("the mount took too long to answer")))?
}

/// Virtual folders for the `.mount` files in a listing, next to them.
pub fn add_mount_dirs(listing: &mut Listing) {
    let extra: Vec<FileMeta> = listing
        .entries
        .iter()
        .filter(|e| {
            e.kind == FileKind::File
                && e.name.ends_with(MOUNT_EXT)
                && e.name.len() > MOUNT_EXT.len()
        })
        .filter_map(|e| {
            let root = VfsPath::parse(e.path.as_str().strip_suffix(MOUNT_EXT)?).ok()?;
            // A real folder of that name wins.
            (!listing.entries.iter().any(|x| x.path == root)).then(|| root_meta(&root, e))
        })
        .collect();
    listing.total += extra.len();
    listing.entries.extend(extra);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mount_files() {
        let (p, c) =
            parse_mount("provider = \"podcast-rss\"\nfeeds = [\"https://example.com/feed.xml\"]\n")
                .unwrap();
        assert_eq!(p, "podcast-rss");
        assert_eq!(c["feeds"][0], "https://example.com/feed.xml");
        assert!(c.get("provider").is_none());
        assert!(parse_mount("feeds = []").is_err());
    }
}

// --- the mount table (`.stilla/mounts.toml`) ---------------------------------

/// One mount in a workspace's table: a folder anywhere, set up by an admin.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct TableMount {
    pub path: VfsPath,
    pub provider: String,
    /// The provider's settings.
    pub config: serde_json::Value,
}

fn table_file(ws: &Workspace) -> std::path::PathBuf {
    ws.fs
        .root()
        .join(stilla_core::INTERNAL_DIR)
        .join("mounts.toml")
}

/// Parse `[[mount]]` entries: `path`, `provider`, and the provider's settings.
pub fn parse_table(text: &str) -> Result<Vec<TableMount>> {
    #[derive(serde::Deserialize)]
    struct File {
        #[serde(default)]
        mount: Vec<toml::Table>,
    }
    let f: File =
        toml::from_str(text).map_err(|e| Error::BadRequest(format!("mounts.toml: {e}")))?;
    let mut out = Vec::new();
    for mut t in f.mount {
        let path = t
            .remove("path")
            .and_then(|p| p.as_str().map(str::to_string))
            .ok_or_else(|| Error::BadRequest("every mount needs a path".into()))?;
        let provider = t
            .remove("provider")
            .and_then(|p| p.as_str().map(str::to_string))
            .ok_or_else(|| Error::BadRequest(format!("the mount at {path} needs a provider")))?;
        let path = VfsPath::parse(&path)?;
        if path.is_root() {
            return Err(Error::BadRequest(
                "the whole workspace cannot be a mount".into(),
            ));
        }
        out.push(TableMount {
            path,
            provider,
            config: serde_json::to_value(t).map_err(|e| Error::BadRequest(e.to_string()))?,
        });
    }
    Ok(out)
}

fn render_table(list: &[TableMount]) -> String {
    let mut out = String::from(
        "# Mounts of this workspace (doc 02): folders whose contents come from a plugin.\n\
         # Edited from Mounts in the app; `Name.mount` files next to a folder work too.\n",
    );
    for m in list {
        let mut t = toml::Table::new();
        t.insert("path".into(), m.path.as_str().into());
        t.insert("provider".into(), m.provider.clone().into());
        if let Ok(toml::Value::Table(cfg)) = toml::Value::try_from(&m.config) {
            t.extend(cfg);
        }
        out.push_str("\n[[mount]]\n");
        out.push_str(&toml::to_string(&t).unwrap_or_default());
    }
    out
}

type Tables = HashMap<uuid::Uuid, (Option<std::time::SystemTime>, Vec<TableMount>)>;
static TABLES: LazyLock<Mutex<Tables>> = LazyLock::new(Default::default);

/// The workspace's mount table (read again when the file changes).
pub async fn table(ws: &Workspace) -> Vec<TableMount> {
    let file = table_file(ws);
    let mtime = tokio::fs::metadata(&file)
        .await
        .ok()
        .and_then(|m| m.modified().ok());
    if let Some((at, list)) = TABLES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&ws.org)
        && *at == mtime
    {
        return list.clone();
    }
    let list = match tokio::fs::read_to_string(&file).await {
        Ok(text) => parse_table(&text).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "mounts.toml ignored");
            Vec::new()
        }),
        Err(_) => Vec::new(),
    };
    TABLES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(ws.org, (mtime, list.clone()));
    list
}

/// Replace the workspace's mount table.
pub async fn save_table(ws: &Workspace, list: &[TableMount]) -> Result<()> {
    let file = table_file(ws);
    if let Some(dir) = file.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(Error::Io)?;
    }
    let tmp = file.with_extension("toml.tmp");
    tokio::fs::write(&tmp, render_table(list))
        .await
        .map_err(Error::Io)?;
    tokio::fs::rename(&tmp, &file).await.map_err(Error::Io)?;
    TABLES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&ws.org);
    for m in list {
        CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|k, _| !(k.0 == ws.org && k.1 == m.path.as_str()));
    }
    Ok(())
}

async fn table_root_meta(ws: &Workspace, root: &VfsPath) -> FileMeta {
    let mtime = tokio::fs::metadata(table_file(ws))
        .await
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    FileMeta {
        path: root.clone(),
        name: root.name().to_string(),
        kind: FileKind::Dir,
        size: 0,
        mtime,
        mime: MOUNT_DIR_MIME.into(),
        etag: format!("\"table-{mtime}\""),
        handlers: Vec::new(),
        starred: false,
        host_path: None,
    }
}

/// Folders from the table that sit in the listed folder (and are not on disk).
pub async fn add_table_dirs(ws: &Workspace, listing: &mut Listing) {
    for m in table(ws).await {
        if m.path.parent().as_ref() == Some(&listing.path)
            && !listing.entries.iter().any(|e| e.path == m.path)
        {
            listing.entries.push(table_root_meta(ws, &m.path).await);
            listing.total += 1;
        }
    }
}

#[cfg(test)]
mod table_tests {
    use super::*;

    #[test]
    fn mount_tables() {
        let t = parse_table("[[mount]]\npath = \"/Media/Podcasts\"\nprovider = \"podcast-rss\"\nfeeds = [\"https://e.org/f.xml\"]\n").unwrap();
        assert_eq!(t[0].path.as_str(), "/Media/Podcasts");
        assert_eq!(t[0].config["feeds"][0], "https://e.org/f.xml");
        assert!(t[0].config.get("path").is_none());
        let again = parse_table(&render_table(&t)).unwrap();
        assert_eq!(again, t);
        assert!(parse_table("[[mount]]\npath = \"/\"\nprovider = \"x\"").is_err());
        assert!(parse_table("[[mount]]\nprovider = \"x\"").is_err());
    }
}
