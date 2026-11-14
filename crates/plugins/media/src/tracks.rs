//! What the player can switch between (doc 19 "Own player UI"): the audio
//! and subtitle streams inside a file, sidecar subtitles and lyrics, and the
//! OpenSubtitles hash that finds subtitles made for this exact file.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AudioStream {
    /// Position among the audio streams (`0:a:N`).
    pub index: usize,
    /// ISO 639-1 when known (`en`), else what the file says.
    pub lang: Option<String>,
    pub title: Option<String>,
    pub codec: String,
    pub channels: Option<u32>,
    pub default: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SubStream {
    /// Position among the subtitle streams (`0:s:N`).
    pub index: usize,
    pub lang: Option<String>,
    pub title: Option<String>,
    pub codec: String,
    /// Text subtitles we can draw; picture ones (PGS, VobSub) are not.
    pub text: bool,
    pub forced: bool,
    pub default: bool,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Streams {
    pub audio: Vec<AudioStream>,
    pub subtitles: Vec<SubStream>,
}

/// ISO 639-2 (what containers carry) to 639-1 for the common languages.
pub fn lang2(code: &str) -> String {
    let c = code.trim().to_ascii_lowercase();
    let two = match c.as_str() {
        "eng" => "en",
        "ita" => "it",
        "fre" | "fra" => "fr",
        "ger" | "deu" => "de",
        "spa" => "es",
        "por" => "pt",
        "dut" | "nld" => "nl",
        "rus" => "ru",
        "jpn" => "ja",
        "chi" | "zho" => "zh",
        "kor" => "ko",
        "ara" => "ar",
        "pol" => "pl",
        "swe" => "sv",
        "nor" | "nob" => "no",
        "dan" => "da",
        "fin" => "fi",
        "gre" | "ell" => "el",
        "tur" => "tr",
        "heb" => "he",
        "hin" => "hi",
        "hun" => "hu",
        "cze" | "ces" => "cs",
        "rum" | "ron" => "ro",
        "ukr" => "uk",
        "slv" => "sl",
        "hrv" => "hr",
        "srp" => "sr",
        "bul" => "bg",
        "tha" => "th",
        "vie" => "vi",
        "ind" => "id",
        "cat" => "ca",
        "pob" => "pt-br",
        _ => return c,
    };
    two.to_string()
}

pub fn parse_streams(v: &serde_json::Value) -> Streams {
    let mut out = Streams::default();
    for s in v["streams"].as_array().into_iter().flatten() {
        let tag = |k: &str| {
            s["tags"]
                .as_object()
                .and_then(|t| t.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)))
                .and_then(|(_, v)| v.as_str())
                .map(str::trim)
                .filter(|v| !v.is_empty() && *v != "und")
                .map(str::to_string)
        };
        let disp = |k: &str| s["disposition"][k].as_i64() == Some(1);
        let codec = s["codec_name"].as_str().unwrap_or("").to_string();
        match s["codec_type"].as_str() {
            Some("audio") => out.audio.push(AudioStream {
                index: out.audio.len(),
                lang: tag("language").map(|l| lang2(&l)),
                title: tag("title"),
                codec,
                channels: s["channels"].as_u64().map(|c| c as u32),
                default: disp("default"),
            }),
            Some("subtitle") => out.subtitles.push(SubStream {
                index: out.subtitles.len(),
                lang: tag("language").map(|l| lang2(&l)),
                title: tag("title"),
                text: !matches!(
                    codec.as_str(),
                    "hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub"
                ),
                codec,
                forced: disp("forced"),
                default: disp("default"),
            }),
            _ => {}
        }
    }
    out
}

pub fn streams(file: &Path) -> Streams {
    let Ok(out) = std::process::Command::new("ffprobe")
        .args(["-v", "quiet", "-print_format", "json", "-show_streams"])
        .arg(file)
        .output()
    else {
        return Streams::default();
    };
    serde_json::from_slice(&out.stdout)
        .map(|v| parse_streams(&v))
        .unwrap_or_default()
}

