//! Public posts from social media, in Rust (a port of what
//! Social-Media-Downloader does with yt-dlp and Instaloader): paste a link to
//! a public post and get its videos and pictures. Each platform has an
//! extractor reading the platform's own public data, as Stilla (its own
//! User-Agent, never a browser's) — no login, no Python:
//!
//! | Platform  | Where the media comes from |
//! |-----------|----------------------------|
//! | X/Twitter | the syndication API embeds use |
//! | Reddit    | its API with your free app id (or the public `.json`); DASH video + audio merged by ffmpeg |
//! | Bluesky   | the public AppView API (pictures, galleries, HLS video) |
//! | Mastodon  | the instance's public status API |
//! | TikTok    | the page's data (videos, photo posts) |
//! | Instagram | the post's public embed page |
//! | Facebook, Threads | the page's OpenGraph video / image |
//!
//! A post with several items (a gallery, a carousel) lists them, so you can
//! pick. A platform that refuses an app is reported as such, not dodged.

use std::f64::consts::PI;
use std::time::Duration;

use serde_json::Value;
use stilla_plugin_api::services::{
    BoxFut, DownloadCandidate, Downloader, Fetch, KeyNeed, ServiceCtx, ServiceInfo, enc, safe_name,
};
use stilla_plugin_api::{Error, Result};

/// One picture or video in a post.
#[derive(Debug, Clone, PartialEq)]
pub struct Media {
    pub fetch: Fetch,
    /// photo, video, gif
    pub kind: &'static str,
    pub thumb: Option<String>,
}

/// What a post holds.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Post {
    pub platform: &'static str,
    pub author: String,
    pub text: String,
    pub media: Vec<Media>,
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn http(url: String, name: String) -> Fetch {
    Fetch::Http {
        url,
        name,
        size: None,
        headers: vec![],
    }
}

fn ext_of(url: &str, default: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    match path.rsplit('.').next().map(str::to_ascii_lowercase) {
        Some(e)
            if e.len() <= 4
                && e.chars().all(|c| c.is_ascii_alphanumeric())
                && path.contains('.')
                && !path.ends_with('/') =>
        {
            e
        }
        _ => default.to_string(),
    }
}

/// A short, safe base name from a post's author and text.
fn base(platform: &str, author: &str, text: &str, id: &str) -> String {
    let words: String = text
        .split_whitespace()
        .filter(|w| !w.starts_with("http"))
        .take(8)
        .collect::<Vec<_>>()
        .join(" ");
    let words: String = words
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_'".contains(*c))
        .take(60)
        .collect();
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut name = format!("{platform} - {author}");
    if !words.trim().is_empty() {
        name.push_str(" - ");
        name.push_str(words.trim());
    }
    name.push_str(&format!(" [{id}]"));
    safe_name(&name)
}

fn numbered(base: &str, i: usize, n: usize, ext: &str) -> String {
    if n > 1 {
        format!("{base} ({}).{ext}", i + 1)
    } else {
        format!("{base}.{ext}")
    }
}

