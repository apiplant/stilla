//! The downloaders this plugin brings: a direct link, the Internet Archive
//! and yt-dlp. Others come from other plugins (`Registrar::downloader`).

use std::time::Duration;

use serde_json::Value;
use stilla_plugin_api::services::{
    BoxFut, DownloadCandidate, Downloader, Fetch, KeyNeed, ServiceCtx, ServiceInfo, enc, safe_name,
};
use stilla_plugin_api::{Error, Result};

const HOUR: Duration = Duration::from_secs(3600);

fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.first().map(s).unwrap_or_default(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// The last path segment of a URL, decoded, as a file name.
pub fn name_from_url(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let last = path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("download");
    let mut out = Vec::new();
    let b = last.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&last[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    safe_name(&String::from_utf8_lossy(&out))
}

// --- a direct link -----------------------------------------------------------

pub struct DirectLink;

impl Downloader for DirectLink {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "link",
            name: "Direct link",
            description: "Any http(s) link to a file.",
            kinds: vec!["file"],
            key: KeyNeed::None,
            key_help: "",
            homepage: "",
            default_enabled: true,
        }
    }
    fn handles(&self, link: &str) -> bool {
        link.starts_with("https://") || link.starts_with("http://")
    }
    fn resolve<'a>(
        &'a self,
        _ctx: &'a ServiceCtx,
        link: &'a str,
    ) -> BoxFut<'a, Result<Vec<Fetch>>> {
        Box::pin(async move {
            if !self.handles(link) {
                return Err(Error::BadRequest("not an http(s) link".into()));
            }
            Ok(vec![Fetch::Http {
                url: link.to_string(),
                name: name_from_url(link),
                size: None,
                headers: vec![],
            }])
        })
    }
}

// --- the Internet Archive -----------------------------------------------------

/// archive.org: public-domain and freely licensed films, music, software
/// (old games among it). No key.
pub struct InternetArchive;

const IA: &str = "https://archive.org";

pub fn ia_results(v: &Value) -> Vec<DownloadCandidate> {
    v["response"]["docs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| {
            let id = s(&d["identifier"]);
            let media = s(&d["mediatype"]);
            DownloadCandidate {
                source: "archive".into(),
                title: s(&d["title"]),
                subtitle: [s(&d["creator"]), media.clone(), s(&d["year"])]
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · "),
                thumb: Some(format!("{IA}/services/img/{id}")),
                size: d["item_size"].as_u64(),
                kind: Some(
                    match media.as_str() {
                        "movies" => "video",
                        "audio" | "etree" => "audio",
                        "software" => "game",
                        _ => "file",
                    }
                    .into(),
                ),
                year: s(&d["year"]).get(..4).and_then(|y| y.parse().ok()),
                page: Some(format!("{IA}/details/{id}")),
                license: d["licenseurl"].as_str().map(str::to_string),
                id,
            }
        })
        .collect()
}

