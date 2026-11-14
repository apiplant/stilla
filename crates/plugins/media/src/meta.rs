//! What the online databases say about a library's items (doc 19
//! "Identification"): after a scan, each film, show, album, artist and game
//! is looked up with the enabled providers, in order; a candidate is taken
//! only when its title (and year) agree. Artwork is fetched once into the
//! cache. "Fix match" pins a provider's id; pins live next to the files in
//! `.stilla-media-matches.json`, so clearing caches never loses them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use stilla_plugin_api::services::{self, MetaCandidate, MetaDetails, MetaQuery, ServiceCtx};
use stilla_plugin_api::{VfsPath, Workspace, host};

use crate::scan::{Item, Library};

/// One enrich per library at a time: scans, fix-match pins and file events
/// all ask for one, and racing runs would overwrite each other's saves.
static ENRICHING: LazyLock<std::sync::Mutex<HashMap<(uuid::Uuid, String), ()>>> =
    LazyLock::new(|| std::sync::Mutex::new(HashMap::new()));

/// Held while an enrich runs; the waiters simply return (the runner picked
/// up the same saved state, so its result covers everyone).
struct EnrichGuard(uuid::Uuid, String);
impl Drop for EnrichGuard {
    fn drop(&mut self) {
        ENRICHING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(self.0, self.1.clone()));
    }
}

pub const PINS: &str = ".stilla-media-matches.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Match {
    pub details: MetaDetails,
    pub pinned: bool,
    pub at: i64,
}

/// Item id → what was found; `None` remembers "looked, found nothing".
pub type Matches = HashMap<String, Option<Match>>;

/// A bracketed YouTube id in a title, e.g. "lo-fi mix [1dld8oPuQWw]".
pub fn youtube_id(s: &str) -> Option<String> {
    let mut i = 0;
    let bytes = s.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some(end) = s[i..].find(']') {
                let inner = &s[i + 1..i + end];
                if inner.len() == 11
                    && inner
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                {
                    return Some(inner.to_string());
                }
            }
        }
        i += 1;
    }
    None
}

pub fn kind_of(item: &Item) -> Option<&'static str> {
    Some(match item.kind.as_str() {
        "movie" => "movie",
        "show" => "show",
        "album" => "album",
        "artist" => "artist",
        "track" => "track",
        "game" => "game",
        _ => return None,
    })
}

pub fn store_file(ws: &Workspace, library: &str) -> PathBuf {
    crate::stream::cache_dir(&host().data_dir)
        .join("meta")
        .join(ws.org.to_string())
        .join(format!("{}.json", crate::scan::id(library)))
}

pub async fn load(ws: &Workspace, library: &str) -> Matches {
    let Ok(b) = tokio::fs::read(store_file(ws, library)).await else {
        return HashMap::new();
    };
    serde_json::from_slice(&b).unwrap_or_default()
}

async fn save(ws: &Workspace, library: &str, m: &Matches) {
    let f = store_file(ws, library);
    if let Some(d) = f.parent() {
        let _ = tokio::fs::create_dir_all(d).await;
    }
    let _ = tokio::fs::write(&f, serde_json::to_vec(m).unwrap_or_default()).await;
}

/// Item id → `provider:id`, or `none` (pinned as "no match").
pub async fn pins(root: &Path) -> HashMap<String, String> {
    let Ok(t) = tokio::fs::read_to_string(root.join(PINS)).await else {
        return HashMap::new();
    };
    serde_json::from_str(&t).unwrap_or_default()
}

/// Lower-case letters and digits only: "Blade Runner: The Final Cut" ≈ "blade runner the final cut".
pub fn norm(s: &str) -> String {
    let s = s
        .to_lowercase()
        .replace(['é', 'è', 'ê', 'ë'], "e")
        .replace(['á', 'à', 'â', 'ä'], "a")
        .replace(['í', 'ì', 'î', 'ï'], "i")
        .replace(['ó', 'ò', 'ô', 'ö'], "o")
        .replace(['ú', 'ù', 'û', 'ü'], "u")
        .replace('ñ', "n")
        .replace('ç', "c")
        .replace('&', " and ");
    let words: Vec<String> = s
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    let words: Vec<&str> = words
        .iter()
        .map(String::as_str)
        .skip_while(|w| matches!(*w, "the" | "a" | "an"))
        .collect();
    words.join(" ")
}

