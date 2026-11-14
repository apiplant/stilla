//! `GET /api/search?q=&limit=` (doc 04): the workspace's index, with the
//! query language `type:` `kind:` `in:`.

use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_plugin_api::{AppState, State};

use crate::fs::workspace;

#[derive(Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    q: String,
    limit: Option<usize>,
}

pub async fn search(
    state: State<AppState>,
    req: HttpRequest,
    q: web::types::Query<SearchQuery>,
) -> HttpResponse {
    let (caller, ws) = try_or!(workspace(&state, &req).await);
    let search = stilla_plugin_api::host().search.clone();
    let (dir, query, limit) = (ws.slug.clone(), q.q.clone(), q.limit.unwrap_or(30));
    let hits = vfs!(
        tokio::task::spawn_blocking(move || search.search(&dir, &query, limit))
            .await
            .map_err(|e| stilla_core::Error::Io(std::io::Error::other(e)))
            .and_then(|r| r)
    );
    // Only what the caller may read (doc 12).
    let who = stilla_plugin_api::access::Who::of(&caller, ws.org);
    let grants = stilla_plugin_api::access::grants(ws.org).await;
    let check = vfs!(stilla_plugin_api::folder_passwords::Check::load(ws.org, Some(&caller)).await);
    let mut visible = Vec::new();
    for hit in hits {
        let Ok(path) = stilla_core::VfsPath::parse(&hit.path) else {
            continue;
        };
        if stilla_plugin_api::access::decide(&grants, &who, &hit.path)
            != stilla_plugin_api::access::Access::None
            && check.require(&path).await.is_ok()
        {
            visible.push(hit);
        }
    }
    HttpResponse::Ok().json(&json!({ "q": q.q, "hits": visible }))
}

pub fn routes(cfg: &mut web::ServiceConfig<apiplant_server::Shared>) {
    cfg.route("/api/search", web::get().to(search));
}