/// The files worth downloading from an item's metadata: originals of the
/// item's main type, not thumbnails, torrents or derived copies.
pub fn ia_files(id: &str, v: &Value) -> Vec<Fetch> {
    let files = v["files"].as_array().cloned().unwrap_or_default();
    let ext = |n: &str| n.rsplit('.').next().unwrap_or("").to_lowercase();
    let video = [
        "mp4", "mkv", "avi", "mov", "m4v", "ogv", "webm", "mpeg", "mpg",
    ];
    let audio = ["mp3", "flac", "ogg", "m4a", "wav", "opus"];
    let game = [
        "zip", "7z", "iso", "chd", "cue", "bin", "nes", "sfc", "smc", "gba", "gb", "gbc", "md",
        "sms", "n64", "z64", "pce",
    ];
    let pick = |kinds: &[&str], originals_only: bool| -> Vec<&Value> {
        files
            .iter()
            .filter(|f| {
                let n = s(&f["name"]);
                kinds.contains(&ext(&n).as_str())
                    && (!originals_only || f["source"] == "original")
                    && !n.contains("_thumb")
                    && !n.ends_with(".gif")
            })
            .collect()
    };
    let mut chosen = pick(&video, true);
    if chosen.is_empty() {
        chosen = pick(&video, false);
        // Derivatives: one, the largest MP4.
        chosen.sort_by_key(|f| std::cmp::Reverse(s(&f["size"]).parse::<u64>().unwrap_or(0)));
        chosen.truncate(1);
    }
    if chosen.is_empty() {
        chosen = pick(&audio, true);
    }
    if chosen.is_empty() {
        chosen = pick(&audio, false);
        // One format: the first seen (usually VBR MP3).
        if let Some(first) = chosen.first().map(|f| ext(&s(&f["name"]))) {
            chosen.retain(|f| ext(&s(&f["name"])) == first);
        }
    }
    if chosen.is_empty() {
        chosen = pick(&game, false);
    }
    chosen
        .into_iter()
        .map(|f| {
            let name = s(&f["name"]);
            let url_path: String = name.split('/').map(enc).collect::<Vec<_>>().join("/");
            Fetch::Http {
                url: format!("{IA}/download/{}/{url_path}", enc(id)),
                name: safe_name(name.rsplit('/').next().unwrap_or(&name)),
                size: s(&f["size"]).parse().ok(),
                headers: vec![],
            }
        })
        .collect()
}

impl Downloader for InternetArchive {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "archive",
            name: "Internet Archive",
            description: "Search archive.org: public-domain films, music, old software and games. Check each item's licence.",
            kinds: vec!["video", "audio", "game"],
            key: KeyNeed::None,
            key_help: "",
            homepage: "https://archive.org",
            default_enabled: true,
        }
    }
    fn handles(&self, link: &str) -> bool {
        link.starts_with("https://archive.org/details/")
    }
    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        query: &'a str,
        kind: Option<&'a str>,
    ) -> BoxFut<'a, Result<Vec<DownloadCandidate>>> {
        Box::pin(async move {
            let media = match kind {
                Some("video" | "movie" | "show") => "mediatype:(movies)",
                Some("audio" | "music" | "album") => "mediatype:(audio OR etree)",
                Some("game") => "mediatype:(software)",
                _ => "mediatype:(movies OR audio OR software)",
            };
            // Title words count most; the rest of the record too.
            let words = query
                .replace(['(', ')', '"', ':'], " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" AND ");
            let q = format!("(title:({words})^4 OR ({words})) AND {media}");
            let url = format!(
                "{IA}/advancedsearch.php?q={}&fl[]=identifier&fl[]=title&fl[]=creator&fl[]=year&fl[]=mediatype&fl[]=item_size&fl[]=licenseurl&rows=30&output=json",
                enc(&q)
            );
            let v = ctx
                .json(&url, &[], HOUR, Duration::from_millis(300))
                .await?;
            Ok(ia_results(&v))
        })
    }
    fn resolve<'a>(&'a self, ctx: &'a ServiceCtx, id: &'a str) -> BoxFut<'a, Result<Vec<Fetch>>> {
        Box::pin(async move {
            let id = id
                .strip_prefix("https://archive.org/details/")
                .unwrap_or(id)
                .split(['/', '?', '#'])
                .next()
                .unwrap_or("");
            if id.is_empty()
                || !id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
            {
                return Err(Error::BadRequest("not an archive.org item".into()));
            }
            let v = ctx
                .json(
                    &format!("{IA}/metadata/{id}"),
                    &[],
                    HOUR,
                    Duration::from_millis(300),
                )
                .await?;
            let files = ia_files(id, &v);
            if files.is_empty() {
                return Err(Error::NotFound("nothing downloadable in that item".into()));
            }
            Ok(files)
        })
    }
}

// --- yt-dlp -------------------------------------------------------------------

/// Video and audio sites, through yt-dlp when it is installed on the server.
pub struct YtDlp;

fn ytdlp() -> Option<std::path::PathBuf> {
    std::env::var_os("PATH")?
        .to_str()?
        .split(':')
        .map(|d| std::path::Path::new(d).join("yt-dlp"))
        .find(|p| p.is_file())
}