fn path_segments(url: &str) -> (String, Vec<String>) {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let mut parts = rest.split('/');
    let host = parts.next().unwrap_or("").to_ascii_lowercase();
    let host = host
        .trim_start_matches("www.")
        .trim_start_matches("m.")
        .trim_start_matches("mobile.")
        .to_string();
    (
        host,
        parts
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

async fn get_json(ctx: &ServiceCtx, url: &str) -> Result<Value> {
    ctx.json(
        url,
        &[],
        Duration::from_secs(600),
        Duration::from_millis(300),
    )
    .await
}

/// A page, with the cookies it set. Stilla says who it is (its own
/// User-Agent); a platform that refuses that is reported, not dodged.
async fn page(ctx: &ServiceCtx, url: &str) -> Result<(String, String)> {
    let res = ctx
        .http
        .get(url)
        .header("accept-language", "en-US,en;q=0.8")
        .send()
        .await
        .map_err(stilla_plugin_api::services::net)?;
    if !res.status().is_success() {
        return Err(Error::BadRequest(format!(
            "{} answered {} — it may not serve public posts to apps",
            path_segments(url).0,
            res.status()
        )));
    }
    let cookies: Vec<String> = res
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok()?.split(';').next().map(str::to_string))
        .collect();
    let body = res.text().await.map_err(stilla_plugin_api::services::net)?;
    Ok((body, cookies.join("; ")))
}

/// Undo JSON string escapes in text cut out of a page.
fn unescape(s: &str) -> String {
    serde_json::from_str::<String>(&format!("\"{s}\"")).unwrap_or_else(|_| s.replace("\\/", "/"))
}

fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

// --- X / Twitter -----------------------------------------------------------------

/// The token the embed widget sends: `((id / 1e15) * π).toString(36)` without
/// zeros and the point.
pub fn x_token(id: u64) -> String {
    let x = (id as f64 / 1e15) * PI;
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut int = x.trunc() as u64;
    let mut whole = Vec::new();
    loop {
        whole.push(D[(int % 36) as usize]);
        int /= 36;
        if int == 0 {
            break;
        }
    }
    whole.reverse();
    let mut frac = x.fract();
    let mut digits = Vec::new();
    for _ in 0..11 {
        frac *= 36.0;
        let d = frac.trunc() as usize;
        digits.push(D[d.min(35)]);
        frac -= d as f64;
        if frac <= 0.0 {
            break;
        }
    }
    let mut out = String::from_utf8(whole).unwrap_or_default();
    out.push_str(&String::from_utf8(digits).unwrap_or_default());
    out.replace('0', "")
}

pub fn x_post(v: &Value, id: &str) -> Post {
    let author = s(&v["user"]["screen_name"]);
    let text = s(&v["text"]);
    let b = base("X", &author, &text, id);
    let details = v["mediaDetails"].as_array().cloned().unwrap_or_default();
    let n = details.len();
    let media = details
        .iter()
        .enumerate()
        .filter_map(|(i, m)| match m["type"].as_str()? {
            "photo" => {
                let url = s(&m["media_url_https"]);
                let ext = ext_of(&url, "jpg");
                // The original size.
                let full = format!("{}?name=orig", url.split('?').next().unwrap_or(&url));
                Some(Media {
                    fetch: http(full, numbered(&b, i, n, &ext)),
                    kind: "photo",
                    thumb: Some(url),
                })
            }
            "video" | "animated_gif" => {
                let best = m["video_info"]["variants"]
                    .as_array()?
                    .iter()
                    .filter(|v| v["content_type"] == "video/mp4")
                    .max_by_key(|v| v["bitrate"].as_u64().unwrap_or(0))?;
                Some(Media {
                    fetch: http(s(&best["url"]), numbered(&b, i, n, "mp4")),
                    kind: if m["type"] == "video" { "video" } else { "gif" },
                    thumb: m["media_url_https"].as_str().map(str::to_string),
                })
            }
            _ => None,
        })
        .collect();
    Post {
        platform: "X",
        author,
        text,
        media,
    }
}

async fn x(ctx: &ServiceCtx, id: &str) -> Result<Post> {
    let n: u64 = id
        .parse()
        .map_err(|_| Error::BadRequest("not a post link".into()))?;
    let url = format!(
        "https://cdn.syndication.twimg.com/tweet-result?id={id}&lang=en&token={}",
        x_token(n)
    );
    let v = get_json(ctx, &url).await.map_err(|e| {
        Error::BadRequest(format!(
            "X did not give the post (private, deleted or age-restricted?): {e}"
        ))
    })?;
    Ok(x_post(&v, id))
}

// --- Reddit ---------------------------------------------------------------------

pub fn reddit_post(v: &Value) -> Post {
    let d = &v[0]["data"]["children"][0]["data"];
    // A crosspost carries its media in the original.
    let d = if d["crosspost_parent_list"][0].is_object()
        && !d["is_video"].as_bool().unwrap_or(false)
        && d["media_metadata"].is_null()
    {
        &d["crosspost_parent_list"][0]
    } else {
        d
    };
    let id = s(&d["id"]);
    let author = format!("r-{}", s(&d["subreddit"]));
    let text = s(&d["title"]);
    let b = base("Reddit", &author, &text, &id);
    let mut media = Vec::new();
    let video = &d["secure_media"]["reddit_video"];
    if d["is_video"].as_bool() == Some(true) && video.is_object() {
        let fallback = s(&video["fallback_url"]);
        let root = fallback.split("/DASH_").next().unwrap_or("").to_string();
        let audio = (video["has_audio"].as_bool() != Some(false) && !root.is_empty())
            .then(|| format!("{root}/DASH_AUDIO_128.mp4"));
        media.push(Media {
            fetch: Fetch::Merge {
                video: fallback.split('?').next().unwrap_or(&fallback).to_string(),
                audio,
                name: format!("{b}.mp4"),
            },
            kind: "video",
            thumb: d["thumbnail"]
                .as_str()
                .filter(|t| t.starts_with("http"))
                .map(str::to_string),
        });
    } else if let Some(items) = d["gallery_data"]["items"].as_array() {
        let n = items.len();
        for (i, it) in items.iter().enumerate() {
            let m = &d["media_metadata"][s(&it["media_id"])];
            let url = m["s"]["u"]
                .as_str()
                .or(m["s"]["gif"].as_str())
                .map(html_unescape);
            if let Some(url) = url {
                let ext = match s(&m["m"]).as_str() {
                    "image/png" => "png",
                    "image/gif" => "gif",
                    _ => "jpg",
                };
                media.push(Media {
                    fetch: http(url.clone(), numbered(&b, i, n, ext)),
                    kind: "photo",
                    thumb: Some(url),
                });
            }
        }
    } else if let Some(mp4) = d["preview"]["images"][0]["variants"]["mp4"]["source"]["url"].as_str()
    {
        media.push(Media {
            fetch: http(html_unescape(mp4), format!("{b}.mp4")),
            kind: "gif",
            thumb: None,
        });
    } else {
        let url = s(&d["url_overridden_by_dest"]);
        let ext = ext_of(&url, "");
        if ["jpg", "jpeg", "png", "gif", "webp", "mp4"].contains(&ext.as_str()) {
            media.push(Media {
                fetch: http(url.clone(), format!("{b}.{ext}")),
                kind: if ext == "mp4" { "video" } else { "photo" },
                thumb: Some(url),
            });
        }
    }
    Post {
        platform: "Reddit",
        author,
        text,
        media,
    }
}

/// Reddit's API with an "installed app" id (application-only OAuth, as
/// Reddit asks of apps); without one, the public JSON, which Reddit may
/// refuse.
async fn reddit(ctx: &ServiceCtx, id: &str) -> Result<Post> {
    if let Some(app) = ctx.key.as_deref().filter(|k| !k.trim().is_empty()) {
        let token = reddit_token(ctx, app.trim()).await?;
        let res = ctx
            .http
            .get(format!(
                "https://oauth.reddit.com/comments/{}?raw_json=1",
                enc(id)
            ))
            .bearer_auth(token)
            .send()
            .await
            .map_err(stilla_plugin_api::services::net)?;
        if !res.status().is_success() {
            return Err(Error::BadRequest(format!(
                "Reddit answered {}",
                res.status()
            )));
        }
        let v: Value = res.json().await.map_err(stilla_plugin_api::services::net)?;
        return Ok(reddit_post(&v));
    }
    match get_json(ctx, &format!("https://www.reddit.com/comments/{}.json?raw_json=1", enc(id))).await {
        Ok(v) => Ok(reddit_post(&v)),
        Err(_) => Err(Error::BadRequest(
            "Reddit refused an anonymous request. Add a Reddit app id under Sources → Social media \
             (reddit.com/prefs/apps → create an \"installed app\" → the id under its name)."
                .into(),
        )),
    }
}

/// An application-only token, kept until it expires.
async fn reddit_token(ctx: &ServiceCtx, app: &str) -> Result<String> {
    static TOKENS: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashMap<String, (String, std::time::Instant)>>,
    > = std::sync::LazyLock::new(Default::default);
    if let Some((t, until)) = TOKENS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(app)
        .cloned()
        && until > std::time::Instant::now()
    {
        return Ok(t);
    }
    let res = ctx
        .http
        .post("https://www.reddit.com/api/v1/access_token")
        .basic_auth(app, Some(""))
        .form(&[
            (
                "grant_type",
                "https://oauth.reddit.com/grants/installed_client",
            ),
            ("device_id", "DO_NOT_TRACK_THIS_DEVICE"),
        ])
        .send()
        .await
        .map_err(stilla_plugin_api::services::net)?;
    if !res.status().is_success() {
        return Err(Error::BadRequest(format!(
            "Reddit refused the app id ({})",
            res.status()
        )));
    }
    let v: Value = res.json().await.map_err(stilla_plugin_api::services::net)?;
    let token = s(&v["access_token"]);
    if token.is_empty() {
        return Err(Error::BadRequest(
            "Reddit gave no token for that app id".into(),
        ));
    }
    let ttl = v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(120);
    TOKENS.lock().unwrap_or_else(|e| e.into_inner()).insert(
        app.to_string(),
        (
            token.clone(),
            std::time::Instant::now() + Duration::from_secs(ttl),
        ),
    );
    Ok(token)
}

// --- Bluesky ----------------------------------------------------------------------

const BSKY: &str = "https://public.api.bsky.app/xrpc";

pub fn bsky_media(embed: &Value, b: &str) -> Vec<Media> {
    let embed = if embed["media"].is_object() {
        &embed["media"]
    } else {
        embed
    };
    let mut out = Vec::new();
    match embed["$type"].as_str().unwrap_or("") {
        "app.bsky.embed.images#view" => {
            let imgs = embed["images"].as_array().cloned().unwrap_or_default();
            let n = imgs.len();
            for (i, im) in imgs.iter().enumerate() {
                let url = s(&im["fullsize"]);
                out.push(Media {
                    fetch: http(url.clone(), numbered(b, i, n, "jpg")),
                    kind: "photo",
                    thumb: im["thumb"].as_str().map(str::to_string),
                });
            }
        }
        // Up to ten pictures or videos in a carousel.
        "app.bsky.embed.gallery#view" => {
            let items = embed["items"].as_array().cloned().unwrap_or_default();
            let n = items.len();
            for (i, it) in items.iter().enumerate() {
                if let Some(playlist) = it["playlist"].as_str() {
                    out.push(Media {
                        fetch: Fetch::Stream {
                            url: playlist.to_string(),
                            name: numbered(b, i, n, "mp4"),
                        },
                        kind: "video",
                        thumb: it["thumbnail"].as_str().map(str::to_string),
                    });
                } else if let Some(full) = it["fullsize"].as_str() {
                    out.push(Media {
                        fetch: http(full.to_string(), numbered(b, i, n, "jpg")),
                        kind: "photo",
                        thumb: it["thumbnail"].as_str().map(str::to_string),
                    });
                }
            }
        }
        "app.bsky.embed.video#view" => out.push(Media {
            fetch: Fetch::Stream {
                url: s(&embed["playlist"]),
                name: format!("{b}.mp4"),
            },
            kind: "video",
            thumb: embed["thumbnail"].as_str().map(str::to_string),
        }),
        _ => {}
    }
    out
}

async fn bluesky(ctx: &ServiceCtx, handle: &str, rkey: &str) -> Result<Post> {
    let did = if handle.starts_with("did:") {
        handle.to_string()
    } else {
        let v = get_json(
            ctx,
            &format!(
                "{BSKY}/com.atproto.identity.resolveHandle?handle={}",
                enc(handle)
            ),
        )
        .await?;
        s(&v["did"])
    };
    let uri = format!("at://{did}/app.bsky.feed.post/{rkey}");
    let v = get_json(
        ctx,
        &format!(
            "{BSKY}/app.bsky.feed.getPostThread?depth=0&uri={}",
            enc(&uri)
        ),
    )
    .await?;
    let post = &v["thread"]["post"];
    let author = s(&post["author"]["handle"]);
    let text = s(&post["record"]["text"]);
    let b = base("Bluesky", &author, &text, rkey);
    Ok(Post {
        platform: "Bluesky",
        media: bsky_media(&post["embed"], &b),
        author,
        text,
    })
}

// --- Mastodon ---------------------------------------------------------------------

pub fn mastodon_post(v: &Value) -> Post {
    let author = s(&v["account"]["acct"]);
    let text = strip_tags(&s(&v["content"]));
    let id = s(&v["id"]);
    let b = base("Mastodon", &author, &text, &id);
    let atts: Vec<(String, &'static str, Option<String>)> = v["media_attachments"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let kind = match a["type"].as_str()? {
                "image" => "photo",
                "gifv" => "gif",
                "video" | "audio" => "video",
                _ => return None,
            };
            Some((
                a["url"].as_str()?.to_string(),
                kind,
                a["preview_url"].as_str().map(str::to_string),
            ))
        })
        .collect();
    let n = atts.len();
    let media = atts
        .into_iter()
        .enumerate()
        .map(|(i, (url, kind, thumb))| {
            let ext = ext_of(&url, if kind == "photo" { "jpg" } else { "mp4" });
            Media {
                fetch: http(url, numbered(&b, i, n, &ext)),
                kind,
                thumb,
            }
        })
        .collect();
    Post {
        platform: "Mastodon",
        author,
        text,
        media,
    }
}

fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' => {
                tag = false;
                out.push(' ');
            }
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    html_unescape(&out)
}

// --- TikTok -------------------------------------------------------------------------

/// The JSON a TikTok page carries (`__UNIVERSAL_DATA_FOR_REHYDRATION__`).
pub fn tiktok_post(html: &str, cookies: &str) -> Result<Post> {
    let marker = "id=\"__UNIVERSAL_DATA_FOR_REHYDRATION__\"";
    let start = html.find(marker).ok_or_else(|| {
        Error::BadRequest(
            "TikTok did not send the post's data (private, removed or blocked)".into(),
        )
    })?;
    let rest = &html[start..];
    let json_start = rest.find('>').map(|i| i + 1).unwrap_or(0);
    let json_end = rest.find("</script>").unwrap_or(rest.len());
    let v: Value = serde_json::from_str(&rest[json_start..json_end])
        .map_err(|e| Error::BadRequest(format!("TikTok page data: {e}")))?;
    let item = &v["__DEFAULT_SCOPE__"]["webapp.video-detail"]["itemInfo"]["itemStruct"];
    if !item.is_object() {
        return Err(Error::BadRequest(
            "TikTok did not include the post (private or removed?)".into(),
        ));
    }
    let id = s(&item["id"]);
    let author = s(&item["author"]["uniqueId"]);
    let text = s(&item["desc"]);
    let b = base("TikTok", &author, &text, &id);
    let headers = vec![
        ("referer".to_string(), "https://www.tiktok.com/".to_string()),
        ("cookie".to_string(), cookies.to_string()),
    ];
    let mut media = Vec::new();
    if let Some(images) = item["imagePost"]["images"].as_array() {
        let n = images.len();
        for (i, im) in images.iter().enumerate() {
            if let Some(url) = im["imageURL"]["urlList"][0].as_str() {
                media.push(Media {
                    fetch: Fetch::Http {
                        url: url.to_string(),
                        name: numbered(&b, i, n, "jpg"),
                        size: None,
                        headers: headers.clone(),
                    },
                    kind: "photo",
                    thumb: Some(url.to_string()),
                });
            }
        }
    } else {
        let url = item["video"]["playAddr"]
            .as_str()
            .filter(|u| !u.is_empty())
            .or(item["video"]["downloadAddr"].as_str())
            .unwrap_or("");
        if !url.is_empty() {
            media.push(Media {
                fetch: Fetch::Http {
                    url: url.to_string(),
                    name: format!("{b}.mp4"),
                    size: None,
                    headers,
                },
                kind: "video",
                thumb: item["video"]["cover"].as_str().map(str::to_string),
            });
        }
    }
    Ok(Post {
        platform: "TikTok",
        author,
        text,
        media,
    })
}

