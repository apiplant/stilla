//! File history (doc 16): every write of a versioned file is captured into a
//! content-addressed store outside the workspace, deduplicated by chunk.
//!
//! Bytes live under `<data_dir>/versions/<org-slug>/chunks/ab/cd/<blake3>`
//! (zstd); which chunks make which version lives in Postgres
//! (`stilla_file_versions`). v0 captures after the write by reading the file
//! back; capturing during the write (one pass) and coalescing come later.

pub mod retention;

use std::io::Write;
use std::path::{Path, PathBuf};

use stilla_core::{Error, FileKind, Result, VfsPath};
use stilla_db::{ChunkRef, NewVersion, StillaDb, Version};
use stilla_vfs::{LocalFs, PendingWrite};
use uuid::Uuid;

const MIN_CHUNK: usize = 256 * 1024;
const AVG_CHUNK: usize = 1024 * 1024;
const MAX_CHUNK: usize = 4 * 1024 * 1024;
/// Larger files are not versioned automatically (doc 16).
pub const MAX_AUTO_BYTES: u64 = 2 * 1024 * 1024 * 1024;

fn io_err(e: impl std::fmt::Display) -> Error {
    Error::Io(std::io::Error::other(e.to_string()))
}

/// One workspace's chunk directory.
#[derive(Debug, Clone)]
pub struct ChunkStore {
    dir: PathBuf,
}

impl ChunkStore {
    pub fn new(dir: impl Into<PathBuf>) -> ChunkStore {
        ChunkStore { dir: dir.into() }
    }

    fn chunk_path(&self, hash: &str) -> PathBuf {
        self.dir
            .join("chunks")
            .join(&hash[..2])
            .join(&hash[2..4])
            .join(hash)
    }

    /// Store a chunk unless it is already there. Blocking.
    pub fn put(&self, hash: &str, data: &[u8]) -> std::io::Result<()> {
        let path = self.chunk_path(hash);
        if path.exists() {
            return Ok(());
        }
        std::fs::create_dir_all(path.parent().expect("chunk has a parent"))?;
        let tmp_dir = self.dir.join("tmp");
        std::fs::create_dir_all(&tmp_dir)?;
        let tmp = tmp_dir.join(format!("{hash}.{}", Uuid::new_v4().simple()));
        let compressed = zstd::encode_all(data, 3)?;
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(&compressed)?;
        file.sync_all()?;
        std::fs::rename(&tmp, &path)
    }

    /// Read a chunk back, checking it is what its name says. Blocking.
    pub fn get(&self, hash: &str) -> Result<Vec<u8>> {
        let compressed = std::fs::read(self.chunk_path(hash))
            .map_err(|e| io_err(format!("chunk {hash}: {e}")))?;
        let data = zstd::decode_all(&compressed[..])?;
        if blake3::hash(&data).to_hex().as_str() != hash {
            return Err(io_err(format!("chunk {hash} is corrupt")));
        }
        Ok(data)
    }
}

/// What a file's content was split into.
struct Captured {
    hash: String,
    size: u64,
    chunks: Vec<ChunkRef>,
}

/// Split a file into chunks and store them. Blocking.
fn capture(store: &ChunkStore, file: &Path) -> Result<Captured> {
    let reader = std::fs::File::open(file)?;
    let mut whole = blake3::Hasher::new();
    let mut chunks = Vec::new();
    let mut size = 0u64;
    for chunk in fastcdc::v2020::StreamCDC::new(reader, MIN_CHUNK, AVG_CHUNK, MAX_CHUNK) {
        let chunk = chunk.map_err(io_err)?;
        whole.update(&chunk.data);
        let hash = blake3::hash(&chunk.data).to_hex().to_string();
        store.put(&hash, &chunk.data)?;
        size += chunk.data.len() as u64;
        chunks.push(ChunkRef {
            hash,
            size: chunk.data.len() as u64,
        });
    }
    Ok(Captured {
        hash: whole.finalize().to_hex().to_string(),
        size,
        chunks,
    })
}