/// The OpenSubtitles hash: file size plus the 64-bit little-endian sums of
/// the first and last 64 KiB.
pub fn os_hash(file: &Path) -> Option<(String, u64)> {
    const CHUNK: u64 = 65_536;
    let mut f = std::fs::File::open(file).ok()?;
    let size = f.metadata().ok()?.len();
    if size < CHUNK * 2 {
        return None;
    }
    let mut hash = size;
    let mut buf = vec![0u8; CHUNK as usize];
    for at in [0, size - CHUNK] {
        f.seek(SeekFrom::Start(at)).ok()?;
        f.read_exact(&mut buf).ok()?;
        for w in buf.as_chunks::<8>().0 {
            hash = hash.wrapping_add(u64::from_le_bytes(*w));
        }
    }
    Some((format!("{hash:016x}"), size))
}

/// The language a sidecar's name says: `Film.it.srt`, `Film.eng.forced.srt`.
pub fn sidecar_lang(video_stem: &str, sub_name: &str) -> Option<String> {
    let rest = sub_name.strip_prefix(video_stem)?;
    rest.split('.')
        .filter(|p| !p.is_empty())
        .rev()
        .skip(1) // the extension
        .find(|p| {
            (p.len() == 2 || p.len() == 3 || *p == "pt-br")
                && p.chars().all(|c| c.is_ascii_alphabetic() || c == '-')
        })
        .map(lang2)
}

/// Where a downloaded subtitle goes: `<stem>.<lang>.<ext>`, or
/// `<stem>.<lang>.2.<ext>` … when that is taken.
pub fn sidecar_name(video: &Path, lang: &str, ext: &str, taken: impl Fn(&str) -> bool) -> String {
    let stem = video
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "subtitles".into());
    let lang: String = lang
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(8)
        .collect();
    let lang = if lang.is_empty() {
        "und".to_string()
    } else {
        lang
    };
    let first = format!("{stem}.{lang}.{ext}");
    if !taken(&first) {
        return first;
    }
    (2..100)
        .map(|n| format!("{stem}.{lang}.{n}.{ext}"))
        .find(|n| !taken(n))
        .unwrap_or(first)
}

/// Subtitle bytes as UTF-8 (many SRTs are Latin-1 or Windows-1252).
pub fn to_utf8(bytes: &[u8]) -> Vec<u8> {
    let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(bytes);
    match std::str::from_utf8(b) {
        Ok(_) => b.to_vec(),
        // Windows-1252 is a superset of Latin-1 for printable text; the
        // few differing bytes (curly quotes) map to their Unicode letters.
        Err(_) => b
            .iter()
            .map(|&c| match c {
                0x80 => '€',
                0x91 | 0x92 => '\'',
                0x93 | 0x94 => '"',
                0x96 | 0x97 => '-',
                0x85 => '…',
                c => c as char,
            })
            .collect::<String>()
            .into_bytes(),
    }
}

