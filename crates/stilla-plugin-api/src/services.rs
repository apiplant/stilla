//! Media services any plugin can add (doc 19): **metadata providers**
//! (titles, plots, posters, episodes from TVmaze, Wikidata, MusicBrainz,
//! TMDB…) and **downloaders** (a link, the Internet Archive, yt-dlp…).
//!
//! A service says whether it needs an API key (`KeyNeed`); the workspace's
//! key, if any, arrives in [`ServiceCtx`] with an HTTP client that caches
//! responses on disk and keeps to each host's rate limit, so services stay
//! a few lines of request building and JSON reading.

use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use stilla_core::{Error, Result};

pub type BoxFut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyNeed {
    /// Works as is.
    None,
    /// Works without; a key gives more (higher limits, more results).
    Optional,
    /// Does nothing until a key is set.
    Required,
}

/// What a service is, for its settings page.
#[derive(Debug, Clone, Serialize)]
pub struct ServiceInfo {
    /// `[a-z0-9-]+`, unique among services.
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// The item kinds it knows: `movie`, `show`, `album`, `artist`, `game`,
    /// `video`, `audio`, `file`.
    pub kinds: Vec<&'static str>,
    pub key: KeyNeed,
    /// Where to get a key, when it takes one.
    pub key_help: &'static str,
    pub homepage: &'static str,
    /// Off until someone turns it on (for services with side effects or
    /// that need setup).
    pub default_enabled: bool,
}

/// Everything a service call gets.
#[derive(Clone)]
pub struct ServiceCtx {
    pub http: reqwest::Client,
    /// The workspace's key for this service, when it has one.
    pub key: Option<String>,
    /// Preferred language (`en`, `it`…).
    pub language: String,
    /// yt-dlp's sign-in options, shared by every service that runs it.
    pub ytdlp: YtDlpConfig,
    cache: Option<PathBuf>,
}

/// How yt-dlp should authenticate when a site asks it to sign in.
///
/// The options live on the `ytdlp` service (`p_service_settings.config`) and
/// are used wherever Stilla spawns yt-dlp: downloads, YouTube metadata and
/// the matching plugin. A cookies file wins over a browser.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct YtDlpConfig {
    /// A Netscape `cookies.txt` on the server (`--cookies`).
    pub cookies: Option<String>,
    /// A browser yt-dlp reads cookies from (`--cookies-from-browser`), like
    /// `firefox`, `chrome` or `chrome:Default`.
    pub cookies_from_browser: Option<String>,
}

impl YtDlpConfig {
    /// Read the options from a service's JSON config, ignoring anything odd.
    pub fn from_config(v: &serde_json::Value) -> Self {
        serde_json::from_value(v.clone()).unwrap_or_default()
    }

    /// The arguments that make an authenticated request, in yt-dlp's order.
    pub fn args(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(c) = self
            .cookies
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
        {
            out.push("--cookies".into());
            out.push(c.to_string());
        } else if let Some(b) = self
            .cookies_from_browser
            .as_deref()
            .map(str::trim)
            .filter(|b| !b.is_empty())
        {
            out.push("--cookies-from-browser".into());
            out.push(b.to_string());
        }
        out
    }

    /// Whether anything would be passed to yt-dlp.
    pub fn is_set(&self) -> bool {
        !self.args().is_empty()
    }
}

/// One request per host per interval (MusicBrainz asks for 1/s).
static LAST: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Default::default);

fn host_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .unwrap_or("")
        .to_string()
}

/// The User-Agent services see: the software, never the person.
pub const USER_AGENT: &str = concat!(
    "Stilla/",
    env!("CARGO_PKG_VERSION"),
    " (self-hosted media server; https://github.com/stilla-app)"
);

impl ServiceCtx {
    pub fn new(key: Option<String>, language: &str, cache: Option<PathBuf>) -> ServiceCtx {
        ServiceCtx {
            http: http_client(),
            key,
            language: language.to_string(),
            ytdlp: YtDlpConfig::default(),
            cache,
        }
    }