/// Who and what caused a version.
#[derive(Debug, Clone, Copy)]
pub struct Origin<'a> {
    pub author: Option<Uuid>,
    /// `web`, `upload`, `restore`, `external`, `plugin`, `collab`, …
    pub source: &'a str,
}

/// Captures from the same source and author within this window replace the
/// latest (unpinned, unlabelled) version instead of adding one (doc 16), for
/// sources that save continuously.
pub fn coalesce_window(source: &str) -> Option<i64> {
    match source {
        "collab" => Some(600),
        _ => None,
    }
}

#[derive(Clone)]
pub struct Versions {
    db: StillaDb,
    base: PathBuf,
}

impl Versions {
    /// `base` is `<data_dir>/versions`.
    pub fn new(db: StillaDb, base: impl Into<PathBuf>) -> Versions {
        Versions {
            db,
            base: base.into(),
        }
    }

    pub fn store(&self, slug: &str) -> ChunkStore {
        ChunkStore::new(self.base.join(slug))
    }

    /// Whether `path` is left to some other history (doc 16): anything inside
    /// a git repository, and automation run output.
    pub async fn excluded(&self, fs: &LocalFs, path: &VfsPath) -> bool {
        let segments: Vec<&str> = path.segments().collect();
        if segments.contains(&".git") {
            return true;
        }
        if segments
            .windows(2)
            .any(|w| w[0].ends_with(".flow") && w[1] == "runs")
        {
            return true;
        }
        let mut dir = path.parent();
        while let Some(d) = dir {
            if let Ok(host) = fs.host_path(&d).await
                && tokio::fs::try_exists(host.join(".git"))
                    .await
                    .unwrap_or(false)
            {
                return true;
            }
            dir = d.parent();
        }
        false
    }

    /// Capture the current content of `path` as a new version, unless it is
    /// excluded, too large, or identical to the newest version.
    pub async fn snapshot(
        &self,
        org: Uuid,
        slug: &str,
        fs: &LocalFs,
        path: &VfsPath,
        origin: Origin<'_>,
    ) -> Result<Option<Version>> {
        let meta = fs.stat(path).await?;
        if meta.kind != FileKind::File
            || meta.size > MAX_AUTO_BYTES
            || self.excluded(fs, path).await
        {
            return Ok(None);
        }
        let host = fs.host_path(path).await?;
        let store = self.store(slug);
        let captured = tokio::task::spawn_blocking(move || capture(&store, &host))
            .await
            .map_err(io_err)??;
        let file_id = self.db.file_id(org, path).await?;
        let latest = self.db.latest_version(org, file_id).await?;
        if let Some(latest) = &latest
            && latest.content_hash == captured.hash
        {
            return Ok(None);
        }
        if let (Some(latest), Some(window)) = (&latest, coalesce_window(origin.source))
            && latest.source == origin.source
            && latest.author_user_id == origin.author
            && !latest.pinned
            && latest.label.is_none()
            && age_secs(&latest.created_at) < window
        {
            let (version, unused) = self
                .db
                .replace_version(
                    org,
                    latest.id,
                    NewVersion {
                        file_id,
                        path,
                        size: captured.size,
                        content_hash: &captured.hash,
                        chunks: &captured.chunks,
                        mime: &meta.mime,
                        author: origin.author,
                        source: origin.source,
                    },
                )
                .await?;
            let store = self.store(slug);
            for hash in unused {
                let _ = std::fs::remove_file(store.chunk_path(&hash));
            }
            return Ok(Some(version));
        }
        let version = self
            .db
            .insert_version(
                org,
                NewVersion {
                    file_id,
                    path,
                    size: captured.size,
                    content_hash: &captured.hash,
                    chunks: &captured.chunks,
                    mime: &meta.mime,
                    author: origin.author,
                    source: origin.source,
                },
            )
            .await?;
        Ok(Some(version))
    }

