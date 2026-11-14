//! Subtitles (OpenSubtitles, SubDL) and lyrics (LRCLIB) for the media
//! player (doc 19 "Subtitles and lyrics").
//!
//! LRCLIB needs nothing. Both subtitle databases need a free key: no
//! keyless subtitle service is reachable today (Podnapisi's API no longer
//! answers), so subtitles from the file itself, sidecar files and yt-dlp
//! clips still work without one.

use std::time::Duration;

use serde_json::{Value, json};
use stilla_plugin_api::services::{
    BoxFut, KeyNeed, Lyrics, LyricsProvider, LyricsQuery, ServiceCtx, ServiceInfo, SubCandidate,
    SubQuery, SubtitleProvider, enc, net, unzip_first,
};
use stilla_plugin_api::{Error, Result};

const HOUR: Duration = Duration::from_secs(3600);
const SUB_EXTS: &[&str] = &["srt", "vtt", "ass", "ssa", "sub"];

async fn bytes(ctx: &ServiceCtx, url: &str, headers: &[(&str, &str)]) -> Result<Vec<u8>> {
    let mut req = ctx.http.get(url);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let res = req.send().await.map_err(net)?;
    if !res.status().is_success() {
        return Err(Error::Io(std::io::Error::other(format!(
            "download answered {}",
            res.status()
        ))));
    }
    Ok(res.bytes().await.map_err(net)?.to_vec())
}

fn key(ctx: &ServiceCtx) -> Result<&str> {
    ctx.key
        .as_deref()
        .ok_or_else(|| Error::BadRequest("this service needs an API key (Media → Sources)".into()))
}

// --- OpenSubtitles ----------------------------------------------------------

/// opensubtitles.com REST API: matches by file hash first.
pub struct OpenSubtitles;
const OS: &str = "https://api.opensubtitles.com/api/v1";

impl SubtitleProvider for OpenSubtitles {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "opensubtitles",
            name: "OpenSubtitles",
            description: "The largest subtitle database; finds subtitles made for your exact file by its hash.",
            kinds: vec!["movie", "episode", "video"],
            key: KeyNeed::Required,
            key_help: "Free: create an account at opensubtitles.com, then open the API consumers page and create a consumer to get an API key (anonymous downloads are limited per day).",
            homepage: "https://www.opensubtitles.com",
            default_enabled: true,
        }
    }

    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        q: &'a SubQuery,
    ) -> BoxFut<'a, Result<Vec<SubCandidate>>> {
        Box::pin(async move {
            let k = key(ctx)?;
            // Parameters in alphabetical order, as the API asks (fewer redirects).
            let mut params: Vec<(String, String)> = Vec::new();
            if let Some(e) = q.episode {
                params.push(("episode_number".into(), e.to_string()));
            }
            if let Some(i) = &q.imdb {
                params.push(("imdb_id".into(), i.trim_start_matches("tt").into()));
            }
            params.push(("languages".into(), q.languages.join(",")));
            if let Some(h) = &q.hash {
                params.push(("moviehash".into(), h.clone()));
            }
            if q.imdb.is_none() {
                params.push(("query".into(), q.title.to_lowercase()));
            }
            if let Some(s) = q.season {
                params.push(("season_number".into(), s.to_string()));
            }
            if let Some(y) = q.year.filter(|_| q.imdb.is_none()) {
                params.push(("year".into(), y.to_string()));
            }
            let qs: Vec<String> = params
                .iter()
                .map(|(k, v)| format!("{k}={}", enc(v)))
                .collect();
            let url = format!("{OS}/subtitles?{}", qs.join("&"));
            let v = ctx
                .json(&url, &[("Api-Key", k)], HOUR, Duration::from_millis(250))
                .await?;
            Ok(v["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|d| {
                    let a = &d["attributes"];
                    let file = a["files"].as_array()?.first()?;
                    let hash_match = a["moviehash_match"].as_bool().unwrap_or(false);
                    let downloads = a["download_count"].as_u64();
                    Some(SubCandidate {
                        provider: "opensubtitles".into(),
                        id: file["file_id"].as_u64()?.to_string(),
                        language: a["language"].as_str().unwrap_or("").into(),
                        name: a["release"]
                            .as_str()
                            .or(file["file_name"].as_str())
                            .unwrap_or("")
                            .into(),
                        downloads,
                        hash_match,
                        hearing_impaired: a["hearing_impaired"].as_bool().unwrap_or(false),
                        score: if hash_match { 1.0 } else { 0.5 }
                            + (downloads.unwrap_or(0) as f32).log10().max(0.0) / 20.0,
                    })
                })
                .collect())
        })
    }

    fn download<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        id: &'a str,
    ) -> BoxFut<'a, Result<(String, Vec<u8>)>> {
        Box::pin(async move {
            let k = key(ctx)?;
            let file_id: u64 = id
                .parse()
                .map_err(|_| Error::BadRequest("bad subtitle id".into()))?;
            let res = ctx
                .http
                .post(format!("{OS}/download"))
                .header("Api-Key", k)
                .header("accept", "application/json")
                .json(&json!({ "file_id": file_id, "sub_format": "srt" }))
                .send()
                .await
                .map_err(net)?;
            let status = res.status();
            let v: Value = res.json().await.map_err(net)?;
            let Some(link) = v["link"].as_str() else {
                let msg = v["message"].as_str().unwrap_or("no link");
                return Err(if status.as_u16() == 406 {
                    Error::BadRequest(format!(
                        "OpenSubtitles: daily download limit reached ({msg})"
                    ))
                } else {
                    Error::Io(std::io::Error::other(format!("OpenSubtitles: {msg}")))
                });
            };
            Ok(("srt".into(), bytes(ctx, link, &[]).await?))
        })
    }
}

