//! `GET /api/events?path=`: the workspace's file events as Server-Sent
//! Events (doc 01). With `path`, only events touching that folder or below.

use std::time::Duration;

use futures_util::{StreamExt, stream};
use ntex::util::Bytes;
use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use stilla_core::VfsPath;
use stilla_plugin_api::{AppState, State};
use tokio::sync::broadcast::error::RecvError;

use crate::fs::workspace;

#[derive(Deserialize)]
pub struct EventsQuery {
    path: Option<String>,
}

pub async fn events(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<EventsQuery>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let prefix = match q.path.as_deref() {
        Some(p) => Some(vfs!(VfsPath::parse(p))),
        None => None,
    };
    let org = ws.org;
    let rx = stilla_plugin_api::host().files.subscribe();
    let mut tick = tokio::time::interval(Duration::from_secs(25));
    tick.reset(); // the first tick would fire at once
    let hello = Bytes::from_static(b"retry: 3000\n\n");

    let body = stream::once(async move { Ok::<Bytes, std::io::Error>(hello) }).chain(
        stream::unfold((rx, tick, prefix, caller), move |(mut rx, mut tick, prefix, caller)| async move {
            loop {
                tokio::select! {
                    received = rx.recv() => match received {
                        Ok(e) if e.org == org => {
                            let wanted = prefix.as_ref().is_none_or(|p| {
                                e.event.paths().iter().any(|path| path.starts_with(p))
                            });
                            if !wanted {
                                continue;
                            }
                            // Nothing about files the caller may not read.
                            let Ok(check) = stilla_plugin_api::folder_passwords::Check::load(org, Some(&caller)).await else { continue; };
                            let mut unlocked = true;
                            let mut visible = false;
                            for path in e.event.paths() {
                                if check.require(path).await.is_err() {
                                    unlocked = false;
                                    break;
                                }
                                visible |= stilla_plugin_api::access::acl(&caller, org, path).await
                                    != stilla_plugin_api::access::Access::None;
                            }
                            if !unlocked || !visible { continue; }
                            let json = serde_json::to_string(&e.event).unwrap_or_default();
                            let frame = Bytes::from(format!("event: fs\ndata: {json}\n\n"));
                            return Some((Ok(frame), (rx, tick, prefix, caller)));
                        }
                        Ok(_) => continue,
                        // Too slow a reader: say so, so the client reloads.
                        Err(RecvError::Lagged(n)) => {
                            let frame = Bytes::from(format!("event: lagged\ndata: {n}\n\n"));
                            return Some((Ok(frame), (rx, tick, prefix, caller)));
                        }
                        Err(RecvError::Closed) => return None,
                    },
                    _ = tick.tick() => {
                        return Some((Ok(Bytes::from_static(b": keepalive\n\n")), (rx, tick, prefix, caller)));
                    }
                }
            }
        }),
    );

    HttpResponse::Ok()
        .header("content-type", "text/event-stream")
        .header("cache-control", "no-cache")
        .header("x-accel-buffering", "no")
        .streaming(Box::pin(body))
}

pub fn routes(cfg: &mut web::ServiceConfig<apiplant_server::Shared>) {
    cfg.route("/api/events", web::get().to(events));
}
