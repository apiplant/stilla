//! `metadata`: who a film, show, album or game is (doc 19 "Metadata
//! providers"). Each provider is a [`MetadataProvider`]; the media plugin
//! asks the enabled ones, in order, and keeps what it learns.
//!
//! Without any setup: TVmaze (TV), IMDb and Wikidata + Wikipedia (films and
//! shows), MusicBrainz and the Cover Art Archive (music), libretro-thumbnails
//! (game box art). With a key: TMDB (films and TV). Another database is another provider — in this
//! crate or any plugin (`Registrar::metadata_provider`).

pub mod subs;

use std::time::Duration;

use serde_json::Value;
use stilla_plugin_api::services::{
    BoxFut, EpisodeMeta, KeyNeed, MetaCandidate, MetaDetails, MetaQuery, MetadataProvider,
    ServiceCtx, ServiceInfo, enc,
};
use stilla_plugin_api::{Error, Manifest, Plugin, Registrar, Result};

const DAY: Duration = Duration::from_secs(86_400);
const MONTH: Duration = Duration::from_secs(30 * 86_400);

pub struct Metadata;

impl Plugin for Metadata {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: "metadata",
            name: "Media metadata",
            version: env!("CARGO_PKG_VERSION"),
            api: stilla_plugin_api::API_VERSION,
        }
    }
    fn register(&self, r: &mut Registrar) {
        r.metadata_provider(TvMaze)
            .metadata_provider(Wikidata)
            .metadata_provider(Imdb)
            .metadata_provider(MusicBrainz)
            .metadata_provider(YouTube)
            .metadata_provider(Libretro)
            .metadata_provider(Tmdb)
            .subtitle_provider(subs::OpenSubtitles)
            .subtitle_provider(subs::SubDl)
            .lyrics_provider(subs::Lrclib);
    }
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn year_of(date: &str) -> Option<u32> {
    date.get(..4)?.parse().ok()
}

/// Plain text from the bit of HTML some services put in summaries.
pub fn strip_html(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

// --- TVmaze ---------------------------------------------------------------

/// TV shows and their episodes; no key (https://www.tvmaze.com/api).
pub struct TvMaze;
const TVMAZE: &str = "https://api.tvmaze.com";

pub fn tvmaze_show(show: &Value) -> MetaCandidate {
    MetaCandidate {
        provider: "tvmaze".into(),
        id: show["id"]
            .as_u64()
            .map(|i| i.to_string())
            .unwrap_or_default(),
        title: s(&show["name"]),
        year: year_of(&s(&show["premiered"])),
        subtitle: [
            s(&show["network"]["name"]),
            s(&show["webChannel"]["name"]),
            s(&show["status"]),
        ]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(" · "),
        poster: show["image"]["medium"].as_str().map(str::to_string),
        score: 0.0,
    }
}

pub fn tvmaze_details(show: &Value) -> MetaDetails {
    let mut ids = std::collections::BTreeMap::new();
    for (k, key) in [("imdb", "imdb"), ("thetvdb", "tvdb")] {
        if let Some(v) = show["externals"][k]
            .as_str()
            .map(str::to_string)
            .or_else(|| show["externals"][k].as_u64().map(|n| n.to_string()))
        {
            ids.insert(key.to_string(), v);
        }
    }
    let episodes = show["_embedded"]["episodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            Some(EpisodeMeta {
                season: e["season"].as_u64()? as u32,
                number: e["number"].as_u64()? as u32,
                title: s(&e["name"]),
                overview: strip_html(&s(&e["summary"])),
                still: e["image"]["original"].as_str().map(str::to_string),
                aired: e["airdate"].as_str().map(str::to_string),
            })
        })
        .collect();
    let cast = show["_embedded"]["cast"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["person"]["name"].as_str().map(str::to_string))
        .take(12)
        .collect();
    MetaDetails {
        provider: "tvmaze".into(),
        id: show["id"]
            .as_u64()
            .map(|i| i.to_string())
            .unwrap_or_default(),
        title: s(&show["name"]),
        year: year_of(&s(&show["premiered"])),
        artist: None,
        overview: strip_html(&s(&show["summary"])),
        genres: show["genres"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|g| g.as_str().map(str::to_string))
            .collect(),
        poster: show["image"]["original"].as_str().map(str::to_string),
        backdrop: None,
        ids,
        people: cast,
        episodes,
        rating: show["rating"]["average"].as_f64().map(|r| r as f32),
        url: show["url"].as_str().map(str::to_string),
    }
}

impl MetadataProvider for TvMaze {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "tvmaze",
            name: "TVmaze",
            description: "TV shows, seasons and episodes with titles, summaries and stills.",
            kinds: vec!["show"],
            key: KeyNeed::None,
            key_help: "",
            homepage: "https://www.tvmaze.com/api",
            default_enabled: true,
        }
    }
    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        q: &'a MetaQuery,
    ) -> BoxFut<'a, Result<Vec<MetaCandidate>>> {
        Box::pin(async move {
            let v = ctx
                .json(
                    &format!("{TVMAZE}/search/shows?q={}", enc(&q.title)),
                    &[],
                    DAY,
                    Duration::from_millis(500),
                )
                .await?;
            Ok(v.as_array()
                .into_iter()
                .flatten()
                .map(|hit| {
                    let mut c = tvmaze_show(&hit["show"]);
                    c.score = hit["score"].as_f64().unwrap_or(0.0).min(1.0) as f32;
                    c
                })
                .collect())
        })
    }
    fn details<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        _kind: &'a str,
        id: &'a str,
    ) -> BoxFut<'a, Result<MetaDetails>> {
        Box::pin(async move {
            let v = ctx
                .json(
                    &format!("{TVMAZE}/shows/{}?embed[]=episodes&embed[]=cast", enc(id)),
                    &[],
                    MONTH / 4,
                    Duration::from_millis(500),
                )
                .await?;
            Ok(tvmaze_details(&v))
        })
    }
}

// --- Wikidata + Wikipedia ----------------------------------------------------

/// Films from Wikidata, with Wikipedia's summary and lead image; no key.
pub struct Wikidata;

