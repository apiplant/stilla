//! `hello`: what a plugin can contribute, in the fewest lines (doc 13, M0
//! "a hello plugin registers a handler + route + UI").
//!
//! - `GET /p/hello/greet`: greets the caller from their workspace.
//! - `hello.viewer`: opens `*.hello` files.
//! - "New → Greeting": creates one.

use include_dir::{Dir, include_dir};
use ntex::web::{self, HttpRequest, HttpResponse};
use serde_json::json;
use stilla_plugin_api::{
    AppState, FileHandler, Manifest, Plugin, Registrar, State, Template, request_workspace,
};

static UI: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/ui");

pub struct Hello;

async fn greet(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = match request_workspace(&state, &req).await {
        Ok(found) => found,
        Err(refusal) => return refusal,
    };
    HttpResponse::Ok().json(&json!({
        "message": "Hello from a plugin!",
        "user": caller.user_id(),
        "workspace": ws.slug,
    }))
}

impl Plugin for Hello {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: "hello",
            name: "Hello",
            version: env!("CARGO_PKG_VERSION"),
            api: stilla_plugin_api::API_VERSION,
        }
    }

    fn register(&self, r: &mut Registrar) {
        r.file_handler(FileHandler {
            id: "hello.viewer".into(),
            name: "Greeting card".into(),
            mimes: vec![],
            extensions: vec!["hello".into()],
            priority: 10,
            edits: true,
            immersive: false,
        })
        .template(Template {
            id: "hello.greeting".into(),
            label: "Greeting".into(),
            file_name: "Greeting.hello".into(),
            content: b"Hello, world!\n\nA greeting card from the hello plugin. Click Edit to change it.\n",
        })
        .routes(|cfg| {
            cfg.route("/greet", web::get().to(greet));
        })
        .ui(&UI);
    }
}
