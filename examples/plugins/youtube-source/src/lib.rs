//! Legacy provider for existing YouTube mounts. Open Media → Streaming for the catalog.
//!
//! `youtube-source`: YouTube channels and playlists as folders of videos,
//! listed and streamed with yt-dlp (installed on the server).
//!
//! ```toml
//! # YouTube.mount
//! provider = "youtube"
//! channels = ["@NASA"]
//! playlists = ["PLrAXtmErZgOeiKm4sgNOknGvNjby9efdf"]
//! limit = 30            # newest videos per channel or playlist
//! # When YouTube asks for a sign-in:
//! # cookies = "/data/YouTube.cookies.txt"        # a Netscape cookies.txt
//! # cookies_from_browser = "firefox"             # or a browser on the server
//! ```
//!
//! One source: its videos. Several: a folder each. A video is
//! `Title [id].mp4`; playing it asks yt-dlp for a direct MP4 stream, which
//! Stilla relays (those links are tied to the server's address).

use std::collections::HashMap;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use stilla_plugin_sdk::{
    MountEntry, MountFile, MountInfo, MountRequest, Mounts, NativeManifest, NativePlugin, Result,
    call_mounts, stilla_plugin,
};

const TTL: Duration = Duration::from_secs(900);

#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Channel(String),
    Playlist(String),
}

impl Source {
    pub fn url(&self) -> String {
        match self {
            Source::Channel(h) => format!("https://www.youtube.com/{h}/videos"),
            Source::Playlist(id) => format!("https://www.youtube.com/playlist?list={id}"),
        }
    }
    pub fn folder(&self) -> String {
        match self {
            Source::Channel(h) | Source::Playlist(h) => h.clone(),
        }
    }
}

fn valid_handle(h: &str) -> bool {
    h.starts_with('@')
        && h.len() > 1
        && h.len() <= 100
        && h[1..]
            .chars()
            .all(|c| c.is_alphanumeric() || "._-".contains(c))
}

fn valid_playlist(id: &str) -> bool {
    (10..=64).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn valid_video(id: &str) -> bool {
    id.len() == 11
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn sources(config: &Value) -> std::result::Result<Vec<Source>, String> {
    let list = |k: &str| -> Vec<String> {
        config[k]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
            .collect()
    };
    let mut out = Vec::new();
    for c in list("channels") {
        let h = if c.starts_with('@') {
            c
        } else {
            format!("@{c}")
        };
        if !valid_handle(&h) {
            return Err(format!("{h} is not a channel handle (like @NASA)"));
        }
        out.push(Source::Channel(h));
    }
    for p in list("playlists") {
        if !valid_playlist(&p) {
            return Err(format!("{p} is not a playlist id"));
        }
        out.push(Source::Playlist(p));
    }
    if out.is_empty() {
        return Err(
            "this mount lists nothing: add `channels = [\"@handle\"]` or `playlists = [\"PL…\"]`"
                .into(),
        );
    }
    Ok(out)
}

fn clean(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if matches!(
                c,
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '[' | ']'
            ) || c.is_control()
            {
                ' '
            } else {
                c
            }
        })
        .collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    t.trim_matches('.').chars().take(140).collect()
}

/// The entries of `yt-dlp --flat-playlist -J` output.
pub fn entries_of(v: &Value) -> Vec<MountEntry> {
    v["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let id = e["id"].as_str().filter(|i| valid_video(i))?;
            let title = e["title"].as_str().unwrap_or(id);
            let thumb = e["thumbnails"].as_array().and_then(|t| t.last()).and_then(|t| t["url"].as_str()).map(str::to_string);
            Some(MountEntry {
                name: format!("{} [{id}].mp4", clean(title)),
                dir: false,
                size: None,
                mtime: e["timestamp"].as_i64().map(|t| t * 1000),
                mime: Some("video/mp4".into()),
                extra: json!({
                    "title": title,
                    "duration": e["duration"].as_f64(),
                    "thumb": thumb,
                    "artist": e["channel"].as_str().or(v["channel"].as_str()).or(v["uploader"].as_str()),
                    "views": e["view_count"].as_u64(),
                    "page": format!("https://www.youtube.com/watch?v={id}"),
                }),
            })
        })
        .collect()
}

/// `Title [dQw4w9WgXcQ].mp4` → the video id.
pub fn video_id(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(".mp4")?;
    let open = stem.rfind('[')?;
    let id = stem[open + 1..].strip_suffix(']')?;
    valid_video(id).then_some(id)
}

fn auth_args(config: &Value) -> Vec<String> {
    let field = |k: &str| {
        config[k]
            .as_str()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    if let Some(cookies) = field("cookies") {
        vec!["--cookies".into(), cookies]
    } else if let Some(browser) = field("cookies_from_browser") {
        vec!["--cookies-from-browser".into(), browser]
    } else {
        Vec::new()
    }
}

fn ytdlp(config: &Value, args: &[&str]) -> Result<String> {
    let out = Command::new("yt-dlp")
        .args(["--ignore-config", "--no-warnings"])
        .args(auth_args(config))
        .args(args)
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "yt-dlp is not installed on the server".to_string()
            } else {
                e.to_string()
            }
        })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err
            .lines()
            .rev()
            .find(|l| l.contains("ERROR"))
            .unwrap_or("yt-dlp failed")
            .trim()
            .to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[derive(Default)]