/// Wikidata search results that are films (by their description).
pub fn wikidata_films(v: &Value) -> Vec<MetaCandidate> {
    v["search"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let desc = s(&r["description"]);
            let lower = desc.to_lowercase();
            if !(lower.contains("film") || lower.contains("movie"))
                || lower.contains("festival")
                || lower.contains("series")
            {
                return None;
            }
            let year = desc
                .split(|c: char| !c.is_ascii_digit())
                .find(|w| w.len() == 4)
                .and_then(|y| y.parse().ok());
            Some(MetaCandidate {
                provider: "wikidata".into(),
                id: s(&r["id"]),
                title: r["label"]
                    .as_str()
                    .or(r["match"]["text"].as_str())
                    .unwrap_or("")
                    .to_string(),
                year,
                subtitle: desc,
                poster: None,
                score: 0.0,
            })
        })
        .collect()
}

/// Wikidata search results that describe video games. The system supplied by
/// the media scanner helps disambiguate the result later through its ROM title.
pub fn wikidata_games(v: &Value) -> Vec<MetaCandidate> {
    v["search"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let desc = s(&r["description"]);
            let lower = desc.to_lowercase();
            if !(lower.contains("video game")
                || lower.contains("computer game")
                || lower.contains("arcade game"))
                || lower.contains("video game series")
                || lower.contains("game engine")
            {
                return None;
            }
            let year = desc
                .split(|c: char| !c.is_ascii_digit())
                .find(|w| w.len() == 4)
                .and_then(|y| y.parse().ok());
            Some(MetaCandidate {
                provider: "wikidata".into(),
                id: s(&r["id"]),
                title: r["label"]
                    .as_str()
                    .or(r["match"]["text"].as_str())
                    .unwrap_or("")
                    .to_string(),
                year,
                subtitle: desc,
                poster: None,
                score: 0.0,
            })
        })
        .collect()
}

impl MetadataProvider for Wikidata {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "wikidata",
            name: "Wikidata + Wikipedia",
            description: "Films and games: title, year, genres, summary and lead image from Wikidata and Wikipedia.",
            kinds: vec!["movie", "game"],
            key: KeyNeed::None,
            key_help: "",
            homepage: "https://www.wikidata.org",
            default_enabled: true,
        }
    }
    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        q: &'a MetaQuery,
    ) -> BoxFut<'a, Result<Vec<MetaCandidate>>> {
        Box::pin(async move {
            let url = format!(
                "https://www.wikidata.org/w/api.php?action=wbsearchentities&format=json&type=item&limit=15&language={}&uselang={}&search={}",
                enc(&ctx.language),
                enc(&ctx.language),
                enc(&q.title)
            );
            let v = ctx.json(&url, &[], DAY, Duration::from_millis(200)).await?;
            Ok(if q.kind == "game" {
                wikidata_games(&v)
            } else {
                wikidata_films(&v)
            })
        })
    }
    fn details<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        kind: &'a str,
        id: &'a str,
    ) -> BoxFut<'a, Result<MetaDetails>> {
        Box::pin(async move {
            if !id.starts_with('Q') || !id[1..].chars().all(|c| c.is_ascii_digit()) {
                return Err(Error::BadRequest("not a Wikidata id".into()));
            }
            let every = Duration::from_millis(200);
            let v = ctx
                .json(
                    &format!("https://www.wikidata.org/wiki/Special:EntityData/{id}.json"),
                    &[],
                    MONTH,
                    every,
                )
                .await?;
            let e = &v["entities"][id];
            let lang = ctx.language.as_str();
            let label = e["labels"][lang]["value"]
                .as_str()
                .or(e["labels"]["en"]["value"].as_str())
                .unwrap_or("")
                .to_string();
            let claim_ids = |p: &str| -> Vec<String> {
                e["claims"][p]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|c| {
                        c["mainsnak"]["datavalue"]["value"]["id"]
                            .as_str()
                            .map(str::to_string)
                    })
                    .collect()
            };
            let claim_str = |p: &str| {
                e["claims"][p][0]["mainsnak"]["datavalue"]["value"]
                    .as_str()
                    .map(str::to_string)
            };
            let year = e["claims"]["P577"][0]["mainsnak"]["datavalue"]["value"]["time"]
                .as_str()
                .and_then(|t| t.trim_start_matches('+').get(..4)?.parse().ok());
            let mut ids = std::collections::BTreeMap::new();
            ids.insert("wikidata".into(), id.to_string());
            if let Some(i) = claim_str("P345") {
                ids.insert("imdb".into(), i);
            }
            if let Some(i) = claim_str("P4947") {
                ids.insert("tmdb".into(), i);
            }
            // Names for genres and directors, in one request.
            let genres = claim_ids("P136");
            let directors = claim_ids("P57");
            let cast: Vec<String> = claim_ids("P161").into_iter().take(10).collect();
            let developers = if kind == "game" {
                claim_ids("P178")
            } else {
                vec![]
            };
            let publishers = if kind == "game" {
                claim_ids("P123")
            } else {
                vec![]
            };
            let wanted: Vec<String> = genres
                .iter()
                .chain(&directors)
                .chain(&cast)
                .chain(&developers)
                .chain(&publishers)
                .take(48)
                .cloned()
                .collect();
            let mut names = std::collections::HashMap::new();
            if !wanted.is_empty() {
                let url = format!(
                    "https://www.wikidata.org/w/api.php?action=wbgetentities&format=json&props=labels&languages={}|en&ids={}",
                    enc(lang),
                    wanted.join("|")
                );
                if let Ok(l) = ctx.json(&url, &[], MONTH, every).await {
                    for q in &wanted {
                        if let Some(n) = l["entities"][q]["labels"][lang]["value"]
                            .as_str()
                            .or(l["entities"][q]["labels"]["en"]["value"].as_str())
                        {
                            names.insert(q.clone(), n.to_string());
                        }
                    }
                }
            }
            let named = |list: &[String]| {
                list.iter()
                    .filter_map(|q| names.get(q).cloned())
                    .collect::<Vec<_>>()
            };
            let mut people: Vec<String> = named(&directors)
                .into_iter()
                .map(|d| format!("{d} (director)"))
                .collect();
            people.extend(named(&cast));
            people.extend(
                named(&developers)
                    .into_iter()
                    .map(|d| format!("{d} (developer)")),
            );
            people.extend(
                named(&publishers)
                    .into_iter()
                    .map(|d| format!("{d} (publisher)")),
            );
            // Wikipedia: the summary and the lead image (usually the poster).
            let site = format!("{lang}wiki");
            let article = e["sitelinks"][&site]["title"]
                .as_str()
                .or(e["sitelinks"]["enwiki"]["title"].as_str());
            let wiki_lang = if e["sitelinks"][&site]["title"].is_string() {
                lang
            } else {
                "en"
            };
            let (mut overview, mut poster, mut url) = (String::new(), None, None);
            if let Some(a) = article {
                let u = format!(
                    "https://{wiki_lang}.wikipedia.org/api/rest_v1/page/summary/{}",
                    enc(&a.replace(' ', "_"))
                );
                if let Ok(sum) = ctx.json(&u, &[], MONTH, every).await {
                    overview = s(&sum["extract"]);
                    poster = sum["originalimage"]["source"]
                        .as_str()
                        .or(sum["thumbnail"]["source"].as_str())
                        .map(str::to_string);
                    url = sum["content_urls"]["desktop"]["page"]
                        .as_str()
                        .map(str::to_string);
                }
            }
            Ok(MetaDetails {
                provider: "wikidata".into(),
                id: id.to_string(),
                title: label,
                year,
                artist: None,
                overview,
                genres: named(&genres)
                    .into_iter()
                    .map(|g| g.trim_end_matches(" film").to_string())
                    .take(4)
                    .collect(),
                poster,
                backdrop: None,
                ids,
                people,
                episodes: vec![],
                rating: None,
                url,
            })
        })
    }
}