// --- SubDL --------------------------------------------------------------------

/// subdl.com: a free API, subtitles as ZIP archives.
pub struct SubDl;

impl SubtitleProvider for SubDl {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "subdl",
            name: "SubDL",
            description: "Subtitles for films and TV in many languages.",
            kinds: vec!["movie", "episode"],
            key: KeyNeed::Required,
            key_help: "Free: sign up at subdl.com, then open your account panel to copy the API key.",
            homepage: "https://subdl.com",
            default_enabled: true,
        }
    }

    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        q: &'a SubQuery,
    ) -> BoxFut<'a, Result<Vec<SubCandidate>>> {
        Box::pin(async move {
            let k = key(ctx)?;
            let langs: Vec<String> = q.languages.iter().map(|l| l.to_uppercase()).collect();
            let mut url = format!(
                "https://api.subdl.com/api/v1/subtitles?api_key={}&languages={}&subs_per_page=30&type={}",
                enc(k),
                enc(&langs.join(",")),
                if q.kind == "episode" { "tv" } else { "movie" }
            );
            match &q.imdb {
                Some(i) => url.push_str(&format!("&imdb_id={}", enc(i))),
                None => {
                    url.push_str(&format!("&film_name={}", enc(&q.title)));
                    if let Some(y) = q.year {
                        url.push_str(&format!("&year={y}"));
                    }
                }
            }
            if let (Some(s), Some(e)) = (q.season, q.episode) {
                url.push_str(&format!("&season_number={s}&episode_number={e}"));
            }
            let v = ctx
                .json(&url, &[], HOUR, Duration::from_millis(300))
                .await?;
            if v["status"].as_bool() == Some(false) {
                let msg = v["error"].as_str().unwrap_or("no results");
                if msg.to_lowercase().contains("not found") {
                    return Ok(Vec::new());
                }
                return Err(Error::BadRequest(format!("SubDL: {msg}")));
            }
            let stem = q
                .file_name
                .rsplit_once('.')
                .map(|(s, _)| s)
                .unwrap_or(&q.file_name);
            Ok(v["subtitles"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| {
                    let name = s["release_name"].as_str().unwrap_or("").to_string();
                    let exact = !stem.is_empty() && name.eq_ignore_ascii_case(stem);
                    Some(SubCandidate {
                        provider: "subdl".into(),
                        id: s["url"].as_str()?.to_string(),
                        language: s["lang"].as_str().unwrap_or("").to_lowercase(),
                        name,
                        downloads: None,
                        hash_match: exact,
                        hearing_impaired: s["hi"].as_bool().unwrap_or(false),
                        score: if exact { 0.95 } else { 0.45 },
                    })
                })
                .collect())
        })
    }

    fn download<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        id: &'a str,
    ) -> BoxFut<'a, Result<(String, Vec<u8>)>> {
        Box::pin(async move {
            if !id.starts_with('/') || id.contains("..") {
                return Err(Error::BadRequest("bad subtitle id".into()));
            }
            let zip = bytes(ctx, &format!("https://dl.subdl.com{id}"), &[]).await?;
            unzip_first(&zip, SUB_EXTS)
        })
    }
}

// --- LRCLIB -----------------------------------------------------------------

/// lrclib.net: synced and plain lyrics, no key.
pub struct Lrclib;
const LRCLIB: &str = "https://lrclib.net/api";

