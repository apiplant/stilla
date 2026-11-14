//! Files inside a mount (doc 02 "Mounts"), served like any other: the
//! server fetches them from where the provider says and passes them on,
//! with ranges, so browsers seek in podcasts and videos and never talk to
//! the remote host themselves.

use std::time::Duration;

use futures_util::StreamExt;
use ntex::http::header;
use ntex::util::Bytes;
use ntex::web::{HttpRequest, HttpResponse};
use stilla_core::Error;
use stilla_platform::Workspace;
use stilla_plugin_api::mounts::{self, MountFile, Mounted};
use stilla_plugin_api::services;

use crate::fs::fail;

fn client() -> &'static reqwest::Client {
    static C: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(services::USER_AGENT)
            .connect_timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_default()
    })
}

pub async fn serve(req: &HttpRequest, ws: &Workspace, m: &Mounted, download: bool) -> HttpResponse {
    let meta = match mounts::stat(ws, m).await {
        Ok(meta) => meta,
        Err(e) => return fail(e),
    };
    if meta.kind == stilla_core::FileKind::Dir {
        return fail(Error::BadRequest("a folder".into()));
    }
    let disposition = if download { "attachment" } else { "inline" };
    match mounts::open(m).await {
        Ok(MountFile::Text { text, mime }) => HttpResponse::Ok()
            .header(
                header::CONTENT_TYPE,
                if mime.starts_with("text/") {
                    mime
                } else {
                    "text/plain; charset=utf-8".into()
                },
            )
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::CONTENT_DISPOSITION, disposition)
            .body(text),
        Ok(MountFile::Proxy { url, mime, headers }) => {
            proxy(req, &url, mime.unwrap_or(meta.mime), &headers, disposition).await
        }
        Err(e) => fail(e),
    }
}