pub struct YouTube {
    cache: Mutex<HashMap<String, (Instant, Vec<MountEntry>)>>,
}

impl YouTube {
    fn videos(&self, s: &Source, limit: u64, config: &Value) -> Result<Vec<MountEntry>> {
        let url = s.url();
        let key = format!("{url}#{limit}");
        if let Some((at, list)) = self
            .cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            && at.elapsed() < TTL
        {
            return Ok(list.clone());
        }
        let end = limit.to_string();
        let json = ytdlp(
            config,
            &["--flat-playlist", "-J", "--playlist-end", &end, "--", &url],
        )?;
        let v: Value = serde_json::from_str(&json).map_err(|e| format!("yt-dlp: {e}"))?;
        let list = entries_of(&v);
        self.cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, (Instant::now(), list.clone()));
        Ok(list)
    }

    fn locate<'a>(&self, config: &Value, path: &'a str) -> Result<(Source, &'a str)> {
        let all = sources(config)?;
        if all.len() == 1 {
            return Ok((all[0].clone(), path));
        }
        let (folder, rest) = path.split_once('/').unwrap_or((path, ""));
        let s = all
            .into_iter()
            .find(|s| s.folder() == folder)
            .ok_or_else(|| format!("no folder {folder}"))?;
        Ok((s, rest))
    }
}

fn limit(config: &Value) -> u64 {
    config["limit"].as_u64().unwrap_or(30).clamp(1, 500)
}

impl Mounts for YouTube {
    fn list(&self, _: &str, req: MountRequest) -> Result<Vec<MountEntry>> {
        let all = sources(&req.config)?;
        if all.len() > 1 && req.path.is_empty() {
            return Ok(all
                .iter()
                .map(|s| MountEntry {
                    name: s.folder(),
                    dir: true,
                    ..Default::default()
                })
                .collect());
        }
        let (s, rest) = self.locate(&req.config, &req.path)?;
        if !rest.is_empty() {
            return Err(format!("{rest} is not a folder"));
        }
        self.videos(&s, limit(&req.config), &req.config)
    }

    fn open(&self, _: &str, req: MountRequest) -> Result<MountFile> {
        let name = req.path.rsplit('/').next().unwrap_or("");
        let id = video_id(name).ok_or_else(|| format!("{name} is not a video"))?;
        let page = format!("https://www.youtube.com/watch?v={id}");
        // One file with sound and picture (no merging), MP4 so browsers play it.
        let out = ytdlp(
            &req.config,
            &[
                "-g",
                "--no-playlist",
                "-f",
                "b[ext=mp4][acodec!=none][vcodec!=none]/b[ext=mp4]/b",
                "--",
                &page,
            ],
        )?;
        let url = out
            .lines()
            .find(|l| l.starts_with("https://"))
            .ok_or("yt-dlp gave no stream")?;
        Ok(MountFile::Proxy {
            url: url.to_string(),
            mime: Some("video/mp4".into()),
            headers: Vec::new(),
        })
    }
}

impl NativePlugin for YouTube {
    fn manifest(&self) -> NativeManifest {
        NativeManifest {
            id: "youtube-source".into(),
            name: "YouTube mount (legacy)".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Compatibility provider for existing YouTube mounts.".into(),
            mounts: vec![MountInfo {
                id: "youtube".into(),
                name: "YouTube channels and playlists (legacy)".into(),
                description: "The newest videos of channels and playlists, played without downloading. Needs yt-dlp on the server.".into(),
                example: "channels = [\"@NASA\"]\nplaylists = []\nlimit = 30\n".into(),
                media_kind: Some("videos".into()),
            }],
            ..Default::default()
        }
    }
    fn call(&self, contribution: &str, method: &str, input: Value) -> Result<Value> {
        call_mounts(self, contribution, method, input)
    }
}

stilla_plugin!(YouTube);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_sources() {
        let s = sources(&json!({ "channels": ["NASA", "@veritasium"], "playlists": ["PLrAXtmErZgOeiKm4sgNOknGvNjby9efdf"] })).unwrap();
        assert_eq!(s[0], Source::Channel("@NASA".into()));
        assert_eq!(s[0].url(), "https://www.youtube.com/@NASA/videos");
        assert_eq!(s.len(), 3);
        assert!(sources(&json!({ "channels": ["@a/b"] })).is_err());
        assert!(sources(&json!({ "playlists": ["../x"] })).is_err());
        assert!(sources(&json!({})).is_err());
    }

    #[test]
    fn lists_and_finds_videos() {
        let v = json!({ "channel": "NASA", "entries": [
            { "id": "dQw4w9WgXcQ", "title": "Launch: Artemis [live]", "duration": 61.0, "thumbnails": [{ "url": "https://i.ytimg.com/a.jpg" }] },
            { "id": "bad", "title": "skipped" },
        ]});
        let e = entries_of(&v);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].name, "Launch Artemis live [dQw4w9WgXcQ].mp4");
        assert_eq!(e[0].extra["artist"], "NASA");
        assert_eq!(video_id(&e[0].name), Some("dQw4w9WgXcQ"));
        assert_eq!(video_id("x [../../etc].mp4"), None);
    }
}
