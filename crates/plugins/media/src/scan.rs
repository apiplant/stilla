//! The library index (doc 19): what a media directory holds, built from its
//! files alone — sidecars (`.nfo`, `poster.jpg`), embedded tags, then names.
//! A projection: deleting it loses nothing (progress lives elsewhere).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::names::{self, Episode};
use crate::probe::{self, Probe};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Movies,
    Tv,
    Music,
    Videos,
    Photos,
    Games,
    Ebooks,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        Some(
            match s.to_ascii_lowercase().replace(['-', '_', ' '], "").as_str() {
                "movies" | "movie" | "films" => Kind::Movies,
                "tv" | "tvshows" | "shows" | "series" => Kind::Tv,
                "music" => Kind::Music,
                "videos" | "shortvideos" | "clips" | "homevideos" => Kind::Videos,
                "photos" | "pictures" | "camera" | "cameraroll" => Kind::Photos,
                "games" | "roms" | "retrogames" | "retrogaming" => Kind::Games,
                "ebooks" | "ebook" | "books" => Kind::Ebooks,
                _ => return None,
            },
        )
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Movies => "movies",
            Kind::Tv => "tv",
            Kind::Music => "music",
            Kind::Videos => "videos",
            Kind::Photos => "photos",
            Kind::Games => "games",
            Kind::Ebooks => "ebooks",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Item {
    /// Stable within the library: a hash of the relative path (files) or of
    /// the grouping (`show`, `season`, `album`, `artist`).
    pub id: String,
    /// movie, show, season, episode, artist, album, track, video, photo, game, system, ebook
    pub kind: String,
    pub title: String,
    pub sort: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Season, episode or track number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disc: Option<u32>,
    /// The playable file (workspace path).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Image: a workspace path, or `embedded:<path>` (cover inside a file),
    /// or `frame:<path>` (a frame of a video).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poster: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_art: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub overview: String,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub genres: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    /// When it came into the library (file mtime, ms).
    pub added: i64,
    /// For short videos: when it was recorded (ISO date).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tech: Option<Tech>,
    /// Provider ids from sidecars (`tmdb`, `imdb`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty", default)]
    pub ids: BTreeMap<String, String>,
    /// Sidecar subtitles (workspace paths).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub subtitles: Vec<String>,
    /// Number of children (episodes in a season, tracks on an album…).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_order: Option<Vec<String>>,
    /// From the metadata match: cast, director…
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub people: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub rating: Option<f32>,
    /// `provider:id` of the match applied.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub matched: Option<String>,
    /// The item's page on that service.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub link: Option<String>,
    /// A picture's EXIF (Photos).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub photo: Option<crate::photos::Photo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Tech {
    pub container: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vcodec: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acodec: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    pub hdr: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channels: Option<u32>,
    pub size: u64,
}

/// A probe remembered with the file's size and mtime, so a rescan only
/// probes what changed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cached {
    pub size: u64,
    pub mtime: i64,
    pub probe: Option<Probe>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<crate::photos::Photo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Library {
    pub kind: Option<Kind>,
    pub title: String,
    /// The library's folder (workspace path).
    pub path: String,
    pub scanned_at: i64,
    pub items: Vec<Item>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folder_albums: BTreeMap<String, Item>,
    /// Relative path → probe.
    #[serde(default)]
    pub probes: HashMap<String, Cached>,
}

pub fn id(seed: &str) -> String {
    blake3::hash(seed.as_bytes()).to_hex()[..16].to_string()
}

struct File {
    /// Relative to the library, `/`-separated.
    rel: String,
    host: PathBuf,
    size: u64,
    mtime: i64,
}

impl File {
    fn name(&self) -> &str {
        self.rel.rsplit('/').next().unwrap_or(&self.rel)
    }
    fn dir(&self) -> &str {
        self.rel.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
    }
}

/// Every file under `root`, skipping hidden entries and nested libraries.
fn walk(root: &Path) -> Vec<File> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, rel)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let child = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                // A library inside this one is its own (doc 19, nesting).
                if !e.path().join(crate::MARKER).exists() {
                    stack.push((e.path(), child));
                }
            } else if meta.is_file() {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                out.push(File {
                    rel: child,
                    host: e.path(),
                    size: meta.len(),
                    mtime,
                });
            }
            if out.len() > 200_000 {
                return out;
            }
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    out
}