    /// Carry the workspace's yt-dlp sign-in options into the call.
    pub fn with_ytdlp(mut self, ytdlp: YtDlpConfig) -> ServiceCtx {
        self.ytdlp = ytdlp;
        self
    }

    async fn wait_turn(&self, url: &str, every: Duration) {
        let host = host_of(url);
        loop {
            let wait = {
                let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
                let now = Instant::now();
                match last.get(&host) {
                    Some(t) if now.duration_since(*t) < every => every - now.duration_since(*t),
                    _ => {
                        last.insert(host.clone(), now);
                        return;
                    }
                }
            };
            tokio::time::sleep(wait).await;
        }
    }

    /// GET text (an HTML index…), cached and rate-limited like [`Self::json`].
    pub async fn text(&self, url: &str, ttl: Duration, every: Duration) -> Result<String> {
        let file = self
            .cache
            .as_ref()
            .map(|d| d.join(format!("{}.txt", blake3::hash(url.as_bytes()).to_hex())));
        if let Some(f) = &file
            && let Ok(meta) = tokio::fs::metadata(f).await
            && meta
                .modified()
                .ok()
                .and_then(|m| m.elapsed().ok())
                .is_some_and(|age| age < ttl)
            && let Ok(t) = tokio::fs::read_to_string(f).await
        {
            return Ok(t);
        }
        self.wait_turn(url, every).await;
        let res = self.http.get(url).send().await.map_err(net)?;
        if !res.status().is_success() {
            return Err(Error::Io(std::io::Error::other(format!(
                "{} answered {}",
                host_of(url),
                res.status()
            ))));
        }
        let t = res.text().await.map_err(net)?;
        if let Some(f) = &file {
            if let Some(dir) = f.parent() {
                let _ = tokio::fs::create_dir_all(dir).await;
            }
            let _ = tokio::fs::write(f, &t).await;
        }
        Ok(t)
    }

    /// GET JSON, cached for `ttl` (by URL; keys in the URL are part of it),
    /// at most one request per `every` to the same host.
    pub async fn json(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        ttl: Duration,
        every: Duration,
    ) -> Result<serde_json::Value> {
        let file = self
            .cache
            .as_ref()
            .map(|d| d.join(format!("{}.json", blake3::hash(url.as_bytes()).to_hex())));
        if let Some(f) = &file
            && let Ok(meta) = tokio::fs::metadata(f).await
            && meta
                .modified()
                .ok()
                .and_then(|m| m.elapsed().ok())
                .is_some_and(|age| age < ttl)
            && let Ok(bytes) = tokio::fs::read(f).await
            && let Ok(v) = serde_json::from_slice(&bytes)
        {
            return Ok(v);
        }
        self.wait_turn(url, every).await;
        let mut req = self.http.get(url).header("accept", "application/json");
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let res = req.send().await.map_err(net)?;
        let status = res.status();
        if !status.is_success() {
            return Err(match status.as_u16() {
                401 | 403 => Error::Forbidden(format!(
                    "{} refused the request (check the API key)",
                    host_of(url)
                )),
                404 => Error::NotFound(url.to_string()),
                429 => Error::BadRequest(format!(
                    "{} asks us to slow down; try again in a minute",
                    host_of(url)
                )),
                s => Error::Io(std::io::Error::other(format!(
                    "{} answered {s}",
                    host_of(url)
                ))),
            });
        }
        let bytes = res.bytes().await.map_err(net)?;
        let v: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|e| Error::Io(std::io::Error::other(format!("not JSON: {e}"))))?;
        if let Some(f) = &file {
            if let Some(dir) = f.parent() {
                let _ = tokio::fs::create_dir_all(dir).await;
            }
            let _ = tokio::fs::write(f, &bytes).await;
        }
        Ok(v)
    }
}