    /// A file's history, newest first. Empty for a file never versioned.
    pub async fn list(&self, org: Uuid, path: &VfsPath) -> Result<Vec<Version>> {
        match self.db.find_file(org, path).await? {
            Some(file_id) => self.db.list_versions(org, file_id).await,
            None => Ok(Vec::new()),
        }
    }

    pub async fn get(&self, org: Uuid, id: i64) -> Result<Version> {
        self.db.get_version(org, id).await
    }

    /// Read one chunk of a version (in order). Blocking work runs off the
    /// async threads.
    pub async fn chunk(&self, slug: &str, hash: &str) -> Result<Vec<u8>> {
        let store = self.store(slug);
        let hash = hash.to_string();
        tokio::task::spawn_blocking(move || store.get(&hash))
            .await
            .map_err(io_err)?
    }

    /// Write a version's content into `writer` (not committed).
    pub async fn write_into(
        &self,
        slug: &str,
        version: &Version,
        writer: &mut PendingWrite,
    ) -> Result<()> {
        for chunk in &version.chunks {
            writer.write(&self.chunk(slug, &chunk.hash).await?).await?;
        }
        Ok(())
    }
}

impl Versions {
    /// Apply retention to one workspace: delete the versions the rules let
    /// go, then the chunks nothing refers to any more. Returns (versions,
    /// chunks) removed.
    pub async fn prune(&self, org: Uuid, slug: &str) -> Result<(usize, usize)> {
        use retention::{Candidate, Policy};
        use std::collections::HashMap;

        let rules: Vec<(String, Policy)> = self
            .db
            .retention_rules(org)
            .await?
            .into_iter()
            .map(|r| {
                let d = Policy::default();
                let n = |k: &str, dflt: i64| r[k].as_i64().unwrap_or(dflt);
                (
                    r["path_prefix"].as_str().unwrap_or("/").to_string(),
                    Policy {
                        keep_all_hours: n("keep_all_hours", d.keep_all_hours),
                        hourly_days: n("hourly_days", d.hourly_days),
                        daily_days: n("daily_days", d.daily_days),
                        weekly_days: n("weekly_days", d.weekly_days),
                        max_versions: n("max_versions", d.max_versions as i64).max(1) as usize,
                    },
                )
            })
            .collect();
        let policy_for = |path: &str| -> Policy {
            let path = VfsPath::parse(path).unwrap_or_else(|_| VfsPath::root());
            rules
                .iter()
                .filter_map(|(prefix, p)| {
                    let prefix = VfsPath::parse(prefix).ok()?;
                    path.starts_with(&prefix)
                        .then_some((prefix.as_str().len(), *p))
                })
                .max_by_key(|(len, _)| *len)
                .map(|(_, p)| p)
                .unwrap_or_default()
        };

        let mut by_file: HashMap<String, (String, Vec<Candidate>)> = HashMap::new();
        for row in self.db.retention_candidates(org).await? {
            let file = row["file_id"].as_str().unwrap_or_default().to_string();
            let path = row["current_path"]
                .as_str()
                .filter(|p| p.starts_with('/'))
                .or(row["path"].as_str())
                .unwrap_or("/")
                .to_string();
            by_file
                .entry(file)
                .or_insert_with(|| (path, Vec::new()))
                .1
                .push(Candidate {
                    id: row["id"].as_i64().unwrap_or_default(),
                    created: row["created"].as_i64().unwrap_or_default(),
                    pinned: row["pinned"].as_bool().unwrap_or(false),
                });
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or_default();
        let mut doomed = Vec::new();
        for (path, versions) in by_file.values() {
            doomed.extend(retention::prune(versions, now, &policy_for(path)));
        }
        let unused = self.db.delete_versions(org, &doomed).await?;
        let store = self.store(slug);
        let removed = unused.len();
        tokio::task::spawn_blocking(move || {
            for hash in unused {
                let _ = std::fs::remove_file(store.chunk_path(&hash));
            }
        })
        .await
        .map_err(io_err)?;
        Ok((doomed.len(), removed))
    }
}

/// Seconds since an RFC 3339 timestamp from Postgres (far in the past when
/// it cannot be read, so nothing is coalesced by mistake).
fn age_secs(created_at: &str) -> i64 {
    let parsed = chrono_like_parse(created_at);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default();
    parsed.map(|t| now - t).unwrap_or(i64::MAX)
}

/// `2026-11-15T08:32:00.167003Z` / `+02:00` → epoch seconds.
fn chrono_like_parse(s: &str) -> Option<i64> {
    let (date, rest) = s.split_once('T').or_else(|| s.split_once(' '))?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let time_end = rest.find(['Z', '+', '-']).unwrap_or(rest.len());
    let (time, zone) = rest.split_at(time_end);
    let mut t = time.split(':');
    let (h, mi) = (
        t.next()?.parse::<i64>().ok()?,
        t.next()?.parse::<i64>().ok()?,
    );
    let sec = t
        .next()
        .and_then(|s| s.split('.').next()?.parse::<i64>().ok())
        .unwrap_or(0);
    let offset = match zone.chars().next() {
        Some(sign @ ('+' | '-')) => {
            let mut z = zone[1..].split(':');
            let zh = z.next()?.parse::<i64>().ok()?;
            let zm = z.next().and_then(|m| m.parse::<i64>().ok()).unwrap_or(0);
            let o = zh * 3600 + zm * 60;
            if sign == '+' { o } else { -o }
        }
        _ => 0,
    };
    // Days from the civil date (Howard Hinnant's algorithm).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = if y2 >= 0 { y2 } else { y2 - 399 } / 400;
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + h * 3600 + mi * 60 + sec - offset)
}