// --- MusicBrainz + Cover Art Archive -----------------------------------------

/// Albums (release groups) and artists; covers from the Cover Art Archive.
/// No key; at most one request a second, as MusicBrainz asks.
pub struct MusicBrainz;
const MB: &str = "https://musicbrainz.org/ws/2";
const MB_EVERY: Duration = Duration::from_millis(1100);

fn lucene(s: &str) -> String {
    s.chars()
        .map(|c| {
            if "+-&|!(){}[]^\"~*?:\\/".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
}

pub fn mb_release_groups(v: &Value) -> Vec<MetaCandidate> {
    v["release-groups"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let artist = s(&r["artist-credit"][0]["name"]);
            let id = s(&r["id"]);
            MetaCandidate {
                provider: "musicbrainz".into(),
                title: s(&r["title"]),
                year: year_of(&s(&r["first-release-date"])),
                subtitle: [artist, s(&r["primary-type"])]
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · "),
                poster: Some(format!(
                    "https://coverartarchive.org/release-group/{id}/front-250"
                )),
                score: r["score"].as_f64().unwrap_or(0.0) as f32 / 100.0,
                id: format!("release-group/{id}"),
            }
        })
        .collect()
}

/// Songs (recordings): title, artist, year and a cover from the first
/// release's release-group. Measurement subsets score low: leave them to
/// the normal title matching afterwards.
pub fn mb_recordings(v: &Value) -> Vec<MetaCandidate> {
    v["recordings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let id = s(&r["id"]);
            if id.is_empty() {
                return None;
            }
            let artist = s(&r["artist-credit"][0]["name"]);
            let release = &r["releases"][0];
            // Search results nest the group singularly (`release-group`).
            let group = s(&release["release-group"]["id"]);
            let title = s(&r["title"]);
            if title.is_empty() {
                return None;
            }
            Some(MetaCandidate {
                provider: "musicbrainz".into(),
                title,
                year: year_of(&s(&release["date"]))
                    .or_else(|| year_of(&s(&r["first-release-date"]))),
                subtitle: artist,
                poster: (!group.is_empty()).then(|| {
                    format!("https://coverartarchive.org/release-group/{group}/front-250")
                }),
                score: r["score"].as_f64().unwrap_or(0.0) as f32 / 100.0,
                id: format!("recording/{id}"),
            })
        })
        .collect()
}