pub fn http_client() -> reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(30))
                .build()
                .expect("an HTTP client")
        })
        .clone()
}

pub fn net(e: reqwest::Error) -> Error {
    Error::Io(std::io::Error::other(format!("network: {e}")))
}

/// Percent-encode a query value.
pub fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

// --- metadata -----------------------------------------------------------

/// What to look up.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MetaQuery {
    /// movie, show, album, artist, game
    pub kind: String,
    pub title: String,
    pub year: Option<u32>,
    /// For albums.
    pub artist: Option<String>,
    /// For games: the system (`Nintendo - Super Nintendo Entertainment System`, `snes`…).
    pub system: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct MetaCandidate {
    pub provider: String,
    pub id: String,
    pub title: String,
    pub year: Option<u32>,
    /// A line to tell candidates apart ("Film by Ridley Scott").
    pub subtitle: String,
    pub poster: Option<String>,
    /// 0–1: how well it matches the query (set by the host when 0).
    pub score: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct EpisodeMeta {
    pub season: u32,
    pub number: u32,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub overview: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aired: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct MetaDetails {
    pub provider: String,
    pub id: String,
    pub title: String,
    pub year: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub overview: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub genres: Vec<String>,
    /// Image URLs.
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    /// Ids in other databases (`imdb`, `tmdb`, `tvdb`, `musicbrainz`…).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ids: BTreeMap<String, String>,
    /// Cast, director, band members…
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub episodes: Vec<EpisodeMeta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<f32>,
    /// A link to the service's page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

pub trait MetadataProvider: Send + Sync {
    fn info(&self) -> ServiceInfo;
    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        q: &'a MetaQuery,
    ) -> BoxFut<'a, Result<Vec<MetaCandidate>>>;
    fn details<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        kind: &'a str,
        id: &'a str,
    ) -> BoxFut<'a, Result<MetaDetails>>;
}

// --- downloads -----------------------------------------------------------

/// A search result a downloader offers.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DownloadCandidate {
    pub source: String,
    /// What `resolve` takes back.
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    pub thumb: Option<String>,
    pub size: Option<u64>,
    /// movie, show, audio, game, video, file
    pub kind: Option<String>,
    pub year: Option<u32>,
    /// The item's page on the service.
    pub page: Option<String>,
    /// Licence or rights note, shown before downloading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
}

/// How to get one result's files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "via", rename_all = "snake_case")]
pub enum Fetch {
    /// A plain HTTP(S) download into the folder as `name` (with request
    /// headers some hosts want: a referer, cookies from the page).
    Http {
        url: String,
        name: String,
        size: Option<u64>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        headers: Vec<(String, String)>,
    },
    /// An HLS (or DASH) stream saved as one file by ffmpeg.
    Stream { url: String, name: String },
    /// A video and its separate audio track, merged by ffmpeg (Reddit).
    Merge {
        video: String,
        audio: Option<String>,
        name: String,
    },
    /// A program run in the target folder (`{dir}` in an argument is that
    /// folder); whatever files it leaves there are the download. Progress is
    /// read from `NN.N%` in its output.
    Command { program: String, args: Vec<String> },
    /// The downloader does the transfer itself ([`Downloader::fetch_native`]),
    /// given this id.
    Native { id: String },
}

/// Progress for [`Downloader::fetch_native`]: bytes done of a total.
pub type Progress<'a> = &'a (dyn Fn(u64, Option<u64>) + Send + Sync);