/// A clear sentence from yt-dlp's stderr: its last `ERROR:` line, which is
/// where "Sign in to confirm you're not a bot" and the like appear.
fn ytdlp_error(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let line = text
        .lines()
        .rev()
        .find(|l| l.contains("ERROR"))
        .or_else(|| text.lines().rev().find(|l| !l.trim().is_empty()))
        .unwrap_or("yt-dlp failed")
        .trim();
    line.chars().take(400).collect()
}

pub fn ytdlp_results(lines: &str) -> Vec<DownloadCandidate> {
    lines
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| {
            let url = v["webpage_url"].as_str().or(v["url"].as_str())?.to_string();
            Some(DownloadCandidate {
                source: "ytdlp".into(),
                title: s(&v["title"]),
                subtitle: [s(&v["channel"]).to_string(), s(&v["uploader"])]
                    .into_iter()
                    .find(|x| !x.is_empty())
                    .unwrap_or_default(),
                thumb: v["thumbnails"]
                    .as_array()
                    .and_then(|t| t.last())
                    .and_then(|t| t["url"].as_str())
                    .or(v["thumbnail"].as_str())
                    .map(str::to_string),
                size: None,
                kind: Some("video".into()),
                year: None,
                page: Some(url.clone()),
                license: None,
                id: url,
            })
        })
        .collect()
}