/// A library from its folder. `previous` saves probing unchanged files.
pub fn scan(
    root: &Path,
    path: &str,
    kind: Kind,
    title: &str,
    previous: Option<&Library>,
) -> Library {
    let files = walk(root);
    if kind == Kind::Photos {
        return scan_photos(files, path, title, previous);
    }
    let mut probes = HashMap::new();
    let mut probe_of = |f: &File| -> Option<Probe> {
        if let Some(c) = previous.and_then(|p| p.probes.get(&f.rel))
            && c.size == f.size
            && c.mtime == f.mtime
        {
            probes.insert(f.rel.clone(), c.clone());
            return c.probe.clone();
        }
        let p = probe::ffprobe(&f.host);
        probes.insert(
            f.rel.clone(),
            Cached {
                size: f.size,
                mtime: f.mtime,
                probe: p.clone(),
                photo: None,
            },
        );
        p
    };
    let ws = |rel: &str| -> String {
        if rel.is_empty() {
            path.to_string()
        } else {
            format!("{}/{rel}", path.trim_end_matches('/'))
        }
    };
    let names_in: HashMap<&str, Vec<&File>> = files.iter().fold(HashMap::new(), |mut m, f| {
        m.entry(f.dir()).or_default().push(f);
        m
    });
    // An image in `dir` named like one of `stems`.
    let art = |dir: &str, stems: &[String]| -> Option<String> {
        let list = names_in.get(dir)?;
        for s in stems {
            for f in list {
                if names::is_image(f.name()) && names::stem(f.name()).eq_ignore_ascii_case(s) {
                    return Some(ws(&f.rel));
                }
            }
        }
        None
    };
    let text = |f: &File| std::fs::read_to_string(&f.host).unwrap_or_default();
    let subs_for = |f: &File| -> Vec<String> {
        let stem = names::stem(f.name()).to_string();
        names_in
            .get(f.dir())
            .into_iter()
            .flatten()
            .filter(|s| {
                let e = names::ext(s.name());
                matches!(e.as_str(), "srt" | "vtt" | "ass" | "ssa") && s.name().starts_with(&stem)
            })
            .map(|s| ws(&s.rel))
            .collect()
    };
    let tech = |p: &Option<Probe>, size: u64| {
        p.as_ref().map(|p| Tech {
            container: p.container.clone(),
            vcodec: p.vcodec.clone(),
            acodec: p.acodec.clone(),
            width: p.width,
            height: p.height,
            hdr: p.hdr,
            channels: p.channels,
            size,
        })
    };
    let mut items: Vec<Item> = Vec::new();

    match kind {
        Kind::Photos => {}
        Kind::Ebooks => {
            for f in &files {
                if !crate::ebooks::supports(&names::ext(f.name())) {
                    continue;
                }
                let stem = names::stem(f.name());
                let title = stem.replace(['_', '.'], " ").trim().to_string();
                items.push(Item {
                    id: id(&f.rel),
                    kind: "ebook".into(),
                    sort: names::sort_title(&title),
                    title,
                    file: Some(ws(&f.rel)),
                    poster: art(f.dir(), &[stem.to_string(), format!("{stem}-cover")]),
                    added: f.mtime,
                    ..Default::default()
                });
            }
        }
        Kind::Games => {
            let mut systems: BTreeMap<String, Item> = BTreeMap::new();
            for f in &files {
                let ext = names::ext(f.name());
                let system = match ext.as_str() {
                    "gb" => "Game Boy",
                    "gbc" => "Game Boy Color",
                    "gba" => "Game Boy Advance",
                    "nes" | "fds" => "Nintendo Entertainment System",
                    "sfc" | "smc" => "Super Nintendo",
                    "n64" | "z64" | "v64" => "Nintendo 64",
                    "md" | "gen" | "smd" => "Sega Genesis",
                    "sms" => "Master System",
                    "gg" => "Game Gear",
                    "lnx" => "Atari Lynx",
                    "ngp" | "ngc" => "Neo Geo Pocket",
                    "ws" | "wsc" => "WonderSwan",
                    "vb" => "Virtual Boy",
                    "nds" => "Nintendo DS",
                    "a26" => "Atari 2600",
                    "a78" => "Atari 7800",
                    "chf" => "Fairchild Channel F",
                    "int" => "Intellivision",
                    "col" => "ColecoVision",
                    "vec" => "Vectrex",
                    "j64" => "Atari Jaguar",
                    "psx" | "pbp" => "PlayStation",
                    _ => continue,
                };
                let system_id = id(&format!("system:{system}"));
                let parent = systems.entry(system.to_string()).or_insert_with(|| Item {
                    id: system_id.clone(),
                    kind: "system".into(),
                    title: system.into(),
                    sort: system.to_lowercase(),
                    added: f.mtime,
                    ..Default::default()
                });
                *parent.count.get_or_insert(0) += 1;

                let stem = names::stem(f.name());
                let title = stem.replace(['_', '.'], " ").trim().to_string();
                let mut game = Item {
                    id: id(&f.rel),
                    kind: "game".into(),
                    title: title.clone(),
                    sort: names::sort_title(&title),
                    parent: Some(system_id),
                    file: Some(ws(&f.rel)),
                    added: f.mtime,
                    ..Default::default()
                };
                game.poster = art(f.dir(), &[stem.to_string(), format!("{stem}-boxart")]);
                items.push(game);
            }
            items.extend(systems.into_values());
        }
        Kind::Movies => {
            let videos: Vec<&File> = files
                .iter()
                .filter(|f| names::is_video(f.name()) && !names::is_extra_file(f.name()))
                .filter(|f| !f.rel.split('/').any(names::is_extras_folder))
                .collect();
            let mut per_dir: BTreeMap<&str, Vec<&File>> = BTreeMap::new();
            for v in &videos {
                per_dir.entry(v.dir()).or_default().push(v);
            }
            for (dir, list) in per_dir {
                let alone = list.len() == 1 && !dir.is_empty();
                for f in list {
                    let stem = names::stem(f.name()).to_string();
                    let folder = dir.rsplit('/').next().unwrap_or(dir);
                    let (mut title, mut year) =
                        names::title_year(if alone { folder } else { &stem });
                    // A sidecar `.nfo`: `<stem>.nfo`, or `movie.nfo` when alone.
                    let nfo_file = names_in.get(dir).into_iter().flatten().find(|n| {
                        let s = names::stem(n.name());
                        names::ext(n.name()) == "nfo"
                            && (s == stem || (alone && s.eq_ignore_ascii_case("movie")))
                    });
                    let mut item = Item {
                        id: id(&f.rel),
                        kind: "movie".into(),
                        file: Some(ws(&f.rel)),
                        added: f.mtime,
                        subtitles: subs_for(f),
                        ..Default::default()
                    };
                    if let Some(n) = nfo_file.map(|n| probe::nfo(&text(n))) {
                        title = n.title.unwrap_or(title);
                        year = n.year.or(year);
                        item.overview = n.plot.unwrap_or_default();
                        item.genres = n.genres;
                        if let Some(t) = n.tmdb {
                            item.ids.insert("tmdb".into(), t);
                        }
                        if let Some(t) = n.imdb {
                            item.ids.insert("imdb".into(), t);
                        }
                    }
                    let mut poster_names = vec![format!("{stem}-poster"), format!("{stem}.poster")];
                    let mut backdrop_names =
                        vec![format!("{stem}-fanart"), format!("{stem}-backdrop")];
                    if alone {
                        poster_names.extend(["poster", "folder", "cover"].map(String::from));
                        backdrop_names
                            .extend(["fanart", "backdrop", "background"].map(String::from));
                    }
                    item.poster = art(dir, &poster_names);
                    item.backdrop = art(dir, &backdrop_names);
                    let p = probe_of(f);
                    if item.poster.is_none() && p.as_ref().is_some_and(|p| p.cover) {
                        item.poster = Some(format!("embedded:{}", ws(&f.rel)));
                    }
                    item.duration = p.as_ref().and_then(|p| p.duration);
                    item.tech = tech(&p, f.size);
                    item.sort = names::sort_title(&title);
                    item.title = title;
                    item.year = year;
                    items.push(item);
                }
            }
        }
        Kind::Tv => {
            let mut shows: BTreeMap<String, Item> = BTreeMap::new();
            let mut seasons: BTreeMap<(String, u32), Item> = BTreeMap::new();
            for f in files
                .iter()
                .filter(|f| names::is_video(f.name()) && !names::is_extra_file(f.name()))
            {
                let parts: Vec<&str> = f.rel.split('/').collect();
                let stem = names::stem(f.name()).to_string();
                let marker: Option<Episode> = names::episode(&stem);
                // The show: the first folder, else the name before S01E02.
                let (show_name, show_dir) = if parts.len() > 1 {
                    (names::title_year(parts[0]).0, parts[0].to_string())
                } else {
                    let s = marker
                        .as_ref()
                        .map(|m| m.show.clone())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "Other".into());
                    (s, String::new())
                };
                let season_no = marker
                    .as_ref()
                    .map(|m| m.season)
                    .or_else(|| {
                        parts
                            .iter()
                            .rev()
                            .skip(1)
                            .find_map(|p| names::season_folder(p))
                    })
                    .unwrap_or(1);
                let ep_no = marker
                    .as_ref()
                    .map(|m| m.episode)
                    .or_else(|| names::track(f.name()).1);
                let show_id = id(&format!("show:{}", show_name.to_lowercase()));
                let show = shows.entry(show_id.clone()).or_insert_with(|| {
                    let tvnfo = names_in
                        .get(show_dir.as_str())
                        .into_iter()
                        .flatten()
                        .find(|n| n.name().eq_ignore_ascii_case("tvshow.nfo"))
                        .map(|n| probe::nfo(&text(n)))
                        .unwrap_or_default();
                    let (t, y) = names::title_year(&show_name);
                    Item {
                        id: show_id.clone(),
                        kind: "show".into(),
                        sort: names::sort_title(tvnfo.title.as_deref().unwrap_or(&t)),
                        title: tvnfo.title.unwrap_or(t),
                        year: tvnfo.year.or(y),
                        overview: tvnfo.plot.unwrap_or_default(),
                        genres: tvnfo.genres,
                        poster: if show_dir.is_empty() {
                            None
                        } else {
                            art(
                                &show_dir,
                                &["poster".into(), "folder".into(), "cover".into()],
                            )
                        },
                        backdrop: if show_dir.is_empty() {
                            None
                        } else {
                            art(
                                &show_dir,
                                &["fanart".into(), "backdrop".into(), "background".into()],
                            )
                        },
                        count: Some(0),
                        ..Default::default()
                    }
                });
                show.added = show.added.max(f.mtime);
                *show.count.get_or_insert(0) += 1;
                let show_poster = show.poster.clone();
                let season_id = id(&format!("season:{show_id}:{season_no}"));
                let season = seasons
                    .entry((show_id.clone(), season_no))
                    .or_insert_with(|| {
                        let season_art = if show_dir.is_empty() {
                            None
                        } else {
                            art(
                                &show_dir,
                                &[
                                    format!("season{season_no:02}-poster"),
                                    format!("season{season_no}-poster"),
                                ],
                            )
                        };
                        Item {
                            id: season_id.clone(),
                            kind: "season".into(),
                            title: if season_no == 0 {
                                "Specials".into()
                            } else {
                                format!("Season {season_no}")
                            },
                            sort: format!("{season_no:04}"),
                            parent: Some(show_id.clone()),
                            number: Some(season_no),
                            poster: season_art.or(show_poster),
                            count: Some(0),
                            ..Default::default()
                        }
                    });
                *season.count.get_or_insert(0) += 1;
                season.added = season.added.max(f.mtime);
                let p = probe_of(f);
                let title = marker
                    .as_ref()
                    .map(|m| m.title.clone())
                    .filter(|t| !t.is_empty())
                    .or_else(|| {
                        // `03 - The Dundies`: the name after the number.
                        let (_, n, t) = names::track(f.name());
                        (n.is_some() && !t.is_empty()).then_some(t)
                    })
                    .unwrap_or_else(|| match ep_no {
                        Some(n) => format!("Episode {n}"),
                        None => stem.clone(),
                    });
                let thumb = art(f.dir(), &[format!("{stem}-thumb"), stem.clone()]);
                items.push(Item {
                    id: id(&f.rel),
                    kind: "episode".into(),
                    sort: format!("{season_no:04}-{:05}", ep_no.unwrap_or(0)),
                    title,
                    parent: Some(season_id),
                    number: ep_no,
                    disc: Some(season_no),
                    file: Some(ws(&f.rel)),
                    poster: thumb.or_else(|| Some(format!("frame:{}", ws(&f.rel)))),
                    duration: p.as_ref().and_then(|p| p.duration),
                    tech: tech(&p, f.size),
                    added: f.mtime,
                    subtitles: subs_for(f),
                    ..Default::default()
                });
            }
            items.extend(shows.into_values());
            items.extend(seasons.into_values());
        }
        Kind::Music => {
            let mut albums: BTreeMap<String, Item> = BTreeMap::new();
            let mut artists: BTreeMap<String, Item> = BTreeMap::new();
            for f in files.iter().filter(|f| names::is_audio(f.name())) {
                let p = probe_of(f);
                let tags = p.as_ref().map(|p| p.tags.clone()).unwrap_or_default();
                let parts: Vec<&str> = f.rel.split('/').collect();
                let (disc_n, track_n, name_title) = names::track(f.name());
                let folder_album = parts.len().checked_sub(2).map(|i| parts[i]).filter(|a| {
                    names::season_folder(a).is_none()
                        && !a.to_ascii_lowercase().starts_with("cd")
                        && !a.to_ascii_lowercase().starts_with("disc")
                });
                let folder_album =
                    folder_album.or_else(|| parts.len().checked_sub(3).map(|i| parts[i]));
                let folder_artist = if parts.len() >= 3 {
                    Some(parts[0])
                } else {
                    None
                };
                let album_artist = tags
                    .get("album_artist")
                    .or(tags.get("albumartist"))
                    .or(tags.get("artist"))
                    .cloned()
                    .or(folder_artist.map(str::to_string))
                    .unwrap_or_else(|| "Unknown artist".into());
                let album = tags
                    .get("album")
                    .cloned()
                    .or(folder_album.map(|a| names::title_year(a).0))
                    .unwrap_or_else(|| "Unknown album".into());
                let num = |k: &str| {
                    tags.get(k)
                        .and_then(|t| t.split('/').next()?.trim().parse::<u32>().ok())
                };
                let year = tags
                    .get("date")
                    .or(tags.get("year"))
                    .and_then(|d| d.get(..4)?.parse().ok());
                let artist_id = id(&format!("artist:{}", album_artist.to_lowercase()));
                let album_id = id(&format!(
                    "album:{}:{}",
                    album_artist.to_lowercase(),
                    album.to_lowercase()
                ));
                let a = artists.entry(artist_id.clone()).or_insert_with(|| Item {
                    id: artist_id.clone(),
                    kind: "artist".into(),
                    sort: names::sort_title(&album_artist),
                    title: album_artist.clone(),
                    poster: folder_artist.and_then(|d| art(d, &["artist".into(), "folder".into()])),
                    count: Some(0),
                    ..Default::default()
                });
                a.added = a.added.max(f.mtime);
                let al = albums.entry(album_id.clone()).or_insert_with(|| Item {
                    id: album_id.clone(),
                    kind: "album".into(),
                    sort: names::sort_title(&album),
                    title: album.clone(),
                    parent: Some(artist_id.clone()),
                    artist: Some(album_artist.clone()),
                    count: Some(0),
                    ..Default::default()
                });
                al.year = al.year.or(year);
                al.added = al.added.max(f.mtime);
                *al.count.get_or_insert(0) += 1;
                if al.genres.is_empty()
                    && let Some(g) = tags.get("genre")
                {
                    al.genres = vec![g.clone()];
                }
                if al.poster.is_none() {
                    al.poster = art(
                        f.dir(),
                        &[
                            "cover".into(),
                            "folder".into(),
                            "front".into(),
                            "album".into(),
                        ],
                    )
                    .or_else(|| {
                        p.as_ref()
                            .filter(|p| p.cover)
                            .map(|_| format!("embedded:{}", ws(&f.rel)))
                    });
                }
                let title = tags.get("title").cloned().unwrap_or(name_title);
                let track_no = num("track").or(track_n);
                let disc = num("disc").or(disc_n);
                items.push(Item {
                    id: id(&f.rel),
                    kind: "track".into(),
                    sort: format!("{:03}-{:04}", disc.unwrap_or(1), track_no.unwrap_or(0)),
                    title,
                    parent: Some(album_id),
                    number: track_no,
                    disc,
                    artist: tags.get("artist").cloned().or(Some(album_artist.clone())),
                    file: Some(ws(&f.rel)),
                    duration: p.as_ref().and_then(|p| p.duration),
                    tech: tech(&p, f.size),
                    added: f.mtime,
                    year,
                    ..Default::default()
                });
            }
            // Album counts per artist; artist art falls back to an album's.
            for al in albums.values() {
                if let Some(a) = al.parent.as_ref().and_then(|p| artists.get_mut(p)) {
                    *a.count.get_or_insert(0) += 1;
                    if a.poster.is_none() {
                        a.poster = al.poster.clone();
                    }
                }
            }
            items.extend(artists.into_values());
            items.extend(albums.into_values());
        }
        Kind::Videos => {
            for f in files.iter().filter(|f| names::is_video(f.name())) {
                let p = probe_of(f);
                let created = p
                    .as_ref()
                    .and_then(|p| p.tags.get("creation_time").cloned());
                let date = created
                    .map(|c| c.chars().take(10).collect::<String>())
                    .unwrap_or_else(|| day_of(f.mtime));
                let stem = names::stem(f.name()).replace(['_', '.'], " ");
                let title = p
                    .as_ref()
                    .and_then(|p| p.tags.get("title").cloned())
                    .unwrap_or(stem);
                items.push(Item {
                    id: id(&f.rel),
                    kind: "video".into(),
                    sort: format!("{date}-{}", f.rel),
                    title,
                    file: Some(ws(&f.rel)),
                    poster: art(f.dir(), &[names::stem(f.name()).to_string()])
                        .or_else(|| Some(format!("frame:{}", ws(&f.rel)))),
                    duration: p.as_ref().and_then(|p| p.duration),
                    tech: tech(&p, f.size),
                    added: f.mtime,
                    date: Some(date),
                    parent: (!f.dir().is_empty()).then(|| f.dir().to_string()),
                    ..Default::default()
                });
            }
        }
    }
    Library {
        kind: Some(kind),
        title: title.to_string(),
        path: path.to_string(),
        scanned_at: now_ms(),
        items,
        folder_albums: BTreeMap::new(),
        probes,
    }
}