pub trait Downloader: Send + Sync {
    fn info(&self) -> ServiceInfo;
    /// Usable here (a program it needs is installed…).
    fn available(&self) -> bool {
        true
    }
    /// Whether it takes this link as input.
    fn handles(&self, link: &str) -> bool {
        let _ = link;
        false
    }
    /// Search by words (empty when it only takes links).
    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        query: &'a str,
        kind: Option<&'a str>,
    ) -> BoxFut<'a, Result<Vec<DownloadCandidate>>> {
        let _ = (ctx, query, kind);
        Box::pin(async { Ok(Vec::new()) })
    }
    /// For [`Fetch::Native`]: download into `dir` (blocking; run on a
    /// worker thread), reporting progress and stopping when `cancel` is set.
    fn fetch_native(
        &self,
        id: &str,
        dir: &std::path::Path,
        progress: Progress<'_>,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<()> {
        let _ = (id, dir, progress, cancel);
        Err(Error::BadRequest(
            "this downloader has no native transfer".into(),
        ))
    }
    /// The files for a search result id, or for a link.
    fn resolve<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        id_or_link: &'a str,
    ) -> BoxFut<'a, Result<Vec<Fetch>>>;
}

// --- subtitles and lyrics ---------------------------------------------------

/// What to find subtitles for.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SubQuery {
    /// `movie`, `episode` or `video`.
    pub kind: String,
    /// The film or show title.
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    /// The OpenSubtitles hash of the file (64-bit checksum of size and
    /// first/last 64 KiB), as 16 hex digits.
    pub hash: Option<String>,
    pub size: Option<u64>,
    /// The file name, for matching releases.
    pub file_name: String,
    /// ISO 639-1 codes, most wanted first.
    pub languages: Vec<String>,
    /// IMDb id (`tt…`) when the item is matched to one.
    pub imdb: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SubCandidate {
    pub provider: String,
    /// What `download` takes back.
    pub id: String,
    /// ISO 639-1.
    pub language: String,
    /// Release name.
    pub name: String,
    pub downloads: Option<u64>,
    /// Matched by the file hash (made for this exact file).
    pub hash_match: bool,
    pub hearing_impaired: bool,
    pub score: f32,
}

pub trait SubtitleProvider: Send + Sync {
    fn info(&self) -> ServiceInfo;
    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        q: &'a SubQuery,
    ) -> BoxFut<'a, Result<Vec<SubCandidate>>>;
    /// The subtitle file: (extension, bytes), e.g. `("srt", …)`.
    fn download<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        id: &'a str,
    ) -> BoxFut<'a, Result<(String, Vec<u8>)>>;
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LyricsQuery {
    pub artist: String,
    pub title: String,
    pub album: Option<String>,
    pub duration: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Lyrics {
    pub provider: String,
    /// LRC text (`[mm:ss.xx] line`).
    pub synced: Option<String>,
    pub plain: Option<String>,
    pub instrumental: bool,
}

pub trait LyricsProvider: Send + Sync {
    fn info(&self) -> ServiceInfo;
    fn find<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        q: &'a LyricsQuery,
    ) -> BoxFut<'a, Result<Option<Lyrics>>>;
}

/// The first file in a ZIP archive with one of these extensions (subtitle
/// sites send archives).
pub fn unzip_first(bytes: &[u8], exts: &[&str]) -> Result<(String, Vec<u8>)> {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| Error::Io(std::io::Error::other(format!("not a ZIP: {e}"))))?;
    for i in 0..z.len() {
        let mut f = z
            .by_index(i)
            .map_err(|e| Error::Io(std::io::Error::other(e.to_string())))?;
        let name = f.name().to_ascii_lowercase();
        if let Some(ext) = exts.iter().find(|e| name.ends_with(&format!(".{e}"))) {
            let mut out = Vec::new();
            f.read_to_end(&mut out).map_err(Error::Io)?;
            return Ok((ext.to_string(), out));
        }
    }
    Err(Error::NotFound("no subtitle file in the archive".into()))
}

// --- server-side fetches ------------------------------------------------

use std::net::IpAddr;

