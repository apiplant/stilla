//! YouTube Data API v3 for discovery and the official iframe for web playback.

use std::time::Duration;

use reqwest::Url;
use serde_json::Value;
use stilla_plugin_api::services::{BoxFut, KeyNeed, ServiceCtx, ServiceInfo};
use stilla_plugin_api::streaming::{
    Browse, Category, Detail, Kind, Page, Playback, StreamingProvider, Title,
};
use stilla_plugin_api::{Error, Result};

pub struct YouTube;

fn valid_video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn playback(id: &str, embeddable: bool) -> Playback {
    let page = format!("https://www.youtube.com/watch?v={id}");
    if embeddable {
        Playback::Embed {
            url: format!("https://www.youtube.com/embed/{id}?playsinline=1&autoplay=1"),
            page,
        }
    } else {
        Playback::External { page }
    }
}

fn snippet_text(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_default()
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn title(value: &Value) -> Option<Title> {
    let id = value["id"]
        .as_str()
        .or_else(|| value["id"]["videoId"].as_str())?;
    if !valid_video_id(id) {
        return None;
    }
    let snippet = &value["snippet"];
    let artwork = ["high", "medium", "default"]
        .iter()
        .find_map(|size| snippet["thumbnails"][*size]["url"].as_str());
    Some(Title {
        id: id.into(),
        title: snippet_text(snippet.get("title")?),
        kind: Kind::Video,
        summary: snippet_text(&snippet["description"]),
        byline: snippet_text(&snippet["channelTitle"]),
        artwork: artwork.map(str::to_owned),
    })
}

async fn get(ctx: &ServiceCtx, resource: &str, params: &[(&str, &str)]) -> Result<Value> {
    let key = ctx
        .key
        .as_deref()
        .ok_or_else(|| Error::Forbidden("YouTube Data API key required".into()))?;
    let mut url = Url::parse("https://www.googleapis.com/youtube/v3/").expect("YouTube API URL");
    url.path_segments_mut()
        .expect("hierarchical YouTube URL")
        .pop_if_empty()
        .push(resource);
    url.query_pairs_mut()
        .extend_pairs(params)
        .append_pair("key", key);
    // The URL hashes into a cache entry scoped to this key. Sanitize all errors
    // so the query string and credentials cannot be returned over the API.
    ctx.json(
        url.as_str(),
        &[],
        Duration::from_secs(300),
        Duration::from_millis(200),
    )
    .await
    .map_err(|err| match err {
        Error::Forbidden(_) => Error::Forbidden(
            "YouTube refused the request. Check the workspace API key, quotas and restrictions."
                .into(),
        ),
        Error::BadRequest(_) => {
            Error::BadRequest("YouTube is receiving too many requests. Try again shortly.".into())
        }
        _ => Error::Io(std::io::Error::other(
            "The YouTube catalog could not be loaded.",
        )),
    })
}

impl StreamingProvider for YouTube {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "youtube-data",
            name: "YouTube",
            description: "Search YouTube videos or browse popular videos by category.",
            kinds: vec!["video"],
            key: KeyNeed::Required,
            key_help: "Enable YouTube Data API v3 in Google Cloud, then enter a key restricted to that API.",
            homepage: "https://developers.google.com/youtube/v3/getting-started",
            default_enabled: true,
        }
    }

    fn categories(&self) -> Vec<Category> {
        vec![
            Category {
                id: "1",
                title: "Film & Animation",
            },
            Category {
                id: "10",
                title: "Music",
            },
            Category {
                id: "20",
                title: "Gaming",
            },
            Category {
                id: "24",
                title: "Entertainment",
            },
            Category {
                id: "27",
                title: "Education",
            },
            Category {
                id: "28",
                title: "Science & Technology",
            },
        ]
    }

    fn browse(&self, ctx: ServiceCtx, browse: Browse) -> BoxFut<'_, Result<Page>> {
        Box::pin(async move {
            let mut params = vec![("part", "snippet"), ("maxResults", "24")];
            if let Some(cursor) = browse.cursor.as_deref() {
                params.push(("pageToken", cursor));
            }
            if let Some(category) = browse.category.as_deref() {
                params.push(("videoCategoryId", category));
            }
            let resource = if browse.query.is_empty() && browse.category.is_none() {
                params.extend([("chart", "mostPopular"), ("regionCode", "US")]);
                "videos"
            } else {
                params.extend([
                    ("type", "video"),
                    ("videoEmbeddable", "true"),
                    ("videoSyndicated", "true"),
                    ("safeSearch", "moderate"),
                ]);
                if browse.query.is_empty() {
                    params.push(("order", "viewCount"));
                } else {
                    params.push(("q", &browse.query));
                }
                "search"
            };
            let response = get(&ctx, resource, &params).await?;
            Ok(Page {
                items: response["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(title)
                    .collect(),
                next: response["nextPageToken"].as_str().map(str::to_owned),
            })
        })
    }

    fn detail(&self, ctx: ServiceCtx, id: String) -> BoxFut<'_, Result<Detail>> {
        Box::pin(async move {
            if !valid_video_id(&id) {
                return Err(Error::NotFound("YouTube video".into()));
            }
            let response = get(&ctx, "videos", &[("part", "snippet,status"), ("id", &id)]).await?;
            let item = &response["items"][0];
            let title = title(item).ok_or_else(|| Error::NotFound("YouTube video".into()))?;
            Ok(Detail {
                title,
                playback: Some(playback(
                    &id,
                    item["status"]["embeddable"].as_bool().unwrap_or(false),
                )),
                seasons: vec![],
                source: None,
            })
        })
    }
}