/// A Photos directory: every picture and video, by when it was taken.
/// Each folder is an album (`parent`). A RAW next to a JPEG of the same
/// name shows once, as the JPEG.
fn scan_photos(files: Vec<File>, path: &str, title: &str, previous: Option<&Library>) -> Library {
    use crate::photos;
    let ws = |rel: &str| format!("{}/{rel}", path.trim_end_matches('/'));
    let stems: HashSet<(String, String)> = files
        .iter()
        .filter(|f| {
            !crate::manual::is_icon(f.name())
                && (photos::WEB.contains(&names::ext(f.name()).as_str())
                    || photos::HEIF.contains(&names::ext(f.name()).as_str()))
        })
        .map(|f| {
            (
                f.dir().to_string(),
                names::stem(f.name()).to_ascii_lowercase(),
            )
        })
        .collect();
    let mut probes = HashMap::new();
    let mut items = Vec::new();
    for f in &files {
        if crate::manual::is_icon(f.name()) {
            continue;
        }
        let ext = names::ext(f.name());
        let picture = photos::is_photo(&ext);
        if !picture && !names::is_video(f.name()) {
            continue;
        }
        if photos::RAW.contains(&ext.as_str())
            && stems.contains(&(
                f.dir().to_string(),
                names::stem(f.name()).to_ascii_lowercase(),
            ))
        {
            continue;
        }
        let cached = previous
            .and_then(|p| p.probes.get(&f.rel))
            .filter(|c| c.size == f.size && c.mtime == f.mtime)
            .cloned();
        let c = cached.unwrap_or_else(|| Cached {
            size: f.size,
            mtime: f.mtime,
            probe: (!picture).then(|| probe::ffprobe(&f.host)).flatten(),
            photo: picture.then(|| photos::read(&f.host)).flatten(),
        });
        let file = ws(&f.rel);
        let taken = if picture {
            c.photo.as_ref().and_then(|p| p.taken.clone())
        } else {
            c.probe
                .as_ref()
                .and_then(|p| p.tags.get("creation_time"))
                .map(|t| t.chars().take(19).collect::<String>())
        };
        let date = taken
            .as_deref()
            .map(|t| t.chars().take(10).collect())
            .unwrap_or_else(|| day_of(f.mtime));
        let poster = if photos::WEB.contains(&ext.as_str()) {
            file.clone()
        } else if photos::RAW.contains(&ext.as_str()) {
            format!("raw:{file}")
        } else if picture {
            format!("embedded:{file}")
        } else {
            format!("frame:{file}")
        };
        let mut photo = c.photo.clone().unwrap_or_default();
        if !picture {
            photo.taken = taken.clone();
        }
        if photo.width.is_none() {
            photo.width = c.probe.as_ref().and_then(|p| p.width);
            photo.height = c.probe.as_ref().and_then(|p| p.height);
        }
        items.push(Item {
            id: id(&f.rel),
            kind: if picture { "photo" } else { "video" }.into(),
            title: names::stem(f.name()).to_string(),
            sort: format!(
                "{}|{}",
                taken.clone().unwrap_or_else(|| format!("{date}T00:00:00")),
                f.rel
            ),
            file: Some(file),
            poster: Some(poster),
            duration: c.probe.as_ref().and_then(|p| p.duration),
            added: f.mtime,
            date: Some(date),
            parent: (!f.dir().is_empty()).then(|| f.dir().to_string()),
            photo: Some(photo),
            ..Default::default()
        });
        probes.insert(f.rel.clone(), c);
    }
    items.sort_by(|a, b| b.sort.cmp(&a.sort));
    Library {
        kind: Some(Kind::Photos),
        title: title.to_string(),
        path: path.to_string(),
        scanned_at: now_ms(),
        items,
        folder_albums: BTreeMap::new(),
        probes,
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Milliseconds since the epoch → `YYYY-MM-DD` (UTC).
pub fn day_of(ms: i64) -> String {
    let z = ms.div_euclid(86_400_000) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(root: &Path, rel: &str, body: &[u8]) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }

    #[test]
    fn movies_from_folders_files_and_sidecars() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        touch(r, "Blade Runner (1982)/Blade.Runner.1982.1080p.mkv", b"x");
        touch(r, "Blade Runner (1982)/poster.jpg", b"x");
        touch(
            r,
            "Blade Runner (1982)/movie.nfo",
            b"<movie><title>Blade Runner</title><plot>Rain.</plot><genre>Sci-Fi</genre></movie>",
        );
        touch(r, "Blade Runner (1982)/Extras/Making of.mkv", b"x");
        touch(
            r,
            "Blade Runner (1982)/Blade.Runner.1982.1080p.en.srt",
            b"x",
        );
        touch(r, "Loose/Heat (1995).mp4", b"x");
        touch(r, "Loose/Ronin.1998.720p.mkv", b"x");
        touch(r, "Loose/Ronin.1998.720p-poster.png", b"x");
        touch(r, "Loose/sample.mkv", b"x");
        let lib = scan(r, "/Films", Kind::Movies, "Films", None);
        let mut titles: Vec<_> = lib
            .items
            .iter()
            .map(|i| (i.title.as_str(), i.year))
            .collect();
        titles.sort();
        assert_eq!(
            titles,
            [
                ("Blade Runner", Some(1982)),
                ("Heat", Some(1995)),
                ("Ronin", Some(1998))
            ]
        );
        let br = lib
            .items
            .iter()
            .find(|i| i.title == "Blade Runner")
            .unwrap();
        assert_eq!(
            br.poster.as_deref(),
            Some("/Films/Blade Runner (1982)/poster.jpg")
        );
        assert_eq!(br.overview, "Rain.");
        assert_eq!(br.subtitles.len(), 1);
        let ronin = lib.items.iter().find(|i| i.title == "Ronin").unwrap();
        assert_eq!(
            ronin.poster.as_deref(),
            Some("/Films/Loose/Ronin.1998.720p-poster.png")
        );
    }

    #[test]
    fn tv_shows_seasons_episodes() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        touch(r, "The Office/poster.jpg", b"x");
        touch(r, "The Office/Season 1/The.Office.S01E01.Pilot.mkv", b"x");
        touch(
            r,
            "The Office/Season 1/The.Office.S01E02.Diversity.Day.mkv",
            b"x",
        );
        touch(r, "The Office/Season 2/03 - The Dundies.mkv", b"x");
        touch(r, "Loose.Show.S02E05.Five.mkv", b"x");
        let lib = scan(r, "/TV", Kind::Tv, "TV", None);
        let shows: Vec<_> = lib
            .items
            .iter()
            .filter(|i| i.kind == "show")
            .map(|i| i.title.as_str())
            .collect();
        assert_eq!(shows.len(), 2);
        assert!(shows.contains(&"The Office") && shows.contains(&"Loose Show"));
        let office = lib.items.iter().find(|i| i.title == "The Office").unwrap();
        assert_eq!(office.poster.as_deref(), Some("/TV/The Office/poster.jpg"));
        let seasons: Vec<_> = lib
            .items
            .iter()
            .filter(|i| i.parent.as_deref() == Some(office.id.as_str()))
            .map(|i| (i.number, i.count))
            .collect();
        assert_eq!(seasons.len(), 2);
        let dundies = lib.items.iter().find(|i| i.title == "The Dundies").unwrap();
        assert_eq!((dundies.disc, dundies.number), (Some(2), Some(3)));
        let pilot = lib.items.iter().find(|i| i.title == "Pilot").unwrap();
        assert_eq!(pilot.number, Some(1));
    }

    #[test]
    fn music_from_folders() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        touch(r, "Radiohead/OK Computer (1997)/01 - Airbag.mp3", b"x");
        touch(
            r,
            "Radiohead/OK Computer (1997)/02 - Paranoid Android.mp3",
            b"x",
        );
        touch(r, "Radiohead/OK Computer (1997)/cover.jpg", b"x");
        let lib = scan(r, "/Music", Kind::Music, "Music", None);
        let album = lib.items.iter().find(|i| i.kind == "album").unwrap();
        assert_eq!(
            (album.title.as_str(), album.artist.as_deref(), album.count),
            ("OK Computer", Some("Radiohead"), Some(2))
        );
        assert_eq!(
            album.poster.as_deref(),
            Some("/Music/Radiohead/OK Computer (1997)/cover.jpg")
        );
        let tracks: Vec<_> = lib
            .items
            .iter()
            .filter(|i| i.kind == "track")
            .map(|i| (i.number, i.title.as_str()))
            .collect();
        assert_eq!(tracks, [(Some(1), "Airbag"), (Some(2), "Paranoid Android")]);
        let artist = lib.items.iter().find(|i| i.kind == "artist").unwrap();
        assert_eq!(
            (artist.title.as_str(), artist.count),
            ("Radiohead", Some(1))
        );
    }

    #[test]
    fn games_are_grouped_under_their_system() {
        let t = tempfile::tempdir().unwrap();
        let rom = t
            .path()
            .join("Pokemon - Red Version (USA, Europe) (SGB Enhanced).gb");
        if let Some(source) = std::env::var_os("STILLA_TEST_ROM") {
            std::fs::copy(source, &rom).unwrap();
        } else {
            touch(
                t.path(),
                rom.file_name().unwrap().to_str().unwrap(),
                b"test rom",
            );
        }
        touch(t.path(), "readme.txt", b"not a game");

        let lib = scan(t.path(), "/Media/Games", Kind::Games, "Games", None);
        let game = lib.items.iter().find(|i| i.kind == "game").unwrap();
        let system = lib.items.iter().find(|i| i.kind == "system").unwrap();
        assert_eq!(
            game.title,
            "Pokemon - Red Version (USA, Europe) (SGB Enhanced)"
        );
        assert_eq!(system.title, "Game Boy");
        assert_eq!(game.parent.as_deref(), Some(system.id.as_str()));
        assert_eq!(system.count, Some(1));
        assert!(game.file.as_deref().unwrap().ends_with(".gb"));
        assert_eq!(lib.items.len(), 2);
    }
}