/// Read helper for tests and tools: a whole version in memory.
pub async fn read_all(versions: &Versions, slug: &str, version: &Version) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(version.size as usize);
    for chunk in &version.chunks {
        out.extend(versions.chunk(slug, &chunk.hash).await?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_round_trip_and_dedupe() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::new(dir.path());
        let file = dir.path().join("big");
        // 6 MiB of pseudo-random bytes: several chunks.
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        let data: Vec<u8> = (0..6 * 1024 * 1024)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x >> 24) as u8
            })
            .collect();
        std::fs::write(&file, &data).unwrap();
        let first = capture(&store, &file).unwrap();
        assert!(first.chunks.len() > 1);
        assert_eq!(first.size, data.len() as u64);
        let mut back = Vec::new();
        for c in &first.chunks {
            back.extend(store.get(&c.hash).unwrap());
        }
        assert_eq!(back, data);

        // A small edit at the end leaves the earlier chunks shared.
        let mut edited = data.clone();
        edited.extend_from_slice(b"tail");
        std::fs::write(&file, &edited).unwrap();
        let second = capture(&store, &file).unwrap();
        assert_ne!(first.hash, second.hash);
        assert_eq!(first.chunks[0], second.chunks[0]);
    }

    #[test]
    fn timestamps() {
        assert_eq!(chrono_like_parse("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            chrono_like_parse("2026-11-15T08:32:00.167003+02:00"),
            Some(1_794_724_320)
        );
        assert_eq!(
            chrono_like_parse("2026-11-15T06:32:00Z"),
            Some(1_794_724_320)
        );
    }

    #[test]
    fn corrupt_chunks_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::new(dir.path());
        let hash = blake3::hash(b"x").to_hex().to_string();
        store.put(&hash, b"x").unwrap();
        std::fs::write(
            store.chunk_path(&hash),
            zstd::encode_all(&b"y"[..], 3).unwrap(),
        )
        .unwrap();
        assert!(store.get(&hash).is_err());
    }
}
