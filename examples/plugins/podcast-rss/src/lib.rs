//! `podcast-rss`: a mount provider that shows podcast feeds as folders.
//!
//! ```toml
//! # Podcasts.mount
//! provider = "podcast-rss"
//! feeds = ["https://feeds.example.org/show.xml"]
//! ```
//!
//! One feed: its episodes, newest first, named `2024-11-05 Title.mp3`. Several:
//! a folder per show. Episodes stream from the feed's host through Stilla.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use serde_json::{Value, json};
use stilla_plugin_sdk::{
    MountEntry, MountFile, MountInfo, MountRequest, Mounts, NativeManifest, NativePlugin, Result,
    call_mounts, http_get, stilla_plugin,
};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Episode {
    pub title: String,
    pub url: String,
    pub mime: Option<String>,
    pub size: Option<u64>,
    /// Milliseconds since the epoch.
    pub published: Option<i64>,
    pub duration: Option<f64>,
    pub image: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Feed {
    pub title: String,
    pub author: Option<String>,
    pub image: Option<String>,
    pub episodes: Vec<Episode>,
}

fn attr(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == name.as_bytes())
        .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
}

/// `HH:MM:SS`, `MM:SS` or seconds.
pub fn parse_duration(s: &str) -> Option<f64> {
    let parts: Vec<f64> = s
        .trim()
        .split(':')
        .map(|p| p.trim().parse::<f64>())
        .collect::<std::result::Result<_, _>>()
        .ok()?;
    Some(parts.iter().fold(0.0, |acc, n| acc * 60.0 + n))
}

/// RFC 2822 (`Tue, 05 Nov 2024 10:00:00 +0100`) to milliseconds since the epoch.
pub fn parse_date(s: &str) -> Option<i64> {
    let s = s.trim();
    let s = s.split_once(',').map(|(_, r)| r.trim()).unwrap_or(s);
    let mut it = s.split_whitespace();
    let day: i64 = it.next()?.parse().ok()?;
    let month = match &it.next()?.to_ascii_lowercase()[..3] {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return None,
    };
    let year: i64 = it.next()?.parse().ok()?;
    let year = if year < 100 { 2000 + year } else { year };
    let time: Vec<i64> = it
        .next()
        .unwrap_or("00:00:00")
        .split(':')
        .filter_map(|p| p.parse().ok())
        .collect();
    let offset = it
        .next()
        .and_then(|z| {
            let z = z.trim();
            if z.len() == 5 && (z.starts_with('+') || z.starts_with('-')) {
                let h: i64 = z[1..3].parse().ok()?;
                let m: i64 = z[3..5].parse().ok()?;
                Some(if z.starts_with('-') { -1 } else { 1 } * (h * 60 + m) * 60)
            } else {
                Some(0)
            }
        })
        .unwrap_or(0);
    // Days from civil (Howard Hinnant).
    let (y, m) = if month <= 2 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400
        + time.first().copied().unwrap_or(0) * 3600
        + time.get(1).copied().unwrap_or(0) * 60
        + time.get(2).copied().unwrap_or(0)
        - offset;
    Some(secs * 1000)
}

pub fn parse_feed(xml: &str) -> std::result::Result<Feed, String> {
    let mut r = Reader::from_str(xml);
    r.config_mut().trim_text(true);
    let mut feed = Feed::default();
    let mut path: Vec<String> = Vec::new();
    let mut ep: Option<Episode> = None;
    loop {
        match r.read_event().map_err(|e| format!("not a feed: {e}"))? {
            Event::Start(e) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if name == "item" {
                    ep = Some(Episode::default());
                }
                handle_empty(&e, &name, &mut feed, ep.as_mut());
                path.push(name);
            }
            Event::Empty(e) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                handle_empty(&e, &name, &mut feed, ep.as_mut());
            }
            Event::End(e) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                path.pop();
                if name == "item"
                    && let Some(done) = ep.take()
                    && !done.url.is_empty()
                {
                    feed.episodes.push(done);
                }
            }
            Event::Text(t) => {
                let text = t.unescape().map(|c| c.into_owned()).unwrap_or_default();
                text_at(&path, text, &mut feed, ep.as_mut());
            }
            Event::CData(t) => {
                let text = String::from_utf8_lossy(&t.into_inner()).to_string();
                text_at(&path, text, &mut feed, ep.as_mut());
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if feed.title.is_empty() && feed.episodes.is_empty() {
        return Err("not a podcast feed".into());
    }
    feed.episodes
        .sort_by_key(|e| std::cmp::Reverse(e.published));
    Ok(feed)
}