/// Addresses a server-side fetch must not reach (its own network).
pub fn forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            v.is_loopback()
                || v.is_private()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_multicast()
                || v.is_broadcast()
                || v.octets()[0] == 100 && (64..128).contains(&v.octets()[1])
        }
        IpAddr::V6(v) => {
            v.is_loopback()
                || v.is_unspecified()
                || v.is_multicast()
                || (v.segments()[0] & 0xfe00) == 0xfc00
                || (v.segments()[0] & 0xffc0) == 0xfe80
                || v.to_ipv4_mapped()
                    .is_some_and(|m| forbidden_ip(IpAddr::V4(m)))
        }
    }
}

pub fn allow_private() -> bool {
    std::env::var("STILLA_DOWNLOADS_ALLOW_PRIVATE").is_ok_and(|v| v == "1")
}

/// Refuse a URL a server-side fetch must not follow: not http(s), or a
/// host on the server's own network (`STILLA_DOWNLOADS_ALLOW_PRIVATE=1`
/// allows those, for tests and LAN sources).
pub async fn check_public_url(url: &reqwest::Url) -> Result<()> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Error::BadRequest("only http(s) links".into()));
    }
    if allow_private() {
        return Ok(());
    }
    let host = url
        .host_str()
        .ok_or_else(|| Error::BadRequest("no host in the link".into()))?;
    let port = url.port_or_known_default().unwrap_or(443);
    let addrs = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| Error::BadRequest(format!("{host}: {e}")))?;
    for a in addrs {
        if forbidden_ip(a.ip()) {
            return Err(Error::Forbidden(format!(
                "{host} is on the server's own network"
            )));
        }
    }
    Ok(())
}

// --- the registry of services -------------------------------------------

#[derive(Default, Clone)]
pub struct Services {
    pub metadata: Vec<Arc<dyn MetadataProvider>>,
    pub downloaders: Vec<Arc<dyn Downloader>>,
    pub subtitles: Vec<Arc<dyn SubtitleProvider>>,
    pub lyrics: Vec<Arc<dyn LyricsProvider>>,
    pub streaming: Vec<Arc<dyn crate::streaming::StreamingProvider>>,
}

static SERVICES: OnceLock<Services> = OnceLock::new();

pub(crate) fn set_services(s: Services) {
    let _ = SERVICES.set(s);
}

/// Every metadata provider and downloader the plugins added.
pub fn services() -> &'static Services {
    SERVICES.get_or_init(Services::default)
}

/// A file name without path separators or control characters.
pub fn safe_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c == '/' || c == '\\' || c.is_control() || c == ':' {
                '-'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim().trim_matches('.').to_string();
    if s.is_empty() {
        "download".into()
    } else {
        s.chars().take(180).collect()
    }
}

// --- per-workspace settings ------------------------------------------------

/// A service's settings in one workspace.
#[derive(Debug, Clone, Default)]
pub struct ServiceSetting {
    pub enabled: Option<bool>,
    pub position: Option<i64>,
    pub key: Option<String>,
    /// Service-specific options (yt-dlp's cookies, for example).
    pub config: serde_json::Value,
}

pub async fn settings(org: uuid::Uuid) -> HashMap<String, ServiceSetting> {
    let rows = crate::host()
        .files
        .db
        .query(
            "SELECT service, enabled, position, api_key, config FROM p_service_settings WHERE org = $1::uuid",
            &[serde_json::json!(org)],
        )
        .await
        .unwrap_or_default();
    rows.into_iter()
        .filter_map(|r| {
            let config = r["config"]
                .as_object()
                .map(|_| r["config"].clone())
                .unwrap_or_else(|| serde_json::json!({}));
            Some((
                r["service"].as_str()?.to_string(),
                ServiceSetting {
                    enabled: r["enabled"].as_bool(),
                    position: r["position"].as_i64(),
                    key: r["api_key"]
                        .as_str()
                        .filter(|k| !k.is_empty())
                        .map(str::to_string),
                    config,
                },
            ))
        })
        .collect()
}

