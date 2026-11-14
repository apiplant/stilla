//! `docs` (doc 07): `.sdoc` and Markdown in a block editor, `.txt` in a text
//! editor, all co-edited in real time and saved as plain files.

pub mod diff;

use include_dir::{Dir, include_dir};
use ntex::web::{self, HttpRequest, HttpResponse};
use stilla_docmodel::{Format, markdown, ydoc};
use stilla_plugin_api::{AppState, State, error_response, request_workspace};
use stilla_plugin_api::{
    CollabCodec, Extracted, Extractor, FileHandler, Manifest, Plugin, Registrar, Template,
};

static UI: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../../../web/plugins/docs/dist");

pub struct Docs;

/// `.md` and `.sdoc`: a ProseMirror document in Yjs.
struct RichCodec;

impl CollabCodec for RichCodec {
    fn matches(&self, name: &str, _mime: &str) -> bool {
        Format::of(name).is_some()
    }

    fn load(&self, doc: &yrs::Doc, name: &str, bytes: &[u8]) {
        let format = Format::of(name).unwrap_or(Format::Markdown);
        ydoc::write(doc, &stilla_docmodel::parse(format, bytes));
    }

    fn save(&self, doc: &yrs::Doc, name: &str, previous: &[u8]) -> Vec<u8> {
        let format = Format::of(name).unwrap_or(Format::Markdown);
        stilla_docmodel::serialize(format, &ydoc::read(doc), Some(previous))
    }
}

/// `.txt`: one shared text.
struct TextCodec;

impl CollabCodec for TextCodec {
    fn matches(&self, name: &str, _mime: &str) -> bool {
        name.to_ascii_lowercase().ends_with(".txt")
    }

    fn load(&self, doc: &yrs::Doc, _name: &str, bytes: &[u8]) {
        ydoc::write_text(doc, &String::from_utf8_lossy(bytes));
    }

    fn save(&self, doc: &yrs::Doc, _name: &str, _previous: &[u8]) -> Vec<u8> {
        ydoc::read_text(doc).into_bytes()
    }
}

/// What search and backlinks see in a document.
struct DocExtractor;

impl Extractor for DocExtractor {
    fn matches(&self, name: &str, _mime: &str) -> bool {
        Format::of(name).is_some()
    }

    fn extract(&self, name: &str, bytes: &[u8]) -> Option<Extracted> {
        let format = Format::of(name)?;
        let doc = stilla_docmodel::parse(format, bytes);
        Some(Extracted {
            text: match format {
                // The Markdown itself reads best in search snippets.
                Format::Markdown => String::from_utf8_lossy(bytes).into_owned(),
                Format::Sdoc => stilla_docmodel::plain_text(&doc),
            },
            links: stilla_docmodel::file_links(&doc),
        })
    }
}

/// `GET /p/docs/markdown?path=`: a document as Markdown (export).
async fn markdown_export(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = match request_workspace(&state, &req).await {
        Ok(found) => found,
        Err(refusal) => return refusal,
    };
    let path = req
        .query_string()
        .split('&')
        .find_map(|p| p.strip_prefix("path="))
        .map(percent_decode)
        .unwrap_or_default();
    let path = match stilla_plugin_api::VfsPath::parse(&path) {
        Ok(p) => p,
        Err(e) => return error_response(e),
    };
    let Some(format) = Format::of(path.name()) else {
        return error_response(stilla_plugin_api::Error::BadRequest(
            "not a document".into(),
        ));
    };
    let bytes = match ws.fs.host_path(&path).await.map(std::fs::read) {
        Ok(Ok(b)) => b,
        Ok(Err(e)) => return error_response(e.into()),
        Err(e) => return error_response(e),
    };
    let md = markdown::from_prosemirror(&stilla_docmodel::parse(format, &bytes));
    HttpResponse::Ok()
        .header("content-type", "text/markdown; charset=utf-8")
        .body(md)
}

