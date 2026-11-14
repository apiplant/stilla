//! What file and folder names say (doc 19, "file/folder name parsing"):
//! `Blade Runner (1982)`, `Blade.Runner.1982.1080p.BluRay.x264`,
//! `Show S01E02 Title`, `1x02`, `Season 1`, `03 - Track.flac`.

pub const VIDEO: &[&str] = &[
    "mkv", "mp4", "m4v", "mov", "avi", "webm", "wmv", "mpg", "mpeg", "ts", "m2ts", "ogv", "flv",
    "3gp",
];
pub const AUDIO: &[&str] = &[
    "mp3", "flac", "m4a", "aac", "ogg", "oga", "opus", "wav", "wma", "alac", "aiff", "aif",
];
pub const IMAGE: &[&str] = &["jpg", "jpeg", "png", "webp"];

pub fn ext(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && e.len() <= 5 => s,
        _ => name,
    }
}

pub fn is_video(name: &str) -> bool {
    VIDEO.contains(&ext(name).as_str())
}
pub fn is_audio(name: &str) -> bool {
    AUDIO.contains(&ext(name).as_str())
}
pub fn is_image(name: &str) -> bool {
    IMAGE.contains(&ext(name).as_str())
}

/// Release-name noise: everything from the first of these on is dropped.
const NOISE: &[&str] = &[
    "2160p",
    "1080p",
    "1080i",
    "720p",
    "576p",
    "480p",
    "4k",
    "uhd",
    "hdr",
    "hdr10",
    "dv",
    "bluray",
    "blu-ray",
    "bdrip",
    "brrip",
    "webrip",
    "web-dl",
    "webdl",
    "web",
    "hdtv",
    "dvdrip",
    "dvd",
    "remux",
    "x264",
    "x265",
    "h264",
    "h265",
    "hevc",
    "avc",
    "xvid",
    "divx",
    "aac",
    "ac3",
    "dts",
    "atmos",
    "truehd",
    "proper",
    "repack",
    "extended",
    "unrated",
    "directors",
    "imax",
    "multi",
    "subbed",
    "dubbed",
];

/// Words, with `.` and `_` as spaces (but `Mr. Robot` kept when spaced).
fn words(s: &str) -> Vec<String> {
    let spaced = if s.contains(' ') {
        s.replace('_', " ")
    } else {
        s.replace(['.', '_'], " ")
    };
    spaced.split_whitespace().map(str::to_string).collect()
}

fn year_of(w: &str) -> Option<u32> {
    let w = w.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']'));
    (w.len() == 4)
        .then(|| w.parse::<u32>().ok())
        .flatten()
        .filter(|y| (1880..=2100).contains(y))
}

/// A title and year from a film's file or folder name.
pub fn title_year(name: &str) -> (String, Option<u32>) {
    let ws = words(name);
    let mut title = Vec::new();
    let mut year = None;
    for (i, w) in ws.iter().enumerate() {
        let lower = w.to_ascii_lowercase();
        let bare = lower.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']'));
        // A year after at least one word ends the title (`2001 A Space
        // Odyssey (1968)` keeps its leading 2001).
        if i > 0
            && let Some(y) = year_of(w)
        {
            year = Some(y);
            break;
        }
        if NOISE.contains(&bare) || w.starts_with('[') {
            break;
        }
        title.push(w.clone());
    }
    let t = title.join(" ").trim_matches(['-', ' ']).to_string();
    (if t.is_empty() { name.to_string() } else { t }, year)
}

/// An episode in a name: `S01E02`, `s1e2`, `1x02`, `S01E02E03` / `S01E02-E03`.
#[derive(Debug, Clone, PartialEq)]
pub struct Episode {
    pub season: u32,
    pub episode: u32,
    /// The last episode of a multi-episode file.
    pub last: u32,
    /// The show name before the marker (may be empty).
    pub show: String,
    /// The episode title after it (may be empty).
    pub title: String,
}

pub fn episode(name: &str) -> Option<Episode> {
    let ws = words(name);
    for (i, w) in ws.iter().enumerate() {
        let lower = w.to_ascii_lowercase();
        let marker = parse_sxe(&lower).or_else(|| parse_nxn(&lower));
        if let Some((season, episode, last)) = marker {
            let show = ws[..i].join(" ").trim_matches(['-', ' ']).to_string();
            let rest: Vec<&String> = ws[i + 1..]
                .iter()
                .take_while(|w| !NOISE.contains(&w.to_ascii_lowercase().as_str()))
                .collect();
            let title = rest
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(" ")
                .trim_matches(['-', ' '])
                .to_string();
            let (show, _) = if show.is_empty() {
                (show, None)
            } else {
                title_year(&show)
            };
            return Some(Episode {
                season,
                episode,
                last,
                show,
                title,
            });
        }
    }
    None
}

fn digits(s: &str) -> (Option<u32>, &str) {
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    (s[..n].parse().ok(), &s[n..])
}

/// `s01e02`, `s01e02e03`, `s01e02-e03`.
fn parse_sxe(w: &str) -> Option<(u32, u32, u32)> {
    let rest = w.strip_prefix('s')?;
    let (season, rest) = digits(rest);
    let rest = rest.strip_prefix('e')?;
    let (ep, mut rest) = digits(rest);
    let (season, ep) = (season?, ep?);
    let mut last = ep;
    loop {
        let r = rest.strip_prefix('-').unwrap_or(rest);
        let Some(r) = r.strip_prefix('e') else { break };
        let (n, r) = digits(r);
        match n {
            Some(n) => {
                last = n;
                rest = r;
            }
            None => break,
        }
    }
    rest.is_empty().then_some((season, ep, last))
}

