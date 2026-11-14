//! After a scan: lyrics for songs that have none, and subtitles for videos
//! in the languages people here asked for (doc 19 "Subtitles and lyrics").
//!
//! Only sure things are saved without asking: lyrics matched by artist,
//! title and length, and subtitles made for the exact file (by its hash).
//! Each item is tried once a month at most, a few per scan, so a big library
//! fills in over time without hammering anyone. `auto = false` in a library's
//! `.stilla-media.toml` turns this off.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;
use stilla_plugin_api::services::{self, LyricsQuery, SubQuery};
use stilla_plugin_api::{Actor, VfsPath, Workspace, host, write_file};

use crate::scan::{Item, Library};
use crate::{meta, stream, tracks};

const RETRY_SECS: u64 = 30 * 86_400;
const LYRICS_PER_SCAN: usize = 200;
const SUBS_PER_SCAN: usize = 10;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn tried_file(ws: &Workspace, library: &str) -> PathBuf {
    stream::cache_dir(&host().data_dir)
        .join("auto")
        .join(ws.org.to_string())
        .join(format!("{}.json", crate::scan::id(library)))
}

async fn load_tried(file: &Path) -> HashMap<String, u64> {
    tokio::fs::read(file)
        .await
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

async fn save_tried(file: &Path, tried: &HashMap<String, u64>) {
    if let Some(d) = file.parent() {
        let _ = tokio::fs::create_dir_all(d).await;
    }
    let _ = tokio::fs::write(file, serde_json::to_vec(tried).unwrap_or_default()).await;
}

/// The subtitle languages people in this workspace asked the player for.
async fn wanted_languages(org: uuid::Uuid) -> Vec<String> {
    let rows = host()
        .files
        .db
        .query(
            "SELECT prefs FROM p_media_prefs WHERE org = $1::uuid AND scope = ''",
            &[json!(org)],
        )
        .await
        .unwrap_or_default();
    let mut out: Vec<String> = Vec::new();
    for r in rows {
        let v: serde_json::Value =
            serde_json::from_str(r["prefs"].as_str().unwrap_or("{}")).unwrap_or_default();
        if v["subLang"].as_str() == Some("off") && v["subLangs"].is_null() {
            continue;
        }
        let mut langs: Vec<String> = v["subLangs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| l.as_str().map(str::to_string))
            .collect();
        if let Some(l) = v["subLang"].as_str().filter(|l| *l != "off") {
            langs.insert(0, l.to_string());
        }
        for l in langs {
            if !out.contains(&l) {
                out.push(l);
            }
        }
    }
    out.truncate(4);
    out
}

fn ws_to_host(root: &Path, library: &str, ws_path: &str) -> PathBuf {
    root.join(
        ws_path
            .strip_prefix(library.trim_end_matches('/'))
            .unwrap_or(ws_path)
            .trim_start_matches('/'),
    )
}

pub async fn run(ws: Arc<Workspace>, path: VfsPath, lib: Library, enabled: bool) {
    if !enabled {
        return;
    }
    let Ok(root) = ws.fs.host_path(&path).await else {
        return;
    };
    let settings = services::settings(ws.org).await;
    let all = services::services();
    let file = tried_file(&ws, path.as_str());
    let mut tried = load_tried(&file).await;
    let fresh = |tried: &HashMap<String, u64>, k: &str| {
        tried
            .get(k)
            .is_none_or(|t| now().saturating_sub(*t) > RETRY_SECS)
    };
    let by_id: HashMap<&str, &Item> = lib.items.iter().map(|i| (i.id.as_str(), i)).collect();
    let actor = Actor {
        user: None,
        source: "media",
    };
    let save = |ws_path: String, bytes: Vec<u8>| {
        let ws = ws.clone();
        async move {
            match VfsPath::parse(&ws_path) {
                Ok(p) => write_file(&ws, &p, &bytes, actor).await.map(|_| ()),
                Err(e) => Err(e),
            }
        }
    };

    // Lyrics for songs.
    let lyrics: Vec<_> = all
        .lyrics
        .iter()
        .filter(|p| services::usable(&p.info(), settings.get(p.info().id)))
        .cloned()
        .collect();
    let mut asked = 0;
    for t in lib.items.iter().filter(|i| i.kind == "track") {
        if lyrics.is_empty() || asked >= LYRICS_PER_SCAN {
            break;
        }
        let (Some(f), Some(artist)) = (&t.file, &t.artist) else {
            continue;
        };
        let key = format!("lyrics:{}", t.id);
        let host_file = ws_to_host(&root, path.as_str(), f);
        if host_file.with_extension("lrc").exists()
            || host_file.with_extension("txt").exists()
            || !fresh(&tried, &key)
        {
            continue;
        }
        asked += 1;
        tried.insert(key, now());
        // Saved before asking: the file written below starts another scan.
        save_tried(&file, &tried).await;
        let q = LyricsQuery {
            artist: artist.clone(),
            title: t.title.clone(),
            album: t
                .parent
                .as_deref()
                .and_then(|p| by_id.get(p))
                .map(|a| a.title.clone()),
            duration: t.duration,
        };
        for p in &lyrics {
            let id = p.info().id;
            let Ok(Some(l)) = p.find(&meta::ctx_for(id, &settings), &q).await else {
                continue;
            };
            let Some(text) = l.synced.or(l.plain) else {
                break;
            };
            let lrc = f.rsplit_once('.').map(|(s, _)| s).unwrap_or(f).to_string() + ".lrc";
            let body = format!("[ar:{}]\n[ti:{}]\n[re:{id}]\n{text}\n", q.artist, q.title);
            if let Err(e) = save(lrc, body.into_bytes()).await {
                tracing::warn!(error = %e, "could not save lyrics");
            }
            break;
        }
    }

    // Subtitles made for these exact files.
    let subs: Vec<_> = all
        .subtitles
        .iter()
        .filter(|p| services::usable(&p.info(), settings.get(p.info().id)))
        .cloned()
        .collect();
    let langs = if subs.is_empty() {
        Vec::new()
    } else {
        wanted_languages(ws.org).await
    };
    let mut fetched = 0;
    for v in lib
        .items
        .iter()
        .filter(|i| matches!(i.kind.as_str(), "movie" | "episode" | "video"))
    {
        if langs.is_empty() || fetched >= SUBS_PER_SCAN {
            break;
        }
        let Some(f) = &v.file else { continue };
        let host_file = ws_to_host(&root, path.as_str(), f);
        let stem = host_file
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let have: HashSet<String> = v
            .subtitles
            .iter()
            .filter_map(|s| tracks::sidecar_lang(&stem, s.rsplit('/').next().unwrap_or(s)))
            .collect();
        let missing: Vec<String> = langs
            .iter()
            .filter(|l| !have.contains(*l))
            .cloned()
            .collect();
        let key = format!("subs:{}:{}", v.id, missing.join(","));
        if missing.is_empty() || !fresh(&tried, &key) {
            continue;
        }
        tried.insert(key, now());
        save_tried(&file, &tried).await;
        let h = host_file.clone();
        let Some((hash, size)) = tokio::task::spawn_blocking(move || tracks::os_hash(&h))
            .await
            .ok()
            .flatten()
        else {
            continue;
        };
        let (title, season) = match v.kind.as_str() {
            "episode" => {
                let season = v.parent.as_deref().and_then(|p| by_id.get(p));
                let show = season
                    .and_then(|s| s.parent.as_deref())
                    .and_then(|p| by_id.get(p));
                (
                    show.map(|s| s.title.clone())
                        .unwrap_or_else(|| v.title.clone()),
                    season.and_then(|s| s.number),
                )
            }
            _ => (v.title.clone(), None),
        };
        let q = SubQuery {
            kind: v.kind.clone(),
            title,
            year: v.year,
            season,
            episode: if v.kind == "episode" { v.number } else { None },
            hash: Some(hash),
            size: Some(size),
            file_name: host_file
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            languages: missing.clone(),
            imdb: v.ids.get("imdb").cloned(),
        };
        let dir = host_file
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        for lang in &missing {
            for p in &subs {
                let id = p.info().id;
                let ctx = meta::ctx_for(id, &settings);
                let Ok(found) = p.search(&ctx, &q).await else {
                    continue;
                };
                let Some(best) = found
                    .iter()
                    .filter(|c| c.hash_match && &c.language == lang)
                    .max_by(|a, b| a.score.total_cmp(&b.score))
                else {
                    continue;
                };
                let Ok((ext, bytes)) = p.download(&ctx, &best.id).await else {
                    continue;
                };
                let name = tracks::sidecar_name(&host_file, lang, &ext, |n| dir.join(n).exists());
                let target = format!(
                    "{}/{name}",
                    f.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
                );
                match save(target, tracks::to_utf8(&bytes)).await {
                    Ok(()) => fetched += 1,
                    Err(e) => tracing::warn!(error = %e, "could not save subtitles"),
                }
                break;
            }
        }
    }
    save_tried(&file, &tried).await;
    if asked > 0 || fetched > 0 {
        tracing::info!(path = %path, lyrics_asked = asked, subtitles = fetched, "fetched lyrics and subtitles");
    }
}