/// `POST /p/docs/markdown` (the editor's ProseMirror doc as JSON): the
/// Markdown it is now. Source mode saves the open document without waiting
/// for a collaborative save to reach the file.
async fn markdown_serialize(
    state: State<AppState>,
    req: HttpRequest,
    body: ntex::util::Bytes,
) -> HttpResponse {
    if let Err(refusal) = request_workspace(&state, &req).await {
        return refusal;
    }
    if body.len() > 8 * 1024 * 1024 {
        return error_response(stilla_plugin_api::Error::TooLarge(
            "document is over 8 MB".into(),
        ));
    }
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&body) else {
        return error_response(stilla_plugin_api::Error::BadRequest(
            "expected ProseMirror JSON".into(),
        ));
    };
    let doc = value.get("doc").cloned().unwrap_or(value);
    if doc["type"] != "doc" {
        return error_response(stilla_plugin_api::Error::BadRequest(
            "expected ProseMirror JSON".into(),
        ));
    }
    HttpResponse::Ok()
        .header("content-type", "text/markdown; charset=utf-8")
        .body(markdown::from_prosemirror(&doc))
}

/// `POST /p/docs/parse` (Markdown body): the ProseMirror JSON the editor
/// inserts when Markdown is pasted, from the same parser that reads `.md`.
async fn parse_markdown(
    state: State<AppState>,
    req: HttpRequest,
    body: ntex::util::Bytes,
) -> HttpResponse {
    if let Err(refusal) = request_workspace(&state, &req).await {
        return refusal;
    }
    if body.len() > 2 * 1024 * 1024 {
        return error_response(stilla_plugin_api::Error::TooLarge(
            "paste is over 2 MB".into(),
        ));
    }
    let doc = markdown::to_prosemirror(&String::from_utf8_lossy(&body));
    HttpResponse::Ok().json(&doc)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3])
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(b) => {
                        out.push(b);
                        i += 3;
                    }
                    None => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

static NEW_DOC: std::sync::LazyLock<Vec<u8>> =
    std::sync::LazyLock::new(|| stilla_docmodel::new_sdoc("Untitled"));
static NEW_NOTE: &[u8] = b"# Untitled\n\n";

impl Plugin for Docs {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: "docs",
            name: "Documents",
            version: env!("CARGO_PKG_VERSION"),
            api: stilla_plugin_api::API_VERSION,
        }
    }

    fn register(&self, r: &mut Registrar) {
        r.file_handler(FileHandler {
            id: "docs.editor".into(),
            name: "Document editor".into(),
            mimes: vec![
                "application/vnd.stilla.doc+json".into(),
                "text/markdown".into(),
            ],
            extensions: vec!["sdoc".into(), "md".into(), "markdown".into()],
            priority: 20,
            edits: true,
            immersive: false,
        })
        .file_handler(FileHandler {
            id: "docs.text".into(),
            name: "Text editor".into(),
            mimes: vec![],
            extensions: vec!["txt".into()],
            priority: 20,
            edits: true,
            immersive: false,
        })
        .routes(|cfg| {
            cfg.route("/markdown", web::get().to(markdown_export));
            cfg.route("/markdown", web::post().to(markdown_serialize));
            cfg.route("/parse", web::post().to(parse_markdown));
        })
        .collab(RichCodec)
        .collab(TextCodec)
        .extractor(DocExtractor)
        .differ(diff::DocDiffer)
        .template(Template {
            id: "docs.document".into(),
            label: "Document".into(),
            file_name: "Untitled.sdoc".into(),
            content: NEW_DOC.as_slice(),
        })
        .template(Template {
            id: "docs.note".into(),
            label: "Markdown note".into(),
            file_name: "Untitled.md".into(),
            content: NEW_NOTE,
        })
        .ui(&UI);
    }
}

/// Markdown helpers for other plugins and tools.
pub use markdown::{from_prosemirror as to_markdown, to_prosemirror as from_markdown};