/// `1x02`.
fn parse_nxn(w: &str) -> Option<(u32, u32, u32)> {
    let (s, e) = w.split_once('x')?;
    let (s, rest) = digits(s);
    let (e, rest2) = digits(e);
    (rest.is_empty() && rest2.is_empty() && s? < 100).then_some((s?, e?, e?))
}

/// `Season 1`, `S01`, `Specials` (season 0).
pub fn season_folder(name: &str) -> Option<u32> {
    let lower = name.to_ascii_lowercase();
    if lower == "specials" || lower == "extras" {
        return Some(0);
    }
    let rest = lower
        .strip_prefix("season")
        .or_else(|| lower.strip_prefix("series"))
        .or_else(|| lower.strip_prefix("staffel"))
        .or_else(|| lower.strip_prefix("saison"))
        .or_else(|| {
            lower
                .strip_prefix('s')
                .filter(|r| r.chars().all(|c| c.is_ascii_digit()))
        })?;
    let (n, tail) = digits(rest.trim_start_matches([' ', '_', '.', '-']));
    tail.trim().is_empty().then_some(n?)
}

/// A track number and title from `03 - Title`, `1-03 Title`, `03. Title`.
pub fn track(name: &str) -> (Option<u32>, Option<u32>, String) {
    let s = stem(name).trim();
    // Disc-track: `1-03 Title`.
    let (d, rest) = digits(s);
    if let (Some(disc), Some(r)) = (d, rest.strip_prefix('-'))
        && let (Some(t), r2) = digits(r)
        && r2.starts_with(' ')
        && disc < 20
    {
        return (
            Some(disc),
            Some(t),
            r2.trim_start_matches([' ', '-', '.']).trim().to_string(),
        );
    }
    match digits(s) {
        (Some(t), r) if t < 1000 && (r.starts_with([' ', '-', '.', '_'])) => (
            None,
            Some(t),
            r.trim_start_matches([' ', '-', '.', '_'])
                .trim()
                .to_string(),
        ),
        _ => (None, None, s.to_string()),
    }
}

/// Folders inside a film's folder that hold extras, not films.
pub fn is_extras_folder(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "extras"
            | "featurettes"
            | "behind the scenes"
            | "deleted scenes"
            | "interviews"
            | "scenes"
            | "shorts"
            | "trailers"
            | "samples"
            | "sample"
            | "other"
    )
}

/// `Movie-trailer.mkv`, `sample.mkv`.
pub fn is_extra_file(name: &str) -> bool {
    let s = stem(name).to_ascii_lowercase();
    s == "sample"
        || s.ends_with("-trailer")
        || s.ends_with("-sample")
        || s.ends_with(".sample")
        || s == "trailer"
}

/// For sorting: "The Matrix" → "matrix".
pub fn sort_title(title: &str) -> String {
    let lower = title.to_lowercase();
    for article in ["the ", "a ", "an "] {
        if let Some(rest) = lower.strip_prefix(article) {
            return rest.to_string();
        }
    }
    lower
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn films() {
        assert_eq!(
            title_year("Blade Runner (1982)"),
            ("Blade Runner".into(), Some(1982))
        );
        assert_eq!(
            title_year("Blade.Runner.1982.1080p.BluRay.x264-GRP"),
            ("Blade Runner".into(), Some(1982))
        );
        assert_eq!(
            title_year("2001 A Space Odyssey (1968)"),
            ("2001 A Space Odyssey".into(), Some(1968))
        );
        assert_eq!(title_year("Amélie"), ("Amélie".into(), None));
        assert_eq!(
            title_year("The_Third_Man_[1949]"),
            ("The Third Man".into(), Some(1949))
        );
        assert_eq!(title_year("Heat 1080p"), ("Heat".into(), None));
    }

    #[test]
    fn episodes() {
        let e = episode("The.Office.S02E03.The.Dundies.720p").unwrap();
        assert_eq!(
            (e.season, e.episode, e.show.as_str(), e.title.as_str()),
            (2, 3, "The Office", "The Dundies")
        );
        let e = episode("Show - 1x02 - Pilot").unwrap();
        assert_eq!((e.season, e.episode, e.title.as_str()), (1, 2, "Pilot"));
        let e = episode("s03e04e05").unwrap();
        assert_eq!((e.episode, e.last), (4, 5));
        assert_eq!(episode("S01E01-E02 Two parter").unwrap().last, 2);
        assert!(episode("1920x1080 wallpaper").is_none());
        assert!(episode("Blade Runner (1982)").is_none());
    }

    #[test]
    fn seasons_and_tracks() {
        assert_eq!(season_folder("Season 2"), Some(2));
        assert_eq!(season_folder("S03"), Some(3));
        assert_eq!(season_folder("Specials"), Some(0));
        assert_eq!(season_folder("Seasoning"), None);
        assert_eq!(
            track("03 - Paranoid Android.flac"),
            (None, Some(3), "Paranoid Android".into())
        );
        assert_eq!(
            track("1-07 Karma Police.mp3"),
            (Some(1), Some(7), "Karma Police".into())
        );
        assert_eq!(track("Airbag.mp3"), (None, None, "Airbag".into()));
        assert_eq!(sort_title("The Matrix"), "matrix");
    }
}