async fn proxy(
    req: &HttpRequest,
    url: &str,
    mime: String,
    extra: &[(String, String)],
    disposition: &str,
) -> HttpResponse {
    let mut url = match reqwest::Url::parse(url) {
        Ok(u) => u,
        Err(_) => return fail(Error::BadRequest("the mount gave a bad link".into())),
    };
    let range = req
        .headers()
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let mut res = None;
    for _ in 0..6 {
        if let Err(e) = services::check_public_url(&url).await {
            return fail(e);
        }
        let mut r = client().get(url.clone());
        for (k, v) in extra {
            r = r.header(k.as_str(), v.as_str());
        }
        if let Some(range) = &range {
            r = r.header("range", range);
        }
        let got = match r.send().await {
            Ok(g) => g,
            Err(e) => return fail(services::net(e)),
        };
        if got.status().is_redirection() {
            let Some(next) = got
                .headers()
                .get("location")
                .and_then(|l| l.to_str().ok())
                .and_then(|l| url.join(l).ok())
            else {
                return fail(Error::Io(std::io::Error::other(
                    "redirect without a location",
                )));
            };
            url = next;
            continue;
        }
        res = Some(got);
        break;
    }
    let Some(res) = res else {
        return fail(Error::Io(std::io::Error::other("too many redirects")));
    };
    let status = res.status().as_u16();
    if !(200..300).contains(&status) && status != 416 {
        return fail(Error::Io(std::io::Error::other(format!(
            "the source answered {status}"
        ))));
    }
    // A source that ignores ranges sends it all: cut the part asked for here.
    if status == 200
        && let Some(asked) = &range
        && let Some(len) = res.content_length()
    {
        return cut(res, asked, len, mime, disposition);
    }
    let mut out = match status {
        206 => HttpResponse::PartialContent(),
        416 => HttpResponse::RangeNotSatisfiable(),
        _ => HttpResponse::Ok(),
    };
    let copy = |name: &str| {
        res.headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    for name in [
        "content-length",
        "content-range",
        "accept-ranges",
        "last-modified",
        "etag",
    ] {
        if let Some(v) = copy(name) {
            out.header(name, v);
        }
    }
    // The type we know beats a generic one from the source.
    let upstream_type = copy("content-type").unwrap_or_default();
    let mime = if upstream_type.is_empty()
        || upstream_type.starts_with("application/octet-stream")
        || upstream_type.starts_with("binary/")
    {
        mime
    } else {
        upstream_type
    };
    let active = mime.contains("html") || mime.contains("svg") || mime.contains("xml");
    out.header(
        header::CONTENT_TYPE,
        if active {
            "text/plain".to_string()
        } else {
            mime
        },
    )
    .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
    .header(header::CONTENT_DISPOSITION, disposition)
    .header(header::CACHE_CONTROL, "private, no-cache");
    let stream = res.bytes_stream().map(|c| {
        c.map(|b| Bytes::copy_from_slice(&b))
            .map_err(|e| std::io::Error::other(e.to_string()))
    });
    out.streaming(stream)
}

/// `bytes=a-b`, `bytes=a-` or `bytes=-n` against a length: `(start, end)` inclusive.
fn one_range(header: &str, len: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    if spec.contains(',') || len == 0 {
        return None;
    }
    let (a, b) = spec.split_once('-')?;
    let (start, end) = match (a.trim(), b.trim()) {
        ("", n) => {
            let n: u64 = n.parse().ok()?;
            (len.saturating_sub(n), len - 1)
        }
        (a, "") => (a.parse().ok()?, len - 1),
        (a, b) => (a.parse().ok()?, b.parse::<u64>().ok()?.min(len - 1)),
    };
    (start <= end && start < len).then_some((start, end))
}

fn cut(
    res: reqwest::Response,
    asked: &str,
    len: u64,
    mime: String,
    disposition: &str,
) -> HttpResponse {
    let Some((start, end)) = one_range(asked, len) else {
        return HttpResponse::RangeNotSatisfiable()
            .header(header::CONTENT_RANGE, format!("bytes */{len}"))
            .build();
    };
    let want = end - start + 1;
    // Stop reading the source once the part is sent.
    let stream = res
        .bytes_stream()
        .scan((start, want), |(skip, left), chunk| {
            let out = match chunk {
                _ if *left == 0 => None,
                Err(e) => Some(Err(std::io::Error::other(e.to_string()))),
                Ok(b) => {
                    let drop = (*skip).min(b.len() as u64) as usize;
                    *skip -= drop as u64;
                    let rest = &b[drop..];
                    let take = (*left).min(rest.len() as u64) as usize;
                    *left -= take as u64;
                    Some(Ok(Bytes::copy_from_slice(&rest[..take])))
                }
            };
            std::future::ready(out)
        })
        .filter(|c| std::future::ready(!matches!(c, Ok(b) if b.is_empty())));
    let active = mime.contains("html") || mime.contains("svg") || mime.contains("xml");
    HttpResponse::PartialContent()
        .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"))
        .header(header::CONTENT_LENGTH, want.to_string())
        .header(header::ACCEPT_RANGES, "bytes")
        .header(
            header::CONTENT_TYPE,
            if active {
                "text/plain".to_string()
            } else {
                mime
            },
        )
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CONTENT_DISPOSITION, disposition)
        .header(header::CACHE_CONTROL, "private, no-cache")
        .streaming(stream)
}

#[cfg(test)]
mod tests {
    #[test]
    fn ranges() {
        assert_eq!(super::one_range("bytes=100-199", 300), Some((100, 199)));
        assert_eq!(super::one_range("bytes=250-", 300), Some((250, 299)));
        assert_eq!(super::one_range("bytes=-50", 300), Some((250, 299)));
        assert_eq!(super::one_range("bytes=100-9999", 300), Some((100, 299)));
        assert_eq!(super::one_range("bytes=400-", 300), None);
        assert_eq!(super::one_range("bytes=1-2,5-6", 300), None);
    }
}