// --- Instagram -----------------------------------------------------------------------

/// A public post's embed page: the video URL in its data, or the picture.
pub fn instagram_post(html: &str, code: &str) -> Post {
    let b = base("Instagram", "post", "", code);
    let mut media = Vec::new();
    if let Some(i) = html
        .find("\\\"video_url\\\":\\\"")
        .map(|i| i + 16)
        .or_else(|| html.find("\"video_url\":\"").map(|i| i + 13))
    {
        let rest = &html[i..];
        let raw = rest[..rest.find('"').unwrap_or(rest.len())].trim_end_matches('\\');
        // Escaped two or three times (JSON in a JS string in JSON): undo
        // escapes until none are left.
        let mut url = raw.to_string();
        for _ in 0..4 {
            if !url.contains('\\') {
                break;
            }
            url = unescape(&url);
        }
        if url.starts_with("http") {
            media.push(Media {
                fetch: http(url, format!("{b}.mp4")),
                kind: "video",
                thumb: None,
            });
        }
    }
    if media.is_empty() {
        // `<img class="EmbeddedMediaImage" … src="…">`
        for chunk in html.split("EmbeddedMediaImage").skip(1).take(1) {
            if let Some(src) = chunk
                .split("src=\"")
                .nth(1)
                .and_then(|r| r.split('"').next())
            {
                let url = html_unescape(src);
                media.push(Media {
                    fetch: http(url.clone(), format!("{b}.jpg")),
                    kind: "photo",
                    thumb: Some(url),
                });
            }
        }
    }
    let author = html
        .split("class=\"UsernameText\">")
        .nth(1)
        .and_then(|r| r.split('<').next())
        .unwrap_or("")
        .to_string();
    let mut post = Post {
        platform: "Instagram",
        author: author.clone(),
        text: String::new(),
        media,
    };
    if !author.is_empty() {
        let b2 = base("Instagram", &author, "", code);
        for m in &mut post.media {
            if let Fetch::Http { name, .. } = &mut m.fetch {
                *name = name.replacen(&b, &b2, 1);
            }
        }
    }
    post
}

