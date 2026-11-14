//! What is inside a media file (ffprobe), and what `.nfo` sidecars say.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Technical facts and tags of one file.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Probe {
    pub duration: Option<f64>,
    pub container: String,
    pub vcodec: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub hdr: bool,
    pub acodec: Option<String>,
    pub channels: Option<u32>,
    /// An embedded cover (music) or poster.
    pub cover: bool,
    /// Lower-cased tag names.
    pub tags: BTreeMap<String, String>,
    /// Subtitle tracks: language or title.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtitles: Vec<String>,
}

pub fn ffprobe(file: &Path) -> Option<Probe> {
    let out = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(file)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse(&serde_json::from_slice(&out.stdout).ok()?)
}

fn tags_of(v: &serde_json::Value, into: &mut BTreeMap<String, String>) {
    if let Some(t) = v.get("tags").and_then(|t| t.as_object()) {
        for (k, v) in t {
            if let Some(s) = v.as_str() {
                into.entry(k.to_ascii_lowercase())
                    .or_insert_with(|| s.trim().to_string());
            }
        }
    }
}

pub fn parse(v: &serde_json::Value) -> Option<Probe> {
    let format = v.get("format")?;
    let mut p = Probe {
        duration: format
            .get("duration")
            .and_then(|d| d.as_str()?.parse().ok()),
        container: format
            .get("format_name")
            .and_then(|f| f.as_str())
            .unwrap_or("")
            .to_string(),
        ..Default::default()
    };
    tags_of(format, &mut p.tags);
    for s in v
        .get("streams")
        .and_then(|s| s.as_array())
        .into_iter()
        .flatten()
    {
        let codec = s
            .get("codec_name")
            .and_then(|c| c.as_str())
            .map(str::to_string);
        let attached = s
            .pointer("/disposition/attached_pic")
            .and_then(|a| a.as_i64())
            == Some(1);
        match s.get("codec_type").and_then(|t| t.as_str()) {
            Some("video") if attached => p.cover = true,
            Some("video") if p.vcodec.is_none() => {
                p.vcodec = codec;
                p.width = s.get("width").and_then(|w| w.as_u64()).map(|w| w as u32);
                p.height = s.get("height").and_then(|w| w.as_u64()).map(|w| w as u32);
                let transfer = s
                    .get("color_transfer")
                    .and_then(|c| c.as_str())
                    .unwrap_or("");
                p.hdr = matches!(transfer, "smpte2084" | "arib-std-b67");
                if p.duration.is_none() {
                    p.duration = s.get("duration").and_then(|d| d.as_str()?.parse().ok());
                }
            }
            Some("audio") if p.acodec.is_none() => {
                p.acodec = codec;
                p.channels = s.get("channels").and_then(|c| c.as_u64()).map(|c| c as u32);
                tags_of(s, &mut p.tags);
            }
            Some("subtitle") => {
                let mut t = BTreeMap::new();
                tags_of(s, &mut t);
                p.subtitles.push(
                    t.get("title")
                        .or(t.get("language"))
                        .cloned()
                        .unwrap_or_else(|| "Subtitles".into()),
                );
            }
            _ => {}
        }
    }
    Some(p)
}

/// What a Kodi-style `.nfo` holds that the index uses.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Nfo {
    pub title: Option<String>,
    pub year: Option<u32>,
    pub plot: Option<String>,
    pub genres: Vec<String>,
    pub tmdb: Option<String>,
    pub imdb: Option<String>,
}

/// The text of the first `<tag>…</tag>` (entities decoded).
fn element<'a>(xml: &'a str, tag: &str) -> Vec<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = Vec::new();
    let mut rest: &'a str = xml;
    while let Some(i) = rest.find(&open) {
        let after = &rest[i + open.len()..];
        // `<title>` or `<title attr="…">`, not `<titles>`.
        if !after.starts_with('>') && !after.starts_with(' ') {
            rest = after;
            continue;
        }
        let Some(gt) = after.find('>') else { break };
        let body = &after[gt + 1..];
        let Some(end) = body.find(&close) else { break };
        let text = body[..end]
            .trim()
            .trim_start_matches("<![CDATA[")
            .trim_end_matches("]]>")
            .replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'");
        if !text.is_empty() {
            out.push(text);
        }
        rest = &body[end..];
    }
    out
}

pub fn nfo(xml: &str) -> Nfo {
    let first = |t: &str| element(xml, t).into_iter().next();
    let mut n = Nfo {
        title: first("title"),
        year: first("year")
            .and_then(|y| y.parse().ok())
            .or_else(|| first("premiered").and_then(|d| d.get(..4)?.parse().ok())),
        plot: first("plot").or_else(|| first("outline")),
        genres: element(xml, "genre"),
        tmdb: first("tmdbid"),
        imdb: first("imdbid"),
    };
    // `<uniqueid type="tmdb">603</uniqueid>`.
    for chunk in xml.split("<uniqueid").skip(1) {
        let (attrs, rest) = chunk.split_once('>').unwrap_or(("", ""));
        let value = rest
            .split("</uniqueid>")
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        if attrs.contains("\"tmdb\"") && n.tmdb.is_none() {
            n.tmdb = Some(value);
        } else if attrs.contains("\"imdb\"") && n.imdb.is_none() {
            n.imdb = Some(value);
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ffprobe_json() {
        let v = serde_json::json!({
            "format": { "duration": "5.0", "format_name": "matroska,webm", "tags": { "TITLE": "Clip" } },
            "streams": [
                { "codec_type": "video", "codec_name": "hevc", "width": 3840, "height": 2160, "color_transfer": "smpte2084" },
                { "codec_type": "audio", "codec_name": "eac3", "channels": 6 },
                { "codec_type": "subtitle", "tags": { "language": "eng" } },
                { "codec_type": "video", "codec_name": "mjpeg", "disposition": { "attached_pic": 1 } }
            ]
        });
        let p = parse(&v).unwrap();
        assert_eq!(
            (p.vcodec.as_deref(), p.width, p.hdr, p.channels, p.cover),
            (Some("hevc"), Some(3840), true, Some(6), true)
        );
        assert_eq!(p.tags["title"], "Clip");
        assert_eq!(p.subtitles, ["eng"]);
    }

    #[test]
    fn reads_nfo() {
        let n = nfo(
            r#"<?xml version="1.0"?><movie><title>Blade Runner</title><originaltitle>x</originaltitle><year>1982</year>
            <plot>A blade runner &amp; a replicant.</plot><genre>Sci-Fi</genre><genre>Noir</genre>
            <uniqueid type="tmdb" default="true">78</uniqueid></movie>"#,
        );
        assert_eq!(n.title.as_deref(), Some("Blade Runner"));
        assert_eq!(n.year, Some(1982));
        assert_eq!(n.plot.as_deref(), Some("A blade runner & a replicant."));
        assert_eq!(n.genres, ["Sci-Fi", "Noir"]);
        assert_eq!(n.tmdb.as_deref(), Some("78"));
    }
}