/// How well a candidate fits: 1 for the same title and year.
pub fn similarity(want: &str, year: Option<u32>, c: &MetaCandidate) -> f32 {
    let (a, b) = (norm(want), norm(&c.title));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut score = if a == b {
        1.0
    } else if b.starts_with(&a) || a.starts_with(&b) {
        0.75
    } else {
        // Shared words.
        let wa: std::collections::HashSet<&str> = a.split(' ').collect();
        let wb: std::collections::HashSet<&str> = b.split(' ').collect();
        let common = wa.intersection(&wb).count() as f32;
        common / (wa.len().max(wb.len()) as f32) * 0.8
    };
    match (year, c.year) {
        (Some(x), Some(y)) if x == y => score += 0.1,
        (Some(x), Some(y)) if x.abs_diff(y) == 1 => {}
        (Some(_), Some(_)) => score -= 0.4,
        // We know the year and the candidate does not say: not sure enough.
        (Some(_), None) => score -= 0.15,
        _ => {}
    }
    score
}

/// ROM filenames often identify one edition while Wikidata groups paired
/// releases under a shared title (for example Pokémon Red and Blue). Compare
/// the distinctive words as well as the normal title score.
fn game_similarity(want: &str, candidate: &str) -> f32 {
    let distinctive = |s: &str| -> std::collections::HashSet<String> {
        norm(s)
            .split_whitespace()
            .filter(|word| {
                !matches!(
                    *word,
                    "the" | "and" | "version" | "edition" | "game" | "video"
                )
            })
            .map(str::to_string)
            .collect()
    };
    let (wanted, found) = (distinctive(want), distinctive(candidate));
    if wanted.len() < 2 || found.is_empty() {
        return 0.0;
    }
    let shared = wanted.intersection(&found).count();
    if shared == wanted.len() {
        if found.len() == wanted.len() {
            1.0
        } else {
            0.9
        }
    } else {
        shared as f32 / wanted.len() as f32 * 0.75
    }
}

pub fn query_for(item: &Item, lib: &Library) -> MetaQuery {
    let title = if item.kind == "game" {
        item.title
            .split(['(', '['])
            .next()
            .unwrap_or(&item.title)
            .replace('_', " ")
            .replace('.', " ")
            .replace(" - ", " ")
            .trim()
            .to_string()
    } else {
        item.title.clone()
    };
    MetaQuery {
        kind: kind_of(item).unwrap_or("").to_string(),
        title,
        year: item.year,
        artist: item.artist.clone(),
        system: (item.kind == "game")
            .then(|| {
                item.parent
                    .clone()
                    .and_then(|p| lib.items.iter().find(|i| i.id == p))
                    .map(|s| s.title.clone())
            })
            .flatten(),
    }
}

/// The context for one provider in one workspace (its key, the cache).
pub fn ctx_for(id: &str, settings: &HashMap<String, services::ServiceSetting>) -> ServiceCtx {
    let cache = crate::stream::cache_dir(&host().data_dir)
        .join("http")
        .join(id);
    ServiceCtx::new(
        settings.get(id).and_then(|s| s.key.clone()),
        "en",
        Some(cache),
    )
    .with_ytdlp(services::ytdlp_config(settings))
}

/// Usable providers for a kind, in the workspace's order.
pub fn providers_for(
    kind: &str,
    settings: &HashMap<String, services::ServiceSetting>,
) -> Vec<std::sync::Arc<dyn services::MetadataProvider>> {
    let mut list: Vec<_> = services::services()
        .metadata
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            let info = p.info();
            info.kinds.contains(&kind) && services::usable(&info, settings.get(info.id))
        })
        .map(|(i, p)| {
            (
                settings
                    .get(p.info().id)
                    .and_then(|s| s.position)
                    .unwrap_or(i as i64 * 10),
                p.clone(),
            )
        })
        .collect();
    list.sort_by_key(|(pos, _)| *pos);
    list.into_iter().map(|(_, p)| p).collect()
}