fn lrclib_lyrics(v: &Value) -> Lyrics {
    let s = |k: &str| {
        v[k].as_str()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
    };
    Lyrics {
        provider: "lrclib".into(),
        synced: s("syncedLyrics"),
        plain: s("plainLyrics"),
        instrumental: v["instrumental"].as_bool().unwrap_or(false),
    }
}

impl LyricsProvider for Lrclib {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "lrclib",
            name: "LRCLIB",
            description: "Open lyrics database, with time-synced lyrics for most songs.",
            kinds: vec!["track"],
            key: KeyNeed::None,
            key_help: "",
            homepage: "https://lrclib.net",
            default_enabled: true,
        }
    }

    fn find<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        q: &'a LyricsQuery,
    ) -> BoxFut<'a, Result<Option<Lyrics>>> {
        Box::pin(async move {
            let mut url = format!(
                "{LRCLIB}/get?artist_name={}&track_name={}",
                enc(&q.artist),
                enc(&q.title)
            );
            if let Some(a) = &q.album {
                url.push_str(&format!("&album_name={}", enc(a)));
            }
            if let Some(d) = q.duration {
                url.push_str(&format!("&duration={}", d.round() as u64));
            }
            let every = Duration::from_millis(200);
            match ctx
                .json(&url, &[], Duration::from_secs(7 * 86_400), every)
                .await
            {
                Ok(v) => return Ok(Some(lrclib_lyrics(&v))),
                Err(Error::NotFound(_)) => {}
                Err(e) => return Err(e),
            }
            // Not an exact match (album or length differ): search, and take
            // the closest in length.
            let url = format!(
                "{LRCLIB}/search?artist_name={}&track_name={}",
                enc(&q.artist),
                enc(&q.title)
            );
            let v = ctx.json(&url, &[], HOUR * 24, every).await?;
            let best = v.as_array().into_iter().flatten().min_by(|a, b| {
                let gap = |x: &Value| {
                    let d = x["duration"].as_f64().unwrap_or(0.0);
                    q.duration.map(|t| (t - d).abs()).unwrap_or(0.0)
                        + if x["syncedLyrics"].is_string() {
                            0.0
                        } else {
                            5.0
                        }
                };
                gap(a).total_cmp(&gap(b))
            });
            Ok(best
                .filter(|b| match (q.duration, b["duration"].as_f64()) {
                    (Some(t), Some(d)) => (t - d).abs() < 15.0,
                    _ => true,
                })
                .map(lrclib_lyrics))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Talks to lrclib.net: `cargo test -p stilla-plugin-metadata -- --ignored`.
    #[test]
    #[ignore]
    fn lrclib_finds_synced_lyrics() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let ctx = ServiceCtx::new(None, "en", None);
        let q = LyricsQuery {
            artist: "Daft Punk".into(),
            title: "One More Time".into(),
            album: None,
            duration: Some(321.0),
        };
        let l = rt.block_on(Lrclib.find(&ctx, &q)).unwrap().unwrap();
        assert!(l.synced.unwrap().contains("[00:"));
    }
}

#[cfg(test)]
mod live {
    use super::*;

    /// Talks to opensubtitles.com with a real key:
    /// `OPENSUBTITLES_KEY=… cargo test -p stilla-plugin-metadata opensubtitles -- --ignored`.
    #[test]
    #[ignore]
    fn opensubtitles_search_and_download() {
        let Ok(key) = std::env::var("OPENSUBTITLES_KEY") else {
            eprintln!("OPENSUBTITLES_KEY not set");
            return;
        };
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let ctx = ServiceCtx::new(Some(key), "en", None);
        let q = SubQuery {
            kind: "movie".into(),
            title: "Night of the Living Dead".into(),
            year: Some(1968),
            languages: vec!["en".into(), "it".into()],
            ..Default::default()
        };
        let found = rt.block_on(OpenSubtitles.search(&ctx, &q)).unwrap();
        println!(
            "{} results; first: {:?}",
            found.len(),
            found.first().map(|c| (&c.language, &c.name, c.downloads))
        );
        assert!(!found.is_empty());
        let best = found
            .iter()
            .find(|c| c.language == "en")
            .unwrap_or(&found[0]);
        let (ext, bytes) = rt.block_on(OpenSubtitles.download(&ctx, &best.id)).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        println!(
            "downloaded .{ext}, {} bytes; starts: {:?}",
            bytes.len(),
            text.chars().take(80).collect::<String>()
        );
        assert!(text.contains("-->"));
    }
}
