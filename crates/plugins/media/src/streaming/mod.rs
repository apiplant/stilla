mod open_movies;
mod youtube;

use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_plugin_api::services;
use stilla_plugin_api::streaming::{Browse, StreamingProvider};
use stilla_plugin_api::{AppState, Error, Registrar, State, error_response, request_workspace};

pub fn register(registrar: &mut Registrar) {
    registrar
        .streaming_provider(open_movies::OpenMovies)
        .streaming_provider(youtube::YouTube)
        .routes(|cfg| {
            cfg.route("/streaming/providers", web::get().to(providers));
            cfg.route("/streaming/browse", web::get().to(browse));
            cfg.route("/streaming/detail", web::get().to(detail));
        });
}

fn provider(id: &str) -> stilla_plugin_api::Result<&'static dyn StreamingProvider> {
    services::services()
        .streaming
        .iter()
        .find(|p| p.info().id == id)
        .map(|provider| provider.as_ref())
        .ok_or_else(|| Error::NotFound("streaming provider".into()))
}

async fn providers(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, workspace) = ws_or_refuse!(state, req);
    let settings = services::settings(workspace.org).await;
    let list: Vec<_> = services::services()
        .streaming
        .iter()
        .map(|provider| {
            let info = provider.info();
            let setting = settings.get(info.id);
            json!({
                "id": info.id,
                "name": info.name,
                "description": info.description,
                "key_help": info.key_help,
                "homepage": info.homepage,
                "needs_key": info.key == services::KeyNeed::Required && setting.and_then(|s| s.key.as_ref()).is_none(),
                "enabled": setting.and_then(|s| s.enabled).unwrap_or(info.default_enabled),
                "available": services::usable(&info, setting),
                "categories": provider.categories(),
            })
        })
        .collect();
    HttpResponse::Ok().json(&json!({ "providers": list }))
}

async fn active_provider(
    id: &str,
    org: uuid::Uuid,
) -> stilla_plugin_api::Result<(&'static dyn StreamingProvider, services::ServiceCtx)> {
    let provider = provider(id)?;
    let info = provider.info();
    let settings = services::settings(org).await;
    if !services::usable(&info, settings.get(info.id)) {
        return Err(Error::Forbidden(format!(
            "{} is unavailable in this workspace",
            info.name
        )));
    }
    Ok((provider, crate::meta::ctx_for(info.id, &settings)))
}

#[derive(Deserialize)]
struct BrowseParams {
    provider: String,
    #[serde(default)]
    q: String,
    category: Option<String>,
    cursor: Option<String>,
}

async fn browse(
    state: State<AppState>,
    req: HttpRequest,
    params: web::types::Query<BrowseParams>,
) -> HttpResponse {
    let (_, workspace) = ws_or_refuse!(state, req);
    let params = params.into_inner();
    if params.q.chars().count() > 200 || params.cursor.as_ref().is_some_and(|c| c.len() > 512) {
        return error_response(Error::BadRequest("streaming query is too long".into()));
    }
    let (provider, ctx) = ok_or_respond!(active_provider(&params.provider, workspace.org).await);
    if let Some(category) = params.category.as_deref()
        && !provider.categories().iter().any(|c| c.id == category)
    {
        return error_response(Error::BadRequest("unknown streaming category".into()));
    }
    let page = ok_or_respond!(
        provider
            .browse(
                ctx,
                Browse {
                    query: params.q.trim().to_string(),
                    category: params.category,
                    cursor: params.cursor,
                }
            )
            .await
    );
    HttpResponse::Ok().json(&page)
}

#[derive(Deserialize)]
struct DetailParams {
    provider: String,
    id: String,
}

async fn detail(
    state: State<AppState>,
    req: HttpRequest,
    params: web::types::Query<DetailParams>,
) -> HttpResponse {
    let (_, workspace) = ws_or_refuse!(state, req);
    let params = params.into_inner();
    if params.id.is_empty() || params.id.len() > 256 {
        return error_response(Error::BadRequest("invalid streaming title ID".into()));
    }
    let (provider, ctx) = ok_or_respond!(active_provider(&params.provider, workspace.org).await);
    let detail = ok_or_respond!(provider.detail(ctx, params.id).await);
    HttpResponse::Ok().json(&detail)
}