/// The best candidate across providers, if one is good enough.
async fn best(
    item: &Item,
    lib: &Library,
    settings: &HashMap<String, services::ServiceSetting>,
) -> Option<MetaDetails> {
    let kind = kind_of(item)?;
    let q = query_for(item, lib);
    // A song's artist is a strong signal: candidates by another artist with
    // the same title are common (covers, soundtracks), so push candidates
    // that carry the right name and pull the rest down.
    let artist = (q.kind == "track")
        .then(|| {
            q.artist
                .as_deref()
                .filter(|a| !a.is_empty() && !a.to_lowercase().starts_with("unknown"))
        })
        .flatten();
    let mut game_details: Option<MetaDetails> = None;
    for p in providers_for(kind, settings) {
        let id = p.info().id;
        // A song's automatic lookups ask MusicBrainz only: YouTube joins by
        // the id in the title or by hand (Fix match), never by title search.
        if kind == "track" && id != "musicbrainz" {
            continue;
        }
        let ctx = ctx_for(id, settings);
        let Ok(found) = p.search(&ctx, &q).await else {
            continue;
        };
        let mut scored: Vec<(f32, MetaCandidate)> = found
            .into_iter()
            .map(|c| {
                let mut score =
                    similarity(&q.title, q.year, &c).max(if c.score >= 0.95 && kind == "game" {
                        c.score
                    } else {
                        0.0
                    });
                if kind == "game" {
                    score = score.max(game_similarity(&q.title, &c.title));
                }
                if let Some(a) = artist {
                    let (na, sub) = (norm(a), norm(&c.subtitle));
                    if !sub.is_empty() && (sub.contains(&na) || na.contains(&sub)) {
                        score += 0.3;
                    } else if !sub.is_empty() {
                        score -= 0.2;
                    }
                }
                (score, c)
            })
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        // The best few, checked again against what the details say.
        for (score, c) in scored.into_iter().take(3) {
            if score < if kind == "game" { 0.65 } else { 0.9 } {
                break;
            }
            let Ok(d) = p.details(&ctx, kind, &c.id).await else {
                continue;
            };
            let years_agree = match (q.year, d.year) {
                (Some(a), Some(b)) => a.abs_diff(b) <= 1,
                (Some(_), None) => false,
                _ => true,
            };
            if years_agree {
                if kind != "game" {
                    return Some(d);
                }
                if let Some(found) = game_details.as_mut() {
                    if found.overview.is_empty() {
                        found.overview = d.overview;
                    }
                    if found.poster.is_none() || d.provider == "libretro" {
                        found.poster = d.poster;
                    }
                    if found.backdrop.is_none() || d.provider == "libretro" {
                        found.backdrop = d.backdrop;
                    }
                    if found.year.is_none() {
                        found.year = d.year;
                    }
                    if found.genres.is_empty() {
                        found.genres = d.genres;
                    }
                    found.people.extend(d.people);
                    for (key, value) in d.ids {
                        found.ids.entry(key).or_insert(value);
                    }
                    if found.url.is_none() {
                        found.url = d.url;
                    }
                } else {
                    game_details = Some(d);
                }
            }
        }
    }
    game_details
}