/// Change some of a service's settings (`None` leaves a field as it is;
/// an empty key clears it).
pub async fn save_setting(
    org: uuid::Uuid,
    service: &str,
    enabled: Option<bool>,
    position: Option<i64>,
    key: Option<&str>,
) -> Result<()> {
    crate::host()
        .files
        .db
        .execute(
            "INSERT INTO p_service_settings (org, service, enabled, position, api_key) VALUES ($1::uuid, $2, $3::boolean, $4::integer, $5) \
             ON CONFLICT (org, service) DO UPDATE SET \
               enabled = coalesce(EXCLUDED.enabled, p_service_settings.enabled), \
               position = coalesce(EXCLUDED.position, p_service_settings.position), \
               api_key = CASE WHEN $6::boolean THEN EXCLUDED.api_key ELSE p_service_settings.api_key END",
            &[
                serde_json::json!(org),
                serde_json::json!(service),
                serde_json::json!(enabled),
                serde_json::json!(position),
                serde_json::json!(key.map(str::trim).filter(|k| !k.is_empty())),
                serde_json::json!(key.is_some()),
            ],
        )
        .await?;
    Ok(())
}

/// Whether a service is usable now in a workspace: on, and keyed if it must be.
pub fn usable(info: &ServiceInfo, s: Option<&ServiceSetting>) -> bool {
    let on = s.and_then(|s| s.enabled).unwrap_or(info.default_enabled);
    on && (info.key != KeyNeed::Required || s.and_then(|s| s.key.as_ref()).is_some())
}

/// Replace a service's options (`config`), leaving its on/off, order and key
/// alone. Used for yt-dlp's sign-in settings.
pub async fn save_config(org: uuid::Uuid, service: &str, config: &serde_json::Value) -> Result<()> {
    crate::host()
        .files
        .db
        .execute(
            "INSERT INTO p_service_settings (org, service, config) VALUES ($1::uuid, $2, $3::jsonb) \
             ON CONFLICT (org, service) DO UPDATE SET config = EXCLUDED.config",
            &[
                serde_json::json!(org),
                serde_json::json!(service),
                serde_json::json!(config),
            ],
        )
        .await?;
    Ok(())
}

/// The yt-dlp sign-in options every service in a workspace shares. They are
/// kept on the `ytdlp` downloader's row: one place to configure, used by
/// downloads and by YouTube metadata.
pub fn ytdlp_config(settings: &HashMap<String, ServiceSetting>) -> YtDlpConfig {
    settings
        .get("ytdlp")
        .map(|s| YtDlpConfig::from_config(&s.config))
        .unwrap_or_default()
}

/// Where a workspace's uploaded `cookies.txt` lives. Only its path is kept in
/// the service settings; the cookies themselves stay on the server.
pub fn ytdlp_cookies_file(org: uuid::Uuid) -> PathBuf {
    crate::host()
        .data_dir
        .join("ytdlp")
        .join(org.to_string())
        .join("cookies.txt")
}

#[cfg(test)]
mod tests {
    #[test]
    fn safe_names() {
        assert_eq!(super::safe_name("../../etc/passwd"), "-..-etc-passwd");
        assert_eq!(super::safe_name("Night: Drive.mkv"), "Night- Drive.mkv");
        assert_eq!(super::safe_name("..."), "download");
    }

    #[test]
    fn ytdlp_auth_args() {
        let mut c = super::YtDlpConfig::default();
        assert!(c.args().is_empty());
        c.cookies_from_browser = Some(" firefox ".into());
        assert_eq!(c.args(), ["--cookies-from-browser", "firefox"]);
        // A cookies file wins over a browser when both are set.
        c.cookies = Some("/data/cookies.txt".into());
        assert_eq!(c.args(), ["--cookies", "/data/cookies.txt"]);
        let v = serde_json::json!({ "cookies_from_browser": "chrome:Default" });
        assert_eq!(
            super::YtDlpConfig::from_config(&v).args(),
            ["--cookies-from-browser", "chrome:Default"]
        );
    }
}