// --- OpenGraph (Facebook, Threads, and other pages) -----------------------------------

pub fn og_post(html: &str, platform: &'static str, url: &str) -> Post {
    let meta = |prop: &str| -> Option<String> {
        for tag in html.split("<meta").skip(1) {
            let tag = tag.split('>').next().unwrap_or("");
            if tag.contains(&format!("property=\"{prop}\""))
                || tag.contains(&format!("name=\"{prop}\""))
            {
                return tag
                    .split("content=\"")
                    .nth(1)
                    .and_then(|r| r.split('"').next())
                    .map(html_unescape);
            }
        }
        None
    };
    // Facebook keeps its best video URL in the page data.
    let fb_video = [
        "\"browser_native_hd_url\":\"",
        "\"playable_url_quality_hd\":\"",
        "\"browser_native_sd_url\":\"",
        "\"playable_url\":\"",
    ]
    .iter()
    .find_map(|k| {
        let i = html.find(k)? + k.len();
        let rest = &html[i..];
        let end = rest.find('"')?;
        Some(unescape(&rest[..end]))
    })
    .filter(|u| u.starts_with("http"));
    let title = meta("og:title").unwrap_or_default();
    let (_, segs) = path_segments(url);
    let id = segs.last().cloned().unwrap_or_default();
    let b = base(
        platform,
        platform,
        &title,
        &id.chars().take(24).collect::<String>(),
    );
    let mut media = Vec::new();
    if let Some(v) = fb_video
        .or_else(|| meta("og:video:secure_url"))
        .or_else(|| meta("og:video:url"))
        .or_else(|| meta("og:video"))
    {
        media.push(Media {
            fetch: http(v, format!("{b}.mp4")),
            kind: "video",
            thumb: meta("og:image"),
        });
    } else if let Some(img) = meta("og:image") {
        let ext = ext_of(&img, "jpg");
        media.push(Media {
            fetch: http(img.clone(), format!("{b}.{ext}")),
            kind: "photo",
            thumb: Some(img),
        });
    }
    Post {
        platform,
        author: String::new(),
        text: title,
        media,
    }
}

// --- which extractor ------------------------------------------------------------------