/// Look up what has not been looked up (or everything with `force`).
pub async fn enrich(ws: &Workspace, path: &VfsPath, lib: &Library, force: bool) {
    if ENRICHING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert((ws.org, path.as_str().to_string()), ())
        .is_some()
    {
        return; // one is already running; it reads the same saved state
    }
    let _guard = EnrichGuard(ws.org, path.as_str().to_string());
    let settings = services::settings(ws.org).await;
    let root = match ws.fs.host_path(path).await {
        Ok(r) => r,
        Err(_) => return,
    };
    let pins = pins(&root).await;
    let mut matches = if force {
        HashMap::new()
    } else {
        load(ws, path.as_str()).await
    };
    // Pinned ones that changed, then everything unmatched. Songs come last:
    // whether a song needs its own lookup depends on whether its album
    // matched (the cascade below only tries songs of albums no one knows).
    let mut todo: Vec<&Item> = lib
        .items
        .iter()
        .filter(|i| kind_of(i).is_some() && i.kind != "track")
        .collect();
    todo.extend(lib.items.iter().filter(|i| i.kind == "track"));
    let mut changed = false;
    for item in todo {
        let kind = kind_of(item).unwrap_or("");
        if let Some(pin) = pins.get(&item.id) {
            let current = matches.get(&item.id).cloned().flatten();
            let wanted_none = pin == "none";
            let same = current.as_ref().is_some_and(|m| {
                m.pinned && format!("{}:{}", m.details.provider, m.details.id) == *pin
            });
            if (wanted_none && matches.get(&item.id).is_some_and(|m| m.is_none())) || same {
                continue;
            }
            let found = if wanted_none {
                None
            } else {
                let (provider, id) = pin.split_once(':').unwrap_or(("", ""));
                match services::services()
                    .metadata
                    .iter()
                    .find(|p| p.info().id == provider)
                {
                    Some(p) => p
                        .details(&ctx_for(provider, &settings), kind, id)
                        .await
                        .ok(),
                    None => None,
                }
            };
            if let Some(d) = &found {
                record_details(d).await;
            }
            matches.insert(
                item.id.clone(),
                found.map(|details| Match {
                    details,
                    pinned: true,
                    at: crate::scan::now_ms(),
                }),
            );
            changed = true;
            continue;
        }
        if matches.contains_key(&item.id) {
            continue;
        }
        // The scanner's placeholders ("Unknown album", "Unknown artist") are
        // its names for music it could not identify: sending those to the
        // databases matches random junk, so only the songs inside them are
        // looked up (one by one, below).
        if matches!(item.kind.as_str(), "album" | "artist")
            && matches!(
                norm(&item.title).as_str(),
                "unknown album" | "unknown artist"
            )
        {
            matches.insert(item.id.clone(), None);
            changed = true;
            continue;
        }
        // Songs go one by one, and only when the album they sit in got no
        // match (an unmatched album is loose or obscure music): a matched
        // album's tags and cover are the metadata, and asking MusicBrainz
        // for every song would spend hours of its one-request-a-second
        // rate limit. Songs named `… [dQw4w9WgXcQ].mp3` skip the lookups:
        // the YouTube id in the title is the match.
        if item.kind == "track"
            && item
                .parent
                .as_ref()
                .is_some_and(|p| matches.get(p).is_some_and(|m| m.is_some()))
        {
            continue;
        }
        // YouTube matching is a music thing only: films and shows come from
        // the film/TV databases even when a file name hides a YouTube id.
        let music = matches!(item.kind.as_str(), "album" | "artist" | "track");
        let found = if !music {
            best(item, lib, &settings).await
        } else if let Some(yid) = youtube_id(&item.title) {
            let url = format!("https://www.youtube.com/watch?v={yid}");
            let provider = services::services()
                .metadata
                .iter()
                .find(|p| p.info().id == "youtube");
            let mut got = None;
            if let Some(p) = provider {
                let ctx = ctx_for("youtube", &settings);
                got = p.details(&ctx, kind, &url).await.ok();
            }
            if got.is_some() {
                got
            } else {
                best(item, lib, &settings).await
            }
        } else {
            best(item, lib, &settings).await
        };
        let yt = music && youtube_id(&item.title).is_some() && found.is_some();
        if let Some(d) = &found {
            record_details(d).await;
        }
        if yt {
            if let Some(d) = &found {
                let _ = pin(&root, &item.id, Some(&format!("{}:{}", d.provider, d.id))).await;
            }
        }
        matches.insert(
            item.id.clone(),
            found.map(|details| Match {
                details,
                pinned: yt,
                at: crate::scan::now_ms(),
            }),
        );
        changed = true;
        // Save as we go: a long first match shows up item by item.
        if matches.len() % 5 == 0 {
            save(ws, path.as_str(), &matches).await;
        }
    }
    if changed {
        save(ws, path.as_str(), &matches).await;
    }
}