fn handle_empty(e: &BytesStart, name: &str, feed: &mut Feed, ep: Option<&mut Episode>) {
    match (name, ep) {
        ("enclosure", Some(ep)) => {
            ep.url = attr(e, "url").unwrap_or_default();
            ep.mime = attr(e, "type");
            ep.size = attr(e, "length")
                .and_then(|l| l.parse().ok())
                .filter(|n| *n > 0);
        }
        ("itunes:image", Some(ep)) => ep.image = attr(e, "href"),
        ("itunes:image", None) if feed.image.is_none() => feed.image = attr(e, "href"),
        _ => {}
    }
}

fn text_at(path: &[String], text: String, feed: &mut Feed, ep: Option<&mut Episode>) {
    let last = path.last().map(String::as_str).unwrap_or("");
    let parent = path
        .len()
        .checked_sub(2)
        .and_then(|i| path.get(i))
        .map(String::as_str)
        .unwrap_or("");
    match (ep, last) {
        (Some(ep), "title") if parent == "item" => ep.title = text.trim().to_string(),
        (Some(ep), "pubDate") => ep.published = parse_date(&text),
        (Some(ep), "itunes:duration") => ep.duration = parse_duration(&text),
        (None, "title") if parent == "channel" => feed.title = text.trim().to_string(),
        (None, "itunes:author") if parent == "channel" => {
            feed.author = Some(text.trim().to_string())
        }
        (None, "url") if parent == "image" && feed.image.is_none() => {
            feed.image = Some(text.trim().to_string())
        }
        _ => {}
    }
}

fn clean(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = t.trim_matches('.').to_string();
    t.chars().take(150).collect()
}

fn ext_of(e: &Episode) -> &'static str {
    let path = e
        .url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    for ext in [
        "mp3", "m4a", "aac", "ogg", "opus", "mp4", "m4v", "webm", "mov", "flac", "wav",
    ] {
        if path.ends_with(&format!(".{ext}")) {
            return ext;
        }
    }
    match e.mime.as_deref() {
        Some("audio/mp4" | "audio/x-m4a") => "m4a",
        Some(m) if m.starts_with("video/mp4") => "mp4",
        Some("audio/ogg") => "ogg",
        _ => "mp3",
    }
}

fn date_of(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    // Civil from days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{m:02}-{d:02}", if m <= 2 { y + 1 } else { y })
}

/// File names for a feed's episodes, unique within it.
pub fn names(feed: &Feed) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    feed.episodes
        .iter()
        .map(|e| {
            let title = if e.title.is_empty() {
                "Episode".to_string()
            } else {
                clean(&e.title)
            };
            let base = match e.published {
                Some(ms) => format!("{} {title}", date_of(ms)),
                None => title,
            };
            let n = seen.entry(base.clone()).or_insert(0);
            *n += 1;
            let base = if *n > 1 {
                format!("{base} ({n})")
            } else {
                base
            };
            format!("{base}.{}", ext_of(e))
        })
        .collect()
}

#[derive(Default)]
pub struct Podcasts {
    cache: Mutex<HashMap<String, (Instant, Feed)>>,
}

const TTL: Duration = Duration::from_secs(600);

impl Podcasts {
    fn feed(&self, url: &str) -> Result<Feed> {
        if let Some((at, f)) = self
            .cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(url)
            && at.elapsed() < TTL
        {
            return Ok(f.clone());
        }
        let f = parse_feed(&http_get(url)?)?;
        self.cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(url.to_string(), (Instant::now(), f.clone()));
        Ok(f)
    }

    fn feeds(config: &Value) -> Vec<String> {
        let mut out: Vec<String> = config["feeds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| f.as_str().map(str::to_string))
            .collect();
        if let Some(f) = config["feed"].as_str() {
            out.insert(0, f.to_string());
        }
        out
    }

    /// The feed a path is in, and the rest of the path.
    fn locate<'a>(&self, config: &Value, path: &'a str) -> Result<(Feed, &'a str)> {
        let urls = Self::feeds(config);
        match urls.as_slice() {
            [] => Err("this mount lists no feeds: add `feeds = [\"https://…\"]`".into()),
            [one] => Ok((self.feed(one)?, path)),
            many => {
                let (folder, rest) = path.split_once('/').unwrap_or((path, ""));
                for u in many {
                    let f = self.feed(u)?;
                    if clean(&f.title) == folder {
                        return Ok((f, rest));
                    }
                }
                Err(format!("no show called {folder}"))
            }
        }
    }