impl MetadataProvider for MusicBrainz {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "musicbrainz",
            name: "MusicBrainz + Cover Art Archive",
            description: "Albums, artists and songs: release year, genres, and album covers.",
            kinds: vec!["album", "artist", "track"],
            key: KeyNeed::None,
            key_help: "",
            homepage: "https://musicbrainz.org",
            default_enabled: true,
        }
    }
    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        q: &'a MetaQuery,
    ) -> BoxFut<'a, Result<Vec<MetaCandidate>>> {
        Box::pin(async move {
            if q.kind == "artist" {
                let url = format!(
                    "{MB}/artist/?fmt=json&limit=10&query={}",
                    enc(&format!("artist:\"{}\"", lucene(&q.title)))
                );
                let v = ctx.json(&url, &[], DAY, MB_EVERY).await?;
                return Ok(v["artists"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|a| MetaCandidate {
                        provider: "musicbrainz".into(),
                        id: format!("artist/{}", s(&a["id"])),
                        title: s(&a["name"]),
                        year: year_of(&s(&a["life-span"]["begin"])),
                        subtitle: [s(&a["disambiguation"]), s(&a["country"])]
                            .into_iter()
                            .filter(|x| !x.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · "),
                        poster: None,
                        score: a["score"].as_f64().unwrap_or(0.0) as f32 / 100.0,
                    })
                    .collect());
            }
            if q.kind == "track" {
                // A loose recording search by title only: artist phrases are
                // brittle in MusicBrainz (the credited name often drops the
                // "The"), so the artist only ranks candidates afterwards.
                let v = ctx
                    .json(
                        &format!(
                            "{MB}/recording/?fmt=json&limit=10&query={}",
                            enc(&format!("recording:\"{}\"", lucene(&q.title)))
                        ),
                        &[],
                        DAY,
                        MB_EVERY,
                    )
                    .await?;
                return Ok(mb_recordings(&v));
            }
            let mut query = format!("releasegroup:\"{}\"", lucene(&q.title));
            if let Some(a) = q
                .artist
                .as_deref()
                .filter(|a| !a.is_empty() && !a.starts_with("Unknown"))
            {
                query.push_str(&format!(" AND artist:\"{}\"", lucene(a)));
            }
            let v = ctx
                .json(
                    &format!(
                        "{MB}/release-group/?fmt=json&limit=10&query={}",
                        enc(&query)
                    ),
                    &[],
                    DAY,
                    MB_EVERY,
                )
                .await?;
            Ok(mb_release_groups(&v))
        })
    }
    fn details<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        _kind: &'a str,
        id: &'a str,
    ) -> BoxFut<'a, Result<MetaDetails>> {
        Box::pin(async move {
            let (what, mbid) = id
                .split_once('/')
                .ok_or_else(|| Error::BadRequest("bad MusicBrainz id".into()))?;
            if !matches!(what, "release-group" | "artist" | "recording")
                || !mbid.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
            {
                return Err(Error::BadRequest("bad MusicBrainz id".into()));
            }
            let inc = match what {
                "artist" => "genres+url-rels",
                "recording" => "genres+artist-credits+releases",
                _ => "genres+artist-credits",
            };
            let v = ctx
                .json(
                    &format!("{MB}/{what}/{mbid}?fmt=json&inc={inc}"),
                    &[],
                    MONTH,
                    MB_EVERY,
                )
                .await?;
            let genres = v["genres"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|g| g["name"].as_str().map(str::to_string))
                .take(5)
                .collect();
            let mut ids = std::collections::BTreeMap::new();
            ids.insert("musicbrainz".into(), mbid.to_string());
            // A song's cover: its release lookups do not embed the group, so
            // the Cover Art Archive asks for the release itself.
            let first_release = s(&v["releases"][0]["id"]);
            let poster = match what {
                "release-group" => {
                    format!("https://coverartarchive.org/release-group/{mbid}/front-500")
                }
                "recording" if !first_release.is_empty() => {
                    format!("https://coverartarchive.org/release/{first_release}/front-500")
                }
                _ => String::new(),
            };
            Ok(MetaDetails {
                provider: "musicbrainz".into(),
                id: id.to_string(),
                title: v["title"]
                    .as_str()
                    .or(v["name"].as_str())
                    .unwrap_or("")
                    .to_string(),
                year: year_of(&s(&v["first-release-date"]))
                    .or_else(|| year_of(&s(&v["life-span"]["begin"])))
                    .or_else(|| year_of(&s(&v["releases"][0]["date"]))),
                artist: (what != "artist")
                    .then(|| s(&v["artist-credit"][0]["name"]))
                    .filter(|a| !a.is_empty()),
                overview: s(&v["disambiguation"]),
                genres,
                poster: (!poster.is_empty()).then_some(poster),
                backdrop: None,
                ids,
                people: v["artist-credit"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|a| a["name"].as_str().map(str::to_string))
                    .collect(),
                episodes: vec![],
                rating: None,
                url: Some(format!("https://musicbrainz.org/{what}/{mbid}")),
            })
        })
    }
}

// --- YouTube (via yt-dlp) ----------------------------------------------------
/// A metadata source for music that lives on YouTube: lo-fi mixes, long
/// collections, channels. Searches YouTube for the album/artist name and
/// returns the video's title and channel. Needs yt-dlp on the server.
pub struct YouTube;

fn ytdlp_bin() -> Option<std::path::PathBuf> {
    std::env::var_os("PATH")?
        .to_str()?
        .split(':')
        .map(|d| std::path::Path::new(d).join("yt-dlp"))
        .find(|p| p.is_file())
}

fn youtube_id(s: &str) -> Option<String> {
    // Find a bracketed 11-char id.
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

fn ytdlp_one(bin: &std::path::Path, url: &str, auth: &[String]) -> Option<MetaCandidate> {
    let out = std::process::Command::new(bin)
        .args([
            "--dump-json",
            "--no-playlist",
            "--no-warnings",
            "--ignore-config",
        ])
        .args(auth)
        .arg(url)
        .output()
        .ok()?;
    let v: Value = serde_json::from_str(&String::from_utf8_lossy(&out.stdout)).ok()?;
    let title = s(&v["title"]);
    if title.is_empty() {
        return None;
    }
    let channel = v["channel"]
        .as_str()
        .or(v["uploader"].as_str())
        .unwrap_or("")
        .to_string();
    let id = v["webpage_url"]
        .as_str()
        .or(v["url"].as_str())
        .unwrap_or(url)
        .to_string();
    Some(MetaCandidate {
        provider: "youtube".into(),
        id,
        title,
        year: None,
        subtitle: channel,
        poster: v["thumbnail"].as_str().map(str::to_string),
        score: 1.0,
    })
}

impl MetadataProvider for YouTube {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "youtube",
            name: "YouTube (yt-dlp)",
            description: "Music that only exists on YouTube: lo-fi mixes, long collections, channels, individual songs. Films and shows use the film/TV databases instead.",
            kinds: vec!["album", "artist", "track"],
            key: KeyNeed::None,
            key_help: "",
            homepage: "https://www.youtube.com",
            default_enabled: true,
        }
    }
    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        q: &'a MetaQuery,
    ) -> BoxFut<'a, Result<Vec<MetaCandidate>>> {
        Box::pin(async move {
            let Some(bin) = ytdlp_bin() else {
                return Ok(vec![]);
            };
            let auth = ctx.ytdlp.args();
            let mut cands = Vec::new();
            // A YouTube id in brackets, e.g. "lo-fi mix [1dld8oPuQWw]".
            if let Some(id) = youtube_id(&q.title) {
                let url = format!("https://www.youtube.com/watch?v={id}");
                if let Some(c) = ytdlp_one(&bin, &url, &auth) {
                    cands.push(c);
                }
                return Ok(cands);
            }
            if q.title.starts_with("http://") || q.title.starts_with("https://") {
                if let Some(c) = ytdlp_one(&bin, &q.title, &auth) {
                    cands.push(c);
                }
                return Ok(cands);
            }
            let query = if q.kind == "artist" {
                q.title.clone()
            } else {
                format!("{} {}", q.title, q.artist.clone().unwrap_or_default())
            };
            let out = std::process::Command::new(&bin)
                .args([
                    "--flat-playlist",
                    "--dump-json",
                    "--no-warnings",
                    "--ignore-config",
                ])
                .args(&auth)
                .arg(format!("ytsearch8:{query}"))
                .output();
            let Ok(out) = out else {
                return Ok(cands);
            };
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let Ok(v) = serde_json::from_str::<Value>(line) else {
                    continue;
                };
                let title = s(&v["title"]);
                if title.is_empty() {
                    continue;
                }
                let channel = v["channel"]
                    .as_str()
                    .or(v["uploader"].as_str())
                    .unwrap_or("")
                    .to_string();
                cands.push(MetaCandidate {
                    provider: "youtube".into(),
                    id: v["webpage_url"]
                        .as_str()
                        .or(v["url"].as_str())
                        .unwrap_or(&title)
                        .to_string(),
                    title,
                    year: None,
                    subtitle: channel,
                    poster: v["thumbnail"].as_str().map(str::to_string),
                    score: 0.0,
                });
            }
            Ok(cands)
        })
    }
    fn details<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        _kind: &'a str,
        id: &'a str,
    ) -> BoxFut<'a, Result<MetaDetails>> {
        Box::pin(async move {
            let mut d = MetaDetails {
                provider: "youtube".into(),
                id: id.to_string(),
                title: id.to_string(),
                ..Default::default()
            };
            if let Some(bin) = ytdlp_bin()
                && let Some(c) = ytdlp_one(&bin, id, &ctx.ytdlp.args())
            {
                d.title = c.title;
                d.poster = c.poster;
                if !c.subtitle.is_empty() {
                    d.people = vec![c.subtitle.clone()];
                    d.artist = Some(c.subtitle);
                }
            }
            Ok(d)
        })
    }
}

