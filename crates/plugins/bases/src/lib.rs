//! Bases are small, versioned databases stored in `.sbase` files. Operations
//! are applied under a per-file lock so edits from two browsers do not drop
//! one another.
//!
//! Routes under `/p/bases`:
//! - `GET /base?path=` → `{ base, etag }`
//! - `POST /op?path=` accepts one operation or `{ ops: [...] }`.

pub mod model;

use include_dir::{Dir, include_dir};
use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_plugin_api::{
    AppState, Error, Extracted, Extractor, FileHandler, Manifest, Plugin, Registrar, State,
    Template, VfsPath, error_response, lock_file, path_param, read_file, request_workspace,
    write_file_as,
};

pub use model::{Base, Field, Op, Record, View};

static UI: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../../../web/plugins/bases/dist");
static NEW_BASE: std::sync::LazyLock<Vec<u8>> = std::sync::LazyLock::new(|| {
    let mut base = Base::new("Untitled base");
    base.id.clear();
    serde_json::to_vec_pretty(&base).expect("serializing a Base template")
});

pub struct Bases;

async fn load(
    ws: &stilla_plugin_api::Workspace,
    path: &VfsPath,
) -> stilla_plugin_api::Result<(Base, String)> {
    let (bytes, meta) = read_file(ws, path).await?;
    let mut base: Base = serde_json::from_slice(&bytes)
        .map_err(|e| Error::BadRequest(format!("This Base file could not be read: {e}")))?;
    base.normalize();
    base.validate().map_err(Error::BadRequest)?;
    Ok((base, meta.etag))
}

async fn get_base(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = match request_workspace(&state, &req).await {
        Ok(found) => found,
        Err(refusal) => return refusal,
    };
    let path = match path_param(&req) {
        Ok(path) => path,
        Err(error) => return error_response(error),
    };
    match load(&ws, &path).await {
        Ok((base, etag)) => HttpResponse::Ok().json(&json!({ "base": base, "etag": etag })),
        Err(error) => error_response(error),
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum OpBody {
    Many { ops: Vec<Op> },
    One(Box<Op>),
}

async fn post_op(
    state: State<AppState>,
    req: HttpRequest,
    body: ntex::util::Bytes,
) -> HttpResponse {
    let (caller, ws) = match request_workspace(&state, &req).await {
        Ok(found) => found,
        Err(refusal) => return refusal,
    };
    let path = match path_param(&req) {
        Ok(path) => path,
        Err(error) => return error_response(error),
    };
    let ops = match serde_json::from_slice::<OpBody>(&body) {
        Ok(OpBody::Many { ops }) => ops,
        Ok(OpBody::One(op)) => vec![*op],
        Err(error) => {
            return error_response(Error::BadRequest(format!("not a Base operation: {error}")));
        }
    };
    let _held = lock_file(&ws, &path).await;
    let (mut base, mut etag) = match load(&ws, &path).await {
        Ok(found) => found,
        Err(error) => return error_response(error),
    };
    let before = base.clone();
    let mut outcomes = Vec::with_capacity(ops.len());
    for op in ops {
        match base.apply(op) {
            Ok(outcome) => outcomes.push(json!({ "id": outcome })),
            Err(error) => return error_response(Error::BadRequest(error)),
        }
    }
    if base != before {
        match serde_json::to_vec_pretty(&base) {
            Ok(bytes) => match write_file_as(&ws, &path, &bytes, &caller, "bases").await {
                Ok(meta) => etag = meta.etag,
                Err(error) => return error_response(error),
            },
            Err(error) => {
                return error_response(Error::BadRequest(format!(
                    "Base could not be saved: {error}"
                )));
            }
        }
    }
    HttpResponse::Ok().json(&json!({ "base": base, "etag": etag, "outcomes": outcomes }))
}

struct BaseExtractor;

impl Extractor for BaseExtractor {
    fn matches(&self, name: &str, _mime: &str) -> bool {
        name.to_ascii_lowercase().ends_with(".sbase")
    }

    fn extract(&self, _name: &str, bytes: &[u8]) -> Option<Extracted> {
        let base: Base = serde_json::from_slice(bytes).ok()?;
        let mut text = format!("{}\n{}", base.title, base.description);
        for field in &base.fields {
            text.push_str(&format!("\n{}", field.name));
            if field.kind == "select" {
                text.push_str(&format!(" {}", field.options.join(" ")));
            }
        }
        for record in &base.records {
            for field in &base.fields {
                if let Some(value) = record
                    .values
                    .get(&field.id)
                    .and_then(serde_json::Value::as_str)
                {
                    text.push_str(&format!("\n{value}"));
                }
            }
        }
        Some(Extracted {
            text,
            links: vec![],
        })
    }
}

impl Plugin for Bases {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: "bases",
            name: "Bases",
            version: env!("CARGO_PKG_VERSION"),
            api: stilla_plugin_api::API_VERSION,
        }
    }

    fn register(&self, r: &mut Registrar) {
        r.file_handler(FileHandler {
            id: "bases.base".into(),
            name: "Stilla base".into(),
            mimes: vec!["application/vnd.stilla.base+json".into()],
            extensions: vec!["sbase".into()],
            priority: 20,
            edits: true,
            immersive: false,
        })
        .routes(|cfg| {
            cfg.route("/base", web::get().to(get_base));
            cfg.route("/op", web::post().to(post_op));
        })
        .extractor(BaseExtractor)
        .template(Template {
            id: "bases.base".into(),
            label: "Base".into(),
            file_name: "Untitled.sbase".into(),
            content: NEW_BASE.as_slice(),
        })
        .ui(&UI);
    }
}