    fn episodes(feed: &Feed) -> Vec<MountEntry> {
        names(feed)
            .into_iter()
            .zip(&feed.episodes)
            .map(|(name, e)| MountEntry {
                name,
                dir: false,
                size: e.size,
                mtime: e.published,
                mime: e.mime.clone(),
                extra: json!({
                    "title": e.title,
                    "artist": feed.author.clone().unwrap_or_else(|| feed.title.clone()),
                    "album": feed.title,
                    "duration": e.duration,
                    "thumb": e.image.clone().or(feed.image.clone()),
                }),
            })
            .collect()
    }
}

impl Mounts for Podcasts {
    fn list(&self, _: &str, req: MountRequest) -> Result<Vec<MountEntry>> {
        let urls = Self::feeds(&req.config);
        if urls.len() > 1 && req.path.is_empty() {
            return Ok(urls
                .iter()
                .filter_map(|u| self.feed(u).ok())
                .map(|f| MountEntry {
                    name: clean(&f.title),
                    dir: true,
                    extra: json!({ "title": f.title, "thumb": f.image }),
                    ..Default::default()
                })
                .collect());
        }
        let (feed, rest) = self.locate(&req.config, &req.path)?;
        if !rest.is_empty() {
            return Err(format!("{rest} is not a folder"));
        }
        Ok(Self::episodes(&feed))
    }

    fn open(&self, _: &str, req: MountRequest) -> Result<MountFile> {
        let (feed, name) = self.locate(&req.config, &req.path)?;
        let i = names(&feed)
            .iter()
            .position(|n| n == name)
            .ok_or_else(|| format!("no episode {name}"))?;
        let e = &feed.episodes[i];
        Ok(MountFile::Proxy {
            url: e.url.clone(),
            mime: e.mime.clone(),
            headers: Vec::new(),
        })
    }
}

impl NativePlugin for Podcasts {
    fn manifest(&self) -> NativeManifest {
        NativeManifest {
            id: "podcast-rss".into(),
            name: "Podcasts (RSS)".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Podcast feeds as folders of episodes.".into(),
            mounts: vec![MountInfo {
                id: "podcast-rss".into(),
                name: "Podcast feeds".into(),
                description: "Each episode of one or more RSS feeds as a file, newest first."
                    .into(),
                example: "feeds = [\"https://feeds.example.org/show.xml\"]\n".into(),
                media_kind: Some("music".into()),
            }],
            ..Default::default()
        }
    }
    fn call(&self, contribution: &str, method: &str, input: Value) -> Result<Value> {
        call_mounts(self, contribution, method, input)
    }
}

stilla_plugin!(Podcasts);

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<?xml version="1.0"?>
<rss xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd" version="2.0"><channel>
  <title>Test &amp; Tones</title><itunes:author>The Oscillators</itunes:author>
  <itunes:image href="https://example.org/cover.jpg"/>
  <item><title><![CDATA[First: hello]]></title><pubDate>Mon, 04 Nov 2024 10:00:00 +0000</pubDate>
    <enclosure url="https://example.org/1.mp3?x=1" length="1234" type="audio/mpeg"/><itunes:duration>01:02:03</itunes:duration></item>
  <item><title>Second</title><pubDate>Tue, 05 Nov 2024 09:30:00 +0100</pubDate>
    <enclosure url="https://example.org/2.m4a" length="0" type="audio/mp4"/><itunes:duration>95</itunes:duration></item>
  <item><title>No audio</title></item>
</channel></rss>"#;

    #[test]
    fn reads_a_feed() {
        let f = parse_feed(FEED).unwrap();
        assert_eq!(f.title, "Test & Tones");
        assert_eq!(f.author.as_deref(), Some("The Oscillators"));
        assert_eq!(f.image.as_deref(), Some("https://example.org/cover.jpg"));
        assert_eq!(f.episodes.len(), 2);
        assert_eq!(f.episodes[0].title, "Second", "newest first");
        assert_eq!(f.episodes[1].duration, Some(3723.0));
        assert_eq!(f.episodes[0].size, None);
        assert_eq!(
            names(&f),
            vec!["2024-11-05 Second.m4a", "2024-11-04 First hello.mp3"]
        );
    }

    #[test]
    fn dates() {
        assert_eq!(parse_date("Thu, 01 Jan 1970 00:00:00 +0000"), Some(0));
        assert_eq!(
            parse_date("Tue, 05 Nov 2024 09:30:00 +0100"),
            Some(1_730_795_400_000)
        );
        assert_eq!(date_of(1_730_795_400_000), "2024-11-05");
    }
}