// --- IMDb (suggestion API) ---------------------------------------------------

/// Movies and shows from IMDb's own search index — the endpoint imdb.com's
/// search box uses (`v3.sg.media-imdb.com/suggestion`). Title, year, poster
/// and credits; no key. An id is `tt…`; details come from the id lookup, plus
/// Wikipedia for the plot summary IMDb's suggestion endpoint does not carry.
pub struct Imdb;

/// What an entry says it is ("feature", "TV series", `qid: "tvMovie"`…)
/// fits the wanted kind? Games and podcasts are someone else's problem.
fn imdb_fits(kind: &str, e: &Value) -> bool {
    let qid = s(&e["qid"]).to_lowercase();
    let q = s(&e["q"]).to_lowercase();
    let series = qid.contains("series") || q.contains("series") || q.contains("mini-series");
    let film = qid.starts_with("movie")
        || matches!(qid.as_str(), "video" | "short" | "tvshort" | "tvspecial")
        || q.contains("film")
        || q.contains("feature")
        || q.contains("movie")
        || q.contains("video movie")
        || q.contains("short film");
    match kind {
        "movie" => film && !series,
        "show" => series,
        _ => false,
    }
}

fn imdb_candidate(e: &Value) -> MetaCandidate {
    MetaCandidate {
        provider: "imdb".into(),
        id: s(&e["id"]),
        title: s(&e["l"]),
        year: e["y"].as_u64().map(|y| y as u32),
        subtitle: [s(&e["q"]), s(&e["yr"])]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
        poster: e["i"]["imageUrl"].as_str().map(str::to_string),
        score: 0.0,
    }
}

impl MetadataProvider for Imdb {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "imdb",
            name: "IMDb",
            description: "Movies and shows matched by IMDb's exact search index: titles, years, posters and credits. No key.",
            kinds: vec!["movie", "show"],
            key: KeyNeed::None,
            key_help: "",
            homepage: "https://www.imdb.com",
            default_enabled: true,
        }
    }
    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        q: &'a MetaQuery,
    ) -> BoxFut<'a, Result<Vec<MetaCandidate>>> {
        Box::pin(async move {
            let v = ctx
                .json(
                    &format!(
                        "https://v3.sg.media-imdb.com/suggestion/x/{}.json",
                        enc(&q.title)
                    ),
                    &[],
                    DAY,
                    Duration::from_millis(500),
                )
                .await?;
            Ok(v["d"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|e| s(&e["id"]).starts_with("tt"))
                .filter(|e| imdb_fits(&q.kind, e))
                .map(imdb_candidate)
                .collect())
        })
    }
    fn details<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        kind: &'a str,
        id: &'a str,
    ) -> BoxFut<'a, Result<MetaDetails>> {
        Box::pin(async move {
            let every = Duration::from_millis(500);
            // The second letter of a `tt…` id is the endpoint's folder.
            let folder = id.get(1..2).unwrap_or("t");
            let v = ctx
                .json(
                    &format!("https://v2.sg.media-imdb.com/suggestion/{folder}/{id}.json"),
                    &[],
                    MONTH,
                    every,
                )
                .await?;
            let e = v["d"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|e| s(&e["id"]) == id)
                .ok_or(Error::BadRequest("not an IMDb title id".into()))?;
            let title = s(&e["l"]);
            let year = e["y"].as_u64().map(|y| y as u32);
            // "Terry Gilliam (dir.), Jonathan Pryce, Michael Palin".
            let people: Vec<String> = s(&e["s"])
                .split(", ")
                .map(|p| p.replace("(dir.)", "(director)"))
                .filter(|p| !p.is_empty())
                .take(12)
                .collect();
            let mut ids = std::collections::BTreeMap::new();
            ids.insert("imdb".into(), id.to_string());
            let mut poster = e["i"]["imageUrl"].as_str().map(str::to_string);
            // The plot summary lives on Wikipedia, not in the suggestion
            // endpoint: films are usually "{Title} ({Year} film)" there.
            let (mut overview, mut url) = (String::new(), None);
            if kind == "movie" {
                let tries: Vec<String> = match year {
                    Some(y) => vec![format!("{title} ({y} film)"), format!("{title} (film)")],
                    None => vec![format!("{title} (film)")],
                };
                for article in tries {
                    let u = format!(
                        "https://en.wikipedia.org/api/rest_v1/page/summary/{}",
                        enc(&article.replace(' ', "_"))
                    );
                    if let Ok(sum) = ctx.json(&u, &[], MONTH, every).await {
                        // Disambiguation pages and redirects are not a match.
                        if sum["type"].as_str() == Some("standard") {
                            overview = s(&sum["extract"]);
                            if poster.is_none() {
                                poster = sum["originalimage"]["source"]
                                    .as_str()
                                    .or(sum["thumbnail"]["source"].as_str())
                                    .map(str::to_string);
                            }
                            url = sum["content_urls"]["desktop"]["page"]
                                .as_str()
                                .map(str::to_string);
                            break;
                        }
                    }
                }
            }
            Ok(MetaDetails {
                provider: "imdb".into(),
                id: id.to_string(),
                title,
                year,
                artist: None,
                overview,
                genres: vec![],
                poster,
                backdrop: None,
                ids,
                people,
                episodes: vec![],
                rating: None,
                url: url.or_else(|| Some(format!("https://www.imdb.com/title/{id}/"))),
            })
        })
    }
}