/// Write a pin into the library folder (`none` for "not in any database").
pub async fn pin(root: &Path, item: &str, value: Option<&str>) -> std::io::Result<()> {
    let mut p = pins(root).await;
    match value {
        Some(v) => {
            p.insert(item.to_string(), v.to_string());
        }
        None => {
            p.remove(item);
        }
    }
    let mut sorted: Vec<_> = p.into_iter().collect();
    sorted.sort();
    let map: serde_json::Map<String, serde_json::Value> =
        sorted.into_iter().map(|(k, v)| (k, v.into())).collect();
    tokio::fs::write(
        root.join(PINS),
        serde_json::to_vec_pretty(&map).unwrap_or_default(),
    )
    .await
}

/// A remote image as an opaque `remote:<hash>` art reference. The server
/// only fetches URLs a provider gave (recorded by [`record_remote`]), never
/// one a browser sends.
pub fn remote(url: &str) -> String {
    format!("remote:{}", remote_key(url))
}

pub fn remote_key(url: &str) -> String {
    blake3::hash(url.as_bytes()).to_hex()[..32].to_string()
}

pub fn remote_dir() -> PathBuf {
    crate::stream::cache_dir(&host().data_dir).join("remote")
}

/// Remember where `remote:<hash>` points.
async fn record_remote(urls: impl Iterator<Item = &String>) {
    let dir = remote_dir();
    let _ = tokio::fs::create_dir_all(&dir).await;
    for u in urls {
        if u.starts_with("https://") || u.starts_with("http://") {
            let f = dir.join(format!("{}.url", remote_key(u)));
            if !f.exists() {
                let _ = tokio::fs::write(f, u).await;
            }
        }
    }
}

/// Remember one URL (a search result's thumbnail).
pub async fn record(url: &str) {
    record_remote(std::iter::once(&url.to_string())).await;
}

/// Drop what was found for an item, so the next enrich looks again.
pub async fn forget(ws: &Workspace, library: &str, item: &str) {
    let mut m = load(ws, library).await;
    if m.remove(item).is_some() {
        save(ws, library, &m).await;
    }
}

async fn record_details(d: &MetaDetails) {
    let stills = d.episodes.iter().filter_map(|e| e.still.as_ref());
    record_remote(d.poster.iter().chain(d.backdrop.iter()).chain(stills)).await;
}

/// The bytes of a `remote:<hash>` image: cached, or fetched once.
pub async fn remote_image(key: &str) -> Option<(Vec<u8>, String)> {
    if key.len() != 32 || !key.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let dir = remote_dir();
    let img = dir.join(format!("{key}.img"));
    let mime_file = dir.join(format!("{key}.mime"));
    if let (Ok(b), Ok(m)) = (
        tokio::fs::read(&img).await,
        tokio::fs::read_to_string(&mime_file).await,
    ) {
        return Some((b, m));
    }
    let url = tokio::fs::read_to_string(dir.join(format!("{key}.url")))
        .await
        .ok()?;
    let res = services::http_client().get(url.trim()).send().await.ok()?;
    if !res.status().is_success() {
        return None;
    }
    let mime = res
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .filter(|m| m.starts_with("image/"))
        .unwrap_or("image/jpeg")
        .to_string();
    let bytes = res.bytes().await.ok()?;
    if bytes.len() > 20 * 1024 * 1024 {
        return None;
    }
    let _ = tokio::fs::write(&img, &bytes).await;
    let _ = tokio::fs::write(&mime_file, &mime).await;
    Some((bytes.to_vec(), mime))
}