#[derive(Debug, PartialEq)]
pub enum Target {
    X(String),
    Reddit(String),
    Bluesky(String, String),
    Mastodon(String, String),
    TikTok(String),
    Instagram(String),
    OpenGraph(&'static str),
}

pub fn target(url: &str) -> Option<Target> {
    let (host, segs) = path_segments(url);
    let seg = |i: usize| segs.get(i).map(String::as_str).unwrap_or("");
    match host.as_str() {
        "x.com" | "twitter.com" | "fxtwitter.com" | "vxtwitter.com" | "fixupx.com" => {
            let i = segs.iter().position(|s| s == "status")?;
            let id: String = seg(i + 1)
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            (!id.is_empty()).then_some(Target::X(id))
        }
        "reddit.com" | "old.reddit.com" | "new.reddit.com" => {
            let i = segs.iter().position(|s| s == "comments")?;
            Some(Target::Reddit(seg(i + 1).to_string()))
                .filter(|t| !matches!(t, Target::Reddit(s) if s.is_empty()))
        }
        "redd.it" => Some(Target::Reddit(seg(0).to_string())),
        "bsky.app" if seg(0) == "profile" && seg(2) == "post" => {
            Some(Target::Bluesky(seg(1).to_string(), seg(3).to_string()))
        }
        "tiktok.com" | "vm.tiktok.com" | "vt.tiktok.com" => Some(Target::TikTok(url.to_string())),
        "instagram.com"
            if matches!(seg(0), "p" | "reel" | "reels" | "tv") && !seg(1).is_empty() =>
        {
            Some(Target::Instagram(seg(1).to_string()))
        }
        "facebook.com" | "fb.watch" | "fb.com" => Some(Target::OpenGraph("Facebook")),
        "threads.net" | "threads.com" => Some(Target::OpenGraph("Threads")),
        _ => {
            // Mastodon and friends: https://instance/@user/123456.
            if seg(0).starts_with('@')
                && !seg(1).is_empty()
                && seg(1).chars().all(|c| c.is_ascii_digit())
            {
                return Some(Target::Mastodon(host, seg(1).to_string()));
            }
            None
        }
    }
}

pub async fn extract(ctx: &ServiceCtx, url: &str) -> Result<Post> {
    let t = target(url)
        .ok_or_else(|| Error::BadRequest("not a post link this downloader knows".into()))?;
    let post = match t {
        Target::X(id) => x(ctx, &id).await?,
        Target::Reddit(id) => reddit(ctx, &id).await?,
        Target::Bluesky(handle, rkey) => bluesky(ctx, &handle, &rkey).await?,
        Target::Mastodon(host, id) => {
            let v = get_json(ctx, &format!("https://{host}/api/v1/statuses/{}", enc(&id))).await?;
            mastodon_post(&v)
        }
        Target::TikTok(u) => {
            let (html, cookies) = page(ctx, &u).await?;
            tiktok_post(&html, &cookies)?
        }
        Target::Instagram(code) => {
            let (html, _) = page(
                ctx,
                &format!(
                    "https://www.instagram.com/p/{}/embed/captioned/",
                    enc(&code)
                ),
            )
            .await?;
            instagram_post(&html, &code)
        }
        Target::OpenGraph(platform) => {
            let (html, _) = page(ctx, url).await?;
            og_post(&html, platform, url)
        }
    };
    if post.media.is_empty() {
        return Err(Error::NotFound(format!(
            "{}: no pictures or videos in that post (or it is not public)",
            post.platform
        )));
    }
    Ok(post)
}

// --- the downloader ---------------------------------------------------------------

pub struct Social;

/// `link` (everything) or `link#n` (one item).
fn split(id: &str) -> (&str, Option<usize>) {
    match id.rsplit_once("#stilla-item=") {
        Some((link, n)) => (link, n.parse().ok()),
        None => (id, None),
    }
}

fn name_of(f: &Fetch) -> String {
    match f {
        Fetch::Http { name, .. } | Fetch::Stream { name, .. } | Fetch::Merge { name, .. } => {
            name.clone()
        }
        _ => String::new(),
    }
}

impl Downloader for Social {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "social",
            name: "Social media",
            description: "Videos and pictures from public posts: X, Reddit, Bluesky, Mastodon, TikTok, Instagram, Facebook, Threads. Paste the post's link.",
            kinds: vec!["video", "file"],
            key: KeyNeed::Optional,
            key_help: "Only for Reddit, which may refuse anonymous apps: at reddit.com/prefs/apps create an \"installed app\" and paste the id shown under its name.",
            homepage: "",
            default_enabled: true,
        }
    }
    fn handles(&self, link: &str) -> bool {
        target(link).is_some()
    }
    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        query: &'a str,
        _kind: Option<&'a str>,
    ) -> BoxFut<'a, Result<Vec<DownloadCandidate>>> {
        Box::pin(async move {
            if target(query).is_none() {
                return Ok(vec![]);
            }
            let post = extract(ctx, query.trim()).await?;
            let mut out = Vec::new();
            if post.media.len() > 1 {
                out.push(DownloadCandidate {
                    source: "social".into(),
                    id: query.trim().to_string(),
                    title: format!("All {} items", post.media.len()),
                    subtitle: format!("{} · {}", post.platform, post.author),
                    thumb: post.media[0].thumb.clone(),
                    kind: Some("file".into()),
                    page: Some(query.to_string()),
                    ..Default::default()
                });
            }
            for (i, m) in post.media.iter().enumerate() {
                out.push(DownloadCandidate {
                    source: "social".into(),
                    id: format!("{}#stilla-item={i}", query.trim()),
                    title: name_of(&m.fetch),
                    subtitle: format!(
                        "{} {} · {}",
                        post.platform,
                        m.kind,
                        post.text.chars().take(80).collect::<String>()
                    ),
                    thumb: m.thumb.clone(),
                    kind: Some(if m.kind == "photo" { "file" } else { "video" }.into()),
                    page: Some(query.to_string()),
                    ..Default::default()
                });
            }
            Ok(out)
        })
    }
    fn resolve<'a>(&'a self, ctx: &'a ServiceCtx, id: &'a str) -> BoxFut<'a, Result<Vec<Fetch>>> {
        Box::pin(async move {
            let (link, which) = split(id);
            let post = extract(ctx, link).await?;
            let mut media: Vec<Fetch> = post.media.into_iter().map(|m| m.fetch).collect();
            if let Some(i) = which {
                if i >= media.len() {
                    return Err(Error::NotFound("that item is no longer in the post".into()));
                }
                media = vec![media.swap_remove(i)];
            }
            Ok(media)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn links() {
        assert_eq!(
            target("https://x.com/nasa/status/1790000000000000000?s=20"),
            Some(Target::X("1790000000000000000".into()))
        );
        assert_eq!(
            target("https://twitter.com/a/status/123/photo/1"),
            Some(Target::X("123".into()))
        );
        assert_eq!(
            target("https://www.reddit.com/r/pics/comments/abc123/a_title/"),
            Some(Target::Reddit("abc123".into()))
        );
        assert_eq!(
            target("https://redd.it/abc123"),
            Some(Target::Reddit("abc123".into()))
        );
        assert_eq!(
            target("https://bsky.app/profile/nasa.gov/post/3kabc"),
            Some(Target::Bluesky("nasa.gov".into(), "3kabc".into()))
        );
        assert_eq!(
            target("https://mastodon.social/@Gargron/112345678901234567"),
            Some(Target::Mastodon(
                "mastodon.social".into(),
                "112345678901234567".into()
            ))
        );
        assert_eq!(
            target("https://www.instagram.com/reel/C1abcDEF/?igsh=x"),
            Some(Target::Instagram("C1abcDEF".into()))
        );
        assert!(matches!(
            target("https://www.tiktok.com/@user/video/7300000000000000000"),
            Some(Target::TikTok(_))
        ));
        assert_eq!(
            target("https://www.facebook.com/watch/?v=1"),
            Some(Target::OpenGraph("Facebook"))
        );
        assert_eq!(target("https://example.org/a.mp4"), None);
        assert_eq!(target("https://x.com/home"), None);
    }

    #[test]
    fn x_token_shape() {
        let t = x_token(1_790_000_000_000_000_000);
        assert!(!t.is_empty() && !t.contains('0') && !t.contains('.'), "{t}");
    }

    #[test]
    fn x_media() {
        let v = json!({ "text": "Launch! https://t.co/x", "user": { "screen_name": "NASA" }, "mediaDetails": [
            { "type": "photo", "media_url_https": "https://pbs.twimg.com/media/A.jpg" },
            { "type": "video", "media_url_https": "https://pbs.twimg.com/thumb.jpg", "video_info": { "variants": [
                { "content_type": "application/x-mpegURL", "url": "https://video.twimg.com/a.m3u8" },
                { "content_type": "video/mp4", "bitrate": 832000, "url": "https://video.twimg.com/low.mp4" },
                { "content_type": "video/mp4", "bitrate": 2176000, "url": "https://video.twimg.com/high.mp4" } ] } } ] });
        let p = x_post(&v, "42");
        assert_eq!(p.media.len(), 2);
        assert_eq!(
            p.media[0].fetch,
            http(
                "https://pbs.twimg.com/media/A.jpg?name=orig".into(),
                "X - NASA - Launch [42] (1).jpg".into()
            )
        );
        assert_eq!(
            p.media[1].fetch,
            http(
                "https://video.twimg.com/high.mp4".into(),
                "X - NASA - Launch [42] (2).mp4".into()
            )
        );
    }

    #[test]
    fn reddit_video_and_gallery() {
        let v = json!([{ "data": { "children": [{ "data": { "id": "abc", "subreddit": "aww", "title": "A cat", "is_video": true,
            "secure_media": { "reddit_video": { "fallback_url": "https://v.redd.it/xyz/DASH_720.mp4?source=fallback", "has_audio": true } } } }] } }]);
        let p = reddit_post(&v);
        assert_eq!(
            p.media[0].fetch,
            Fetch::Merge {
                video: "https://v.redd.it/xyz/DASH_720.mp4".into(),
                audio: Some("https://v.redd.it/xyz/DASH_AUDIO_128.mp4".into()),
                name: "Reddit - r-aww - A cat [abc].mp4".into(),
            }
        );
        let g = json!([{ "data": { "children": [{ "data": { "id": "g1", "subreddit": "pics", "title": "Two", "gallery_data": { "items": [{ "media_id": "m1" }, { "media_id": "m2" }] },
            "media_metadata": { "m1": { "m": "image/jpg", "s": { "u": "https://preview.redd.it/1.jpg?a=1&amp;b=2" } }, "m2": { "m": "image/png", "s": { "u": "https://preview.redd.it/2.png" } } } } }] } }]);
        let p = reddit_post(&g);
        assert_eq!(p.media.len(), 2);
        assert_eq!(
            p.media[0].fetch,
            http(
                "https://preview.redd.it/1.jpg?a=1&b=2".into(),
                "Reddit - r-pics - Two [g1] (1).jpg".into()
            )
        );
    }

    #[test]
    fn bluesky_and_mastodon() {
        let g = json!({ "$type": "app.bsky.embed.gallery#view", "items": [
            { "$type": "app.bsky.embed.gallery#viewImage", "fullsize": "https://cdn.bsky.app/f/1", "thumbnail": "https://cdn.bsky.app/t/1" },
            { "$type": "app.bsky.embed.gallery#viewVideo", "playlist": "https://video.bsky.app/2.m3u8" } ] });
        let m = bsky_media(&g, "G");
        assert_eq!(
            m[0].fetch,
            http("https://cdn.bsky.app/f/1".into(), "G (1).jpg".into())
        );
        assert_eq!(
            m[1].fetch,
            Fetch::Stream {
                url: "https://video.bsky.app/2.m3u8".into(),
                name: "G (2).mp4".into()
            }
        );
        let e = json!({ "$type": "app.bsky.embed.recordWithMedia#view", "media": { "$type": "app.bsky.embed.video#view", "playlist": "https://video.bsky.app/p.m3u8" } });
        assert_eq!(
            bsky_media(&e, "B")[0].fetch,
            Fetch::Stream {
                url: "https://video.bsky.app/p.m3u8".into(),
                name: "B.mp4".into()
            }
        );
        let m = json!({ "id": "9", "account": { "acct": "a@b" }, "content": "<p>Hi &amp; bye</p>", "media_attachments": [
            { "type": "image", "url": "https://files.example/a.png", "preview_url": "https://files.example/s.png" }, { "type": "unknown", "url": "x" } ] });
        let p = mastodon_post(&m);
        assert_eq!(p.media.len(), 1);
        assert_eq!(
            p.media[0].fetch,
            http(
                "https://files.example/a.png".into(),
                "Mastodon - a@b - Hi bye [9].png".into()
            )
        );
    }

    #[test]
    fn tiktok_page() {
        let html = r#"<script id="__UNIVERSAL_DATA_FOR_REHYDRATION__" type="application/json">{"__DEFAULT_SCOPE__":{"webapp.video-detail":{"itemInfo":{"itemStruct":{"id":"73","desc":"dance","author":{"uniqueId":"u"},"video":{"playAddr":"https://v16.tiktokcdn.com/v.mp4","cover":"https://c.jpg"}}}}}}</script>"#;
        let p = tiktok_post(html, "tt=1").unwrap();
        match &p.media[0].fetch {
            Fetch::Http {
                url, name, headers, ..
            } => {
                assert_eq!(
                    (url.as_str(), name.as_str()),
                    (
                        "https://v16.tiktokcdn.com/v.mp4",
                        "TikTok - u - dance [73].mp4"
                    )
                );
                assert!(headers.iter().any(|(k, v)| k == "cookie" && v == "tt=1"));
            }
            other => panic!("{other:?}"),
        }
        assert!(tiktok_post("<html></html>", "").is_err());
    }

    #[test]
    fn instagram_and_og() {
        let html = r#"<a class="UsernameText">natgeo</a> ... \"video_url\":\"https:\\/\\/scontent.cdninstagram.com\\/v.mp4?a=1\\u0026b=2\" ..."#;
        let p = instagram_post(html, "C1");
        assert_eq!(
            p.media[0].fetch,
            http(
                "https://scontent.cdninstagram.com/v.mp4?a=1&b=2".into(),
                "Instagram - natgeo [C1].mp4".into()
            )
        );
        let img = r#"<img class="EmbeddedMediaImage" alt="x" src="https://scontent.cdninstagram.com/p.jpg?x=1&amp;y=2">"#;
        assert_eq!(instagram_post(img, "C2").media[0].kind, "photo");
        // Escaped three times, as the live embed page has it.
        let triple = r#"\"video_url\":\"https:\\\/\\\/cdn.fbcdn.net\\\/v.mp4?a=1&b=2\",\"x"#;
        assert!(matches!(
            &instagram_post(triple, "C3").media[0].fetch,
            Fetch::Http { url, .. } if url == "https://cdn.fbcdn.net/v.mp4?a=1&b=2"
        ));
        let og = r#"<meta property="og:title" content="A video"><meta property="og:video:secure_url" content="https://video.xx.fbcdn.net/v.mp4?a&amp;b">"#;
        let p = og_post(og, "Facebook", "https://www.facebook.com/x/videos/123/");
        assert_eq!(
            p.media[0].fetch,
            http(
                "https://video.xx.fbcdn.net/v.mp4?a&b".into(),
                "Facebook - Facebook - A video [123].mp4".into()
            )
        );
    }
}