// --- libretro-thumbnails ----------------------------------------------------

/// Box art, title screens and screenshots for games, from the
/// libretro-thumbnails set RetroArch uses; matched by name within a system.
pub struct Libretro;

/// A system folder or short name → libretro's system name.
pub fn libretro_system(name: &str) -> Option<&'static str> {
    let n = name.to_lowercase().replace(['-', '_', ' ', '.'], "");
    Some(match n.as_str() {
        "nes"
        | "famicom"
        | "nintendoentertainmentsystem"
        | "nintendonintendoentertainmentsystem" => "Nintendo - Nintendo Entertainment System",
        "snes"
        | "superfamicom"
        | "supernintendo"
        | "supernintendoentertainmentsystem"
        | "nintendosupernintendoentertainmentsystem" => {
            "Nintendo - Super Nintendo Entertainment System"
        }
        "n64" | "nintendo64" | "nintendonintendo64" => "Nintendo - Nintendo 64",
        "gb" | "gameboy" | "nintendogameboy" => "Nintendo - Game Boy",
        "gbc" | "gameboycolor" | "nintendogameboycolor" => "Nintendo - Game Boy Color",
        "gba" | "gameboyadvance" | "nintendogameboyadvance" => "Nintendo - Game Boy Advance",
        "nds" | "ds" | "nintendods" => "Nintendo - Nintendo DS",
        "megadrive"
        | "genesis"
        | "segagenesis"
        | "segamegadrive"
        | "segamegadrivegenesis"
        | "md" => "Sega - Mega Drive - Genesis",
        "mastersystem" | "sms" | "segamastersystem" | "segamastersystemmarkiii" => {
            "Sega - Master System - Mark III"
        }
        "gamegear" | "gg" | "segagamegear" => "Sega - Game Gear",
        "saturn" | "segasaturn" => "Sega - Saturn",
        "dreamcast" | "dc" | "segadreamcast" => "Sega - Dreamcast",
        "psx" | "ps1" | "playstation" | "sonyplaystation" => "Sony - PlayStation",
        "psp" | "sonyplaystationportable" => "Sony - PlayStation Portable",
        "pcengine"
        | "turbografx16"
        | "tg16"
        | "necpcenginetrubografx16"
        | "necpcengineturbografx16" => "NEC - PC Engine - TurboGrafx 16",
        "neogeo" | "snkneogeo" => "SNK - Neo Geo",
        "atari2600" | "2600" => "Atari - 2600",
        "lynx" | "atarilynx" => "Atari - Lynx",
        "arcade" | "mame" | "fbneo" | "finalburnneo" => "FBNeo - Arcade Games",
        "wonderswan" | "ws" => "Bandai - WonderSwan",
        "virtualboy" | "vb" => "Nintendo - Virtual Boy",
        _ => return None,
    })
}

/// Names in a libretro-thumbnails directory listing (`<a href="X.png">`).
pub fn listing_names(html: &str) -> Vec<String> {
    html.split("href=\"")
        .skip(1)
        .filter_map(|r| r.split('"').next())
        .filter(|h| h.ends_with(".png"))
        .map(|h| percent_decode(h.trim_end_matches(".png")))
        .collect()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A game name without No-Intro tags: `Super Metroid (Japan, USA) (En,Ja)` → `super metroid`.
pub fn game_key(name: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in name.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.to_lowercase()
        .replace(['_', '.'], " ")
        .replace(" - ", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_start_matches("the ")
        .to_string()
}

fn thumbs_url(system: &str, dir: &str, name: &str) -> String {
    // libretro replaces &*/:`<>?\| with _ in file names.
    let file: String = name
        .chars()
        .map(|c| if "&*/:`<>?\\|".contains(c) { '_' } else { c })
        .collect();
    format!(
        "https://thumbnails.libretro.com/{}/{dir}/{}.png",
        enc(system),
        enc(&file)
    )
}

impl MetadataProvider for Libretro {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "libretro",
            name: "libretro-thumbnails",
            description: "Game box art, title screens and screenshots (the set RetroArch uses), by system.",
            kinds: vec!["game"],
            key: KeyNeed::None,
            key_help: "",
            homepage: "https://github.com/libretro-thumbnails/libretro-thumbnails",
            default_enabled: true,
        }
    }
    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        q: &'a MetaQuery,
    ) -> BoxFut<'a, Result<Vec<MetaCandidate>>> {
        Box::pin(async move {
            // A short name (`snes`) or libretro's own (`Nintendo - …`).
            let Some(given) = q.system.as_deref() else {
                return Ok(vec![]);
            };
            let system = libretro_system(given)
                .map(str::to_string)
                .unwrap_or_else(|| given.to_string());
            if !system.contains(" - ") {
                return Ok(vec![]);
            }
            let index = ctx
                .text(
                    &format!(
                        "https://thumbnails.libretro.com/{}/Named_Boxarts/",
                        enc(&system)
                    ),
                    MONTH,
                    Duration::from_millis(300),
                )
                .await?;
            let want = game_key(&q.title);
            let mut hits: Vec<(f32, String)> = listing_names(&index)
                .into_iter()
                .filter_map(|n| {
                    let k = game_key(&n);
                    let score = if k == want {
                        1.0
                    } else if k.starts_with(&want) || want.starts_with(&k) {
                        0.8
                    } else if k.contains(&want) {
                        0.6
                    } else {
                        return None;
                    };
                    Some((score, n))
                })
                .collect();
            hits.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.len().cmp(&b.1.len())));
            Ok(hits
                .into_iter()
                .take(12)
                .map(|(score, n)| MetaCandidate {
                    provider: "libretro".into(),
                    poster: Some(thumbs_url(&system, "Named_Boxarts", &n)),
                    id: format!("{system}/{n}"),
                    subtitle: system.clone(),
                    title: n,
                    year: None,
                    score,
                })
                .collect())
        })
    }
    fn details<'a>(
        &'a self,
        _ctx: &'a ServiceCtx,
        _kind: &'a str,
        id: &'a str,
    ) -> BoxFut<'a, Result<MetaDetails>> {
        Box::pin(async move {
            let (system, name) = id
                .split_once('/')
                .ok_or_else(|| Error::BadRequest("bad libretro id".into()))?;
            Ok(MetaDetails {
                provider: "libretro".into(),
                id: id.to_string(),
                title: name.split(" (").next().unwrap_or(name).to_string(),
                year: None,
                poster: Some(thumbs_url(system, "Named_Boxarts", name)),
                backdrop: Some(thumbs_url(system, "Named_Snaps", name)),
                genres: vec![system.split(" - ").last().unwrap_or(system).to_string()],
                ..Default::default()
            })
        })
    }
}

