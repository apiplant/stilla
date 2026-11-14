//! The web app: the embedded shell, plugin UI bundles, and what the shell
//! asks the server about plugins.

use include_dir::{Dir, include_dir};
use ntex::web::{self, HttpRequest, HttpResponse};
use serde_json::json;

static SHELL: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../../web/shell/dist");

fn file(path: &str) -> HttpResponse {
    let Some(file) = SHELL.get_file(path) else {
        return HttpResponse::NotFound().json(&json!({ "error": "not found" }));
    };
    let mime = mime_guess::from_path(path)
        .first_raw()
        .unwrap_or("application/octet-stream");
    // Hashed asset names never change content; the page itself always might.
    // Only content-hashed assets are immutable. These fixed-name entry
    // modules change between builds and must revalidate, or browsers can
    // retain a stale module that imports a deleted hashed chunk.
    let cache = if path.starts_with("assets/")
        && !matches!(
            path,
            "assets/importmap.json"
                | "assets/solid-js-v2.js"
                | "assets/solid-web-v2.js"
                | "assets/sdk-v2.js"
        ) {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    HttpResponse::Ok()
        .header("content-type", mime)
        .header("cache-control", cache)
        .header("x-content-type-options", "nosniff")
        .body(file.contents())
}

/// Every client-side route answers with the app; it routes itself.
async fn index(state: stilla_plugin_api::State<stilla_plugin_api::AppState>) -> HttpResponse {
    let Some(html) = SHELL
        .get_file("index.html")
        .and_then(|file| file.contents_utf8())
    else {
        return file("index.html");
    };
    let cookie_name = apiplant_server::session_cookie::csrf_cookie_name(&state.app.config.auth);
    let html = html.replacen(
        "</head>",
        &format!(r#"<meta name="stilla-csrf-cookie" content="{cookie_name}"></head>"#),
        1,
    );
    HttpResponse::Ok()
        .header("content-type", "text/html; charset=utf-8")
        .header("cache-control", "no-cache")
        .header("x-content-type-options", "nosniff")
        .body(html)
}

async fn asset(req: HttpRequest) -> HttpResponse {
    let tail = req.match_info().get("tail").unwrap_or_default();
    file(&format!("assets/{tail}"))
}

async fn plugin_ui(req: HttpRequest) -> HttpResponse {
    crate::registry().serve_ui(&req)
}

/// `GET /api/plugins`: what the shell loads and offers.
async fn plugins() -> HttpResponse {
    let list: Vec<_> = crate::registry().plugins().collect();
    HttpResponse::Ok()
        .header("cache-control", "no-cache")
        .json(&json!({ "plugins": list }))
}

pub fn routes(cfg: &mut web::ServiceConfig<apiplant_server::Shared>) {
    cfg.route("/api/plugins", web::get().to(plugins))
        .route("/plugins/{id}/ui/{path}*", web::get().to(plugin_ui))
        .route("/assets/{tail}*", web::get().to(asset));
    // Explicit routes, not a catch-all: a catch-all here would shadow the
    // platform API mounted after these.
    for route in [
        "/",
        "/login",
        "/f",
        "/f/",
        "/f/{tail}*",
        "/search",
        "/streaming",
        "/recent",
        "/starred",
        "/shared",
        "/trash",
        "/members",
        "/mounts",
        "/plugins",
        "/accounts",
        "/s/{tail}*",
        "/settings",
        "/settings/{tail}*",
    ] {
        cfg.route(route, web::get().to(index));
    }
}