impl Downloader for YtDlp {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "ytdlp",
            name: "yt-dlp",
            description: "Videos and audio from sites yt-dlp supports (needs yt-dlp on the server). If a site asks you to sign in, upload cookies in Sources. Download only what you have the right to.",
            kinds: vec!["video", "audio"],
            key: KeyNeed::None,
            key_help: "",
            homepage: "https://github.com/yt-dlp/yt-dlp",
            default_enabled: true,
        }
    }
    fn available(&self) -> bool {
        ytdlp().is_some()
    }
    fn handles(&self, link: &str) -> bool {
        // Pages, not files: a link ending in a media extension is a direct link.
        let l = link.to_lowercase();
        (l.starts_with("https://") || l.starts_with("http://"))
            && !l
                .split(['?', '#'])
                .next()
                .unwrap_or("")
                .rsplit('.')
                .next()
                .is_some_and(|e| {
                    ["mp4", "mkv", "mp3", "flac", "zip", "avi", "jpg", "png"].contains(&e)
                })
    }
    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        query: &'a str,
        _kind: Option<&'a str>,
    ) -> BoxFut<'a, Result<Vec<DownloadCandidate>>> {
        Box::pin(async move {
            let Some(bin) = ytdlp() else {
                return Ok(vec![]);
            };
            let mut args: Vec<String> = [
                "--flat-playlist",
                "--dump-json",
                "--no-warnings",
                "--ignore-config",
            ]
            .into_iter()
            .map(str::to_string)
            .collect();
            // Cookies or a browser, when Sources has them: some sites (and
            // YouTube for some networks) will not answer anonymous requests.
            args.extend(ctx.ytdlp.args());
            // A pasted link is that video (not its playlist, not a
            // search for it); words are a search.
            if query.starts_with("http://") || query.starts_with("https://") {
                args.extend(["--no-playlist".to_string(), "--".into(), query.to_string()]);
            } else {
                args.push(format!("ytsearch12:{query}"));
            }
            let out = tokio::process::Command::new(bin)
                .args(&args)
                .kill_on_drop(true)
                .output();
            let out = tokio::time::timeout(Duration::from_secs(40), out)
                .await
                .map_err(|_| Error::Io(std::io::Error::other("yt-dlp took too long")))?
                .map_err(Error::Io)?;
            let stdout = String::from_utf8_lossy(&out.stdout);
            if !out.status.success() && stdout.trim().is_empty() {
                return Err(Error::BadRequest(ytdlp_error(&out.stderr)));
            }
            Ok(ytdlp_results(&stdout))
        })
    }
    fn resolve<'a>(&'a self, ctx: &'a ServiceCtx, link: &'a str) -> BoxFut<'a, Result<Vec<Fetch>>> {
        Box::pin(async move {
            // The source's own subtitles (not automatic captions), next to
            // the video as `<name>.<lang>.srt`, which the player reads.
            let mut langs = vec![format!("{}.*", ctx.language)];
            if ctx.language != "en" {
                langs.push("en.*".into());
            }
            let bin = ytdlp()
                .ok_or_else(|| Error::BadRequest("yt-dlp is not installed on the server".into()))?;
            if !link.starts_with("https://") && !link.starts_with("http://") {
                return Err(Error::BadRequest("yt-dlp takes a link".into()));
            }
            let mut args: Vec<String> = [
                "--ignore-config",
                "--no-playlist",
                "--newline",
                "--restrict-filenames",
                "-f",
                // `-f` takes the next argument, so the format stays next to it
                // and the sign-in options come after.
                "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/bv*+ba/b",
            ]
            .into_iter()
            .map(str::to_string)
            .collect();
            args.extend(ctx.ytdlp.args());
            args.extend([
                "--add-metadata".into(),
                "--embed-thumbnail".into(),
                "--write-subs".into(),
                "--sub-langs".into(),
                langs.join(","),
                "--convert-subs".into(),
                "srt".into(),
                "--ignore-errors".into(),
                "-o".into(),
                "{dir}/%(title)s [%(id)s].%(ext)s".into(),
                "--".into(),
                link.to_string(),
            ]);
            Ok(vec![Fetch::Command {
                program: bin.to_string_lossy().into_owned(),
                args,
            }])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn names_from_links() {
        assert_eq!(
            name_from_url("https://x.org/a/Night%20of%20the%20Living%20Dead.mp4?dl=1"),
            "Night of the Living Dead.mp4"
        );
        assert_eq!(
            name_from_url("https://x.org/a/..%2F..%2Fetc%2Fpasswd"),
            "-..-etc-passwd"
        );
    }

    #[test]
    fn archive_search_and_files() {
        let v = json!({ "response": { "docs": [{ "identifier": "night_of_the_living_dead", "title": "Night of the Living Dead",
            "year": "1968", "mediatype": "movies", "item_size": 1234, "licenseurl": "http://creativecommons.org/publicdomain/mark/1.0/" }] } });
        let c = ia_results(&v);
        assert_eq!(
            (c[0].id.as_str(), c[0].kind.as_deref(), c[0].year),
            ("night_of_the_living_dead", Some("video"), Some(1968))
        );
        let m = json!({ "files": [
            { "name": "night.avi", "source": "original", "size": "900" },
            { "name": "night.mp4", "source": "derivative", "size": "500" },
            { "name": "night_thumb.jpg", "source": "derivative" },
            { "name": "night_archive.torrent", "source": "metadata" } ] });
        let f = ia_files("night_of_the_living_dead", &m);
        assert_eq!(f.len(), 1);
        match &f[0] {
            Fetch::Http {
                url, name, size, ..
            } => {
                assert_eq!(
                    url,
                    "https://archive.org/download/night_of_the_living_dead/night.avi"
                );
                assert_eq!((name.as_str(), *size), ("night.avi", Some(900)));
            }
            _ => panic!(),
        }
        let audio = json!({ "files": [{ "name": "01.mp3", "source": "derivative" }, { "name": "01.ogg", "source": "derivative" }, { "name": "02.mp3", "source": "derivative" }] });
        assert_eq!(
            ia_files("x", &audio).len(),
            2,
            "one format of the derived audio"
        );
    }

    #[test]
    fn ytdlp_lines() {
        let c = ytdlp_results(
            "{\"title\":\"A\",\"url\":\"https://www.youtube.com/watch?v=1\",\"channel\":\"C\"}\nnot json\n",
        );
        assert_eq!(
            (
                c[0].title.as_str(),
                c[0].subtitle.as_str(),
                c[0].id.as_str()
            ),
            ("A", "C", "https://www.youtube.com/watch?v=1")
        );
        assert!(YtDlp.handles("https://www.youtube.com/watch?v=1"));
        assert!(!YtDlp.handles("https://x.org/a.mp4"));
    }
}