/// Fill items from their matches: overview, genres, year, people, rating,
/// and artwork where the files have none. Titles from file names give way to
/// the database's spelling.
pub fn apply(lib: &mut Library, matches: &Matches) {
    let mut episodes: HashMap<String, Vec<services::EpisodeMeta>> = HashMap::new();
    for item in &mut lib.items {
        let Some(Some(m)) = matches.get(&item.id) else {
            continue;
        };
        let d = &m.details;
        if (norm(&item.title) == norm(&d.title) || m.pinned) && !d.title.is_empty() {
            item.title = d.title.clone();
        }
        if item.overview.is_empty() {
            item.overview = d.overview.clone();
        }
        if item.genres.is_empty() {
            item.genres = d.genres.clone();
        }
        item.year = item.year.or(d.year);
        if let Some(a) = &d.artist
            && !a.is_empty()
        {
            item.artist = Some(a.clone());
        }
        if item
            .poster
            .as_deref()
            .is_none_or(|p| p.starts_with("frame:"))
        {
            item.poster = d.poster.as_deref().map(remote).or(item.poster.take());
        }
        if item.backdrop.is_none() {
            item.backdrop = d.backdrop.as_deref().map(remote);
        }
        for (k, v) in &d.ids {
            item.ids.entry(k.clone()).or_insert_with(|| v.clone());
        }
        item.people = d.people.clone();
        item.rating = d.rating;
        item.matched = Some(format!("{}:{}", d.provider, d.id));
        item.link = d.url.clone();
        if !d.episodes.is_empty() {
            episodes.insert(item.id.clone(), d.episodes.clone());
        }
    }
    // Episodes: names, summaries and stills by season and number.
    if episodes.is_empty() {
        return;
    }
    let season_show: HashMap<String, String> = lib
        .items
        .iter()
        .filter(|i| i.kind == "season")
        .filter_map(|s| Some((s.id.clone(), s.parent.clone()?)))
        .collect();
    for item in lib.items.iter_mut().filter(|i| i.kind == "episode") {
        let Some(show) = item.parent.as_ref().and_then(|s| season_show.get(s)) else {
            continue;
        };
        let Some(list) = episodes.get(show) else {
            continue;
        };
        let (Some(season), Some(n)) = (item.disc, item.number) else {
            continue;
        };
        if let Some(e) = list.iter().find(|e| e.season == season && e.number == n) {
            let generic = item.title.starts_with("Episode ")
                || item.title.chars().all(|c| c.is_ascii_digit() || c == ' ');
            if generic && !e.title.is_empty() {
                item.title = e.title.clone();
            }
            if item.overview.is_empty() {
                item.overview = e.overview.clone();
            }
            if item
                .poster
                .as_deref()
                .is_none_or(|p| p.starts_with("frame:"))
                && let Some(s) = &e.still
            {
                item.poster = Some(remote(s));
            }
            item.date = item.date.take().or(e.aired.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(title: &str, year: Option<u32>) -> MetaCandidate {
        MetaCandidate {
            title: title.into(),
            year,
            ..Default::default()
        }
    }

    #[test]
    fn matching_is_strict() {
        assert!(similarity("Blade Runner", Some(1982), &c("Blade Runner", Some(1982))) >= 1.0);
        assert!(similarity("The Office", None, &c("Office", Some(2005))) >= 0.9);
        assert!(
            similarity(
                "Blade Runner",
                Some(1982),
                &c("Blade Runner 2049", Some(2017))
            ) < 0.9
        );
        assert!(
            similarity("Heat", Some(1995), &c("Heat", Some(1986))) < 0.9,
            "a remake is another film"
        );
        assert!(similarity("Amélie", None, &c("Amélie", Some(2001))) >= 0.9);
        assert!(
            similarity("Sunrise", Some(1927), &c("Sunrise", None)) < 0.9,
            "a known year needs a candidate year"
        );
        assert_eq!(
            norm("Blade Runner: The Final Cut"),
            "blade runner the final cut"
        );
    }
}