// --- TMDB --------------------------------------------------------------------

/// The Movie Database: films and TV with posters and backdrops. Needs a
/// free API key (a "v3 key" or a "read access token").
pub struct Tmdb;
const TMDB: &str = "https://api.themoviedb.org/3";
const IMG: &str = "https://image.tmdb.org/t/p";

fn tmdb_auth(ctx: &ServiceCtx) -> Result<(String, Vec<(&'static str, String)>)> {
    let key = ctx
        .key
        .clone()
        .filter(|k| !k.trim().is_empty())
        .ok_or_else(|| Error::BadRequest("TMDB needs an API key (Settings → Sources)".into()))?;
    let key = key.trim().to_string();
    // A read access token (JWT) goes in a header; a v3 key in the URL.
    if key.starts_with("eyJ") {
        Ok((
            String::new(),
            vec![("authorization", format!("Bearer {key}"))],
        ))
    } else {
        Ok((format!("&api_key={}", enc(&key)), vec![]))
    }
}

pub fn tmdb_details(kind: &str, v: &Value) -> MetaDetails {
    let tv = kind == "show";
    let mut ids = std::collections::BTreeMap::new();
    ids.insert(
        "tmdb".into(),
        v["id"].as_u64().map(|i| i.to_string()).unwrap_or_default(),
    );
    if let Some(i) = v["external_ids"]["imdb_id"]
        .as_str()
        .or(v["imdb_id"].as_str())
    {
        ids.insert("imdb".into(), i.to_string());
    }
    if let Some(i) = v["external_ids"]["tvdb_id"].as_u64() {
        ids.insert("tvdb".into(), i.to_string());
    }
    let mut people: Vec<String> = v["credits"]["crew"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["job"] == "Director")
        .filter_map(|c| c["name"].as_str().map(|n| format!("{n} (director)")))
        .collect();
    people.extend(
        v["credits"]["cast"]
            .as_array()
            .into_iter()
            .flatten()
            .take(10)
            .filter_map(|c| c["name"].as_str().map(str::to_string)),
    );
    let date = if tv {
        s(&v["first_air_date"])
    } else {
        s(&v["release_date"])
    };
    MetaDetails {
        provider: "tmdb".into(),
        id: format!(
            "{}/{}",
            if tv { "tv" } else { "movie" },
            v["id"].as_u64().unwrap_or(0)
        ),
        title: if tv { s(&v["name"]) } else { s(&v["title"]) },
        year: year_of(&date),
        artist: None,
        overview: s(&v["overview"]),
        genres: v["genres"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|g| g["name"].as_str().map(str::to_string))
            .collect(),
        poster: v["poster_path"].as_str().map(|p| format!("{IMG}/w500{p}")),
        backdrop: v["backdrop_path"]
            .as_str()
            .map(|p| format!("{IMG}/w1280{p}")),
        ids,
        people,
        episodes: vec![],
        rating: v["vote_average"].as_f64().map(|r| r as f32),
        url: Some(format!(
            "https://www.themoviedb.org/{}/{}",
            if tv { "tv" } else { "movie" },
            v["id"].as_u64().unwrap_or(0)
        )),
    }
}

impl MetadataProvider for Tmdb {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "tmdb",
            name: "TMDB",
            description: "The Movie Database: films and TV, with posters, backdrops, cast and episode details.",
            kinds: vec!["movie", "show"],
            key: KeyNeed::Required,
            key_help: "Free: create an account at themoviedb.org, then Settings → API, and paste the API key or the read access token.",
            homepage: "https://www.themoviedb.org",
            default_enabled: true,
        }
    }
    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        q: &'a MetaQuery,
    ) -> BoxFut<'a, Result<Vec<MetaCandidate>>> {
        Box::pin(async move {
            let (param, headers) = tmdb_auth(ctx)?;
            let tv = q.kind == "show";
            let mut url = format!(
                "{TMDB}/search/{}?query={}&language={}{param}",
                if tv { "tv" } else { "movie" },
                enc(&q.title),
                enc(&ctx.language)
            );
            if let Some(y) = q.year {
                url.push_str(&format!(
                    "&{}={y}",
                    if tv { "first_air_date_year" } else { "year" }
                ));
            }
            let h: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let v = ctx.json(&url, &h, DAY, Duration::from_millis(50)).await?;
            Ok(v["results"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|r| MetaCandidate {
                    provider: "tmdb".into(),
                    id: format!(
                        "{}/{}",
                        if tv { "tv" } else { "movie" },
                        r["id"].as_u64().unwrap_or(0)
                    ),
                    title: if tv { s(&r["name"]) } else { s(&r["title"]) },
                    year: year_of(&if tv {
                        s(&r["first_air_date"])
                    } else {
                        s(&r["release_date"])
                    }),
                    subtitle: s(&r["original_title"]).to_string(),
                    poster: r["poster_path"].as_str().map(|p| format!("{IMG}/w185{p}")),
                    score: 0.0,
                })
                .collect())
        })
    }
    fn details<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        kind: &'a str,
        id: &'a str,
    ) -> BoxFut<'a, Result<MetaDetails>> {
        Box::pin(async move {
            let (param, headers) = tmdb_auth(ctx)?;
            let (what, n) = id
                .split_once('/')
                .ok_or_else(|| Error::BadRequest("bad TMDB id".into()))?;
            if !matches!(what, "movie" | "tv") || !n.chars().all(|c| c.is_ascii_digit()) {
                return Err(Error::BadRequest("bad TMDB id".into()));
            }
            let h: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let url = format!(
                "{TMDB}/{what}/{n}?append_to_response=credits,external_ids&language={}{param}",
                enc(&ctx.language)
            );
            let v = ctx
                .json(&url, &h, MONTH / 4, Duration::from_millis(50))
                .await?;
            let mut d = tmdb_details(if what == "tv" { "show" } else { kind }, &v);
            if what == "tv" {
                let seasons = v["number_of_seasons"].as_u64().unwrap_or(0).min(40);
                for season in 0..=seasons {
                    let url = format!(
                        "{TMDB}/tv/{n}/season/{season}?language={}{param}",
                        enc(&ctx.language)
                    );
                    let Ok(sv) = ctx
                        .json(&url, &h, MONTH / 4, Duration::from_millis(50))
                        .await
                    else {
                        continue;
                    };
                    for e in sv["episodes"].as_array().into_iter().flatten() {
                        d.episodes.push(EpisodeMeta {
                            season: season as u32,
                            number: e["episode_number"].as_u64().unwrap_or(0) as u32,
                            title: s(&e["name"]),
                            overview: s(&e["overview"]),
                            still: e["still_path"].as_str().map(|p| format!("{IMG}/w780{p}")),
                            aired: e["air_date"].as_str().map(str::to_string),
                        });
                    }
                }
            }
            Ok(d)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tvmaze() {
        let show = json!({ "id": 526, "name": "The Office", "premiered": "2005-03-24", "status": "Ended",
            "network": { "name": "NBC" }, "genres": ["Comedy"], "summary": "<p>A <b>mockumentary</b>.</p>",
            "image": { "medium": "m.jpg", "original": "o.jpg" }, "externals": { "imdb": "tt0386676", "thetvdb": 73244 },
            "_embedded": { "episodes": [{ "season": 1, "number": 1, "name": "Pilot", "summary": "<p>Hi</p>", "airdate": "2005-03-24", "image": null }],
                           "cast": [{ "person": { "name": "Steve Carell" } }] } });
        let c = tvmaze_show(&show);
        assert_eq!(
            (c.id.as_str(), c.title.as_str(), c.year, c.subtitle.as_str()),
            ("526", "The Office", Some(2005), "NBC · Ended")
        );
        let d = tvmaze_details(&show);
        assert_eq!(d.overview, "A mockumentary.");
        assert_eq!(d.ids["imdb"], "tt0386676");
        assert_eq!(d.ids["tvdb"], "73244");
        assert_eq!(d.episodes[0].title, "Pilot");
        assert_eq!(d.people, ["Steve Carell"]);
    }

    #[test]
    fn wikidata_keeps_films() {
        let v = json!({ "search": [
            { "id": "Q184843", "label": "Blade Runner", "description": "1982 film directed by Ridley Scott" },
            { "id": "Q1", "label": "Blade Runner", "description": "video game" },
            { "id": "Q2", "label": "Blade Runner", "description": "television series" } ] });
        let c = wikidata_films(&v);
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].id.as_str(), c[0].year), ("Q184843", Some(1982)));
    }

    #[test]
    fn musicbrainz() {
        let v = json!({ "release-groups": [{ "id": "b1392450-e666-3926-a536-22c65f834433", "title": "OK Computer", "score": 100,
            "first-release-date": "1997-05-21", "primary-type": "Album", "artist-credit": [{ "name": "Radiohead" }] }] });
        let c = mb_release_groups(&v);
        assert_eq!(
            (
                c[0].title.as_str(),
                c[0].year,
                c[0].subtitle.as_str(),
                c[0].score
            ),
            ("OK Computer", Some(1997), "Radiohead · Album", 1.0)
        );
        assert!(
            c[0].poster
                .as_deref()
                .unwrap()
                .starts_with("https://coverartarchive.org/release-group/b139")
        );
    }

    #[test]
    fn libretro_names() {
        assert_eq!(
            libretro_system("SNES"),
            Some("Nintendo - Super Nintendo Entertainment System")
        );
        assert_eq!(
            libretro_system("Mega Drive"),
            Some("Sega - Mega Drive - Genesis")
        );
        assert_eq!(
            game_key("Super Metroid (Japan, USA) (En,Ja)"),
            "super metroid"
        );
        assert_eq!(
            game_key("The Legend of Zelda - A Link to the Past (USA)"),
            "legend of zelda a link to the past"
        );
        let names = listing_names(
            r#"<a href="../">..</a><a href="Super%20Metroid%20(Japan%2C%20USA)%20(En%2CJa).png">x</a>"#,
        );
        assert_eq!(names, ["Super Metroid (Japan, USA) (En,Ja)"]);
        assert!(
            thumbs_url(
                "Nintendo - Super Nintendo Entertainment System",
                "Named_Boxarts",
                "A&B"
            )
            .ends_with("/Named_Boxarts/A_B.png")
        );
    }

    #[test]
    fn tmdb() {
        let v = json!({ "id": 78, "title": "Blade Runner", "release_date": "1982-06-25", "overview": "Rain.", "poster_path": "/p.jpg",
            "backdrop_path": "/b.jpg", "genres": [{ "name": "Science Fiction" }], "imdb_id": "tt0083658", "vote_average": 7.9,
            "credits": { "crew": [{ "job": "Director", "name": "Ridley Scott" }], "cast": [{ "name": "Harrison Ford" }] } });
        let d = tmdb_details("movie", &v);
        assert_eq!(
            (d.id.as_str(), d.year, d.poster.as_deref()),
            (
                "movie/78",
                Some(1982),
                Some("https://image.tmdb.org/t/p/w500/p.jpg")
            )
        );
        assert_eq!(d.people, ["Ridley Scott (director)", "Harrison Ford"]);
        assert_eq!(d.ids["imdb"], "tt0083658");
    }

    #[test]
    fn html_summaries() {
        assert_eq!(strip_html("<p>A &amp; B</p>"), "A & B");
    }
}