/// SRT to WebVTT: a header, and `.` for `,` in the timings.
pub fn srt_to_vtt(srt: &str) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for line in srt.replace("\r\n", "\n").lines() {
        if line.contains("-->") {
            out.push_str(&line.replace(',', "."));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// Embedded subtitle stream `n` as WebVTT, cached.
pub async fn embedded_vtt(data_dir: &Path, host: &Path, n: usize) -> Option<Vec<u8>> {
    let dir = crate::stream::cache_dir(data_dir).join("subs");
    let file = dir.join(format!("{}-{n}.vtt", crate::stream::key(host)));
    if let Ok(b) = tokio::fs::read(&file).await {
        return Some(b);
    }
    let mut cmd = tokio::process::Command::new("ffmpeg");
    cmd.args(["-v", "error", "-nostdin", "-i"]).arg(host).args([
        "-map",
        &format!("0:s:{n}"),
        "-f",
        "webvtt",
        "pipe:1",
    ]);
    let out = cmd.kill_on_drop(true).output().await.ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    let _ = tokio::fs::create_dir_all(&dir).await;
    let _ = tokio::fs::write(&file, &out.stdout).await;
    Some(out.stdout)
}

/// Lyrics next to a song (`Song.lrc`, `Song.txt`), or in its tags.
pub struct LocalLyrics {
    pub text: String,
    pub synced: bool,
    pub source: &'static str,
}

pub fn is_synced(text: &str) -> bool {
    text.lines()
        .filter(|l| {
            let l = l.trim_start();
            l.starts_with('[')
                && l.as_bytes().get(1).is_some_and(|c| c.is_ascii_digit())
                && l.contains(']')
        })
        .take(3)
        .count()
        >= 3
}

pub fn lrc_path(song: &Path) -> PathBuf {
    song.with_extension("lrc")
}

pub async fn local_lyrics(
    song: &Path,
    tags: &std::collections::BTreeMap<String, String>,
) -> Option<LocalLyrics> {
    for (ext, source) in [("lrc", "file"), ("txt", "file")] {
        if let Ok(b) = tokio::fs::read(song.with_extension(ext)).await {
            let text = String::from_utf8_lossy(&to_utf8(&b)).trim().to_string();
            if !text.is_empty() {
                return Some(LocalLyrics {
                    synced: is_synced(&text),
                    text,
                    source,
                });
            }
        }
    }
    tags.iter()
        .find(|(k, _)| {
            k.as_str() == "lyrics"
                || k.starts_with("lyrics-")
                || k.as_str() == "unsyncedlyrics"
                || k.as_str() == "uslt"
        })
        .map(|(_, v)| LocalLyrics {
            synced: is_synced(v),
            text: v.trim().to_string(),
            source: "tags",
        })
        .filter(|l| !l.text.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_streams() {
        let v = serde_json::json!({ "streams": [
            { "codec_type": "video", "codec_name": "h264" },
            { "codec_type": "audio", "codec_name": "ac3", "channels": 6, "tags": { "language": "eng" }, "disposition": { "default": 1 } },
            { "codec_type": "audio", "codec_name": "aac", "channels": 2, "tags": { "language": "ita", "title": "Commento" } },
            { "codec_type": "subtitle", "codec_name": "subrip", "tags": { "language": "ita" }, "disposition": { "forced": 1 } },
            { "codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle", "tags": { "language": "und" } },
        ]});
        let s = parse_streams(&v);
        assert_eq!(s.audio.len(), 2);
        assert_eq!(s.audio[0].lang.as_deref(), Some("en"));
        assert!(s.audio[0].default);
        assert_eq!(s.audio[1].index, 1);
        assert_eq!(s.audio[1].title.as_deref(), Some("Commento"));
        assert!(s.subtitles[0].text && s.subtitles[0].forced);
        assert_eq!(s.subtitles[1].lang, None);
        assert!(!s.subtitles[1].text);
    }

    #[test]
    fn sidecar_languages_and_names() {
        assert_eq!(sidecar_lang("Film", "Film.it.srt").as_deref(), Some("it"));
        assert_eq!(
            sidecar_lang("Film", "Film.eng.forced.srt").as_deref(),
            Some("en")
        );
        assert_eq!(sidecar_lang("Film", "Film.srt"), None);
        let n = sidecar_name(Path::new("/m/Film.mkv"), "it", "srt", |n| {
            n == "Film.it.srt"
        });
        assert_eq!(n, "Film.it.2.srt");
    }

    #[test]
    fn hashes_like_opensubtitles() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("x.bin");
        std::fs::write(&f, vec![1u8; 200_000]).unwrap();
        let (h, size) = os_hash(&f).unwrap();
        assert_eq!(size, 200_000);
        // size + 2 * 8192 words of 0x0101010101010101
        let want = 200_000u64.wrapping_add(0x0101_0101_0101_0101u64.wrapping_mul(16_384));
        assert_eq!(h, format!("{want:016x}"));
    }

    #[test]
    fn latin1_subtitles_become_utf8() {
        assert_eq!(to_utf8(b"caf\xe9"), "café".as_bytes());
        assert_eq!(to_utf8("già".as_bytes()), "già".as_bytes());
    }

    #[test]
    fn srt_becomes_vtt() {
        let v = srt_to_vtt("1\r\n00:00:01,500 --> 00:00:02,000\r\nHi, there\r\n");
        assert_eq!(v, "WEBVTT\n\n1\n00:00:01.500 --> 00:00:02.000\nHi, there\n");
    }

    #[test]
    fn synced_lyrics() {
        assert!(is_synced("[00:01.00] a\n[00:02.00] b\n[00:03.00] c"));
        assert!(!is_synced("[ar:Someone]\nplain\ntext"));
    }
}
