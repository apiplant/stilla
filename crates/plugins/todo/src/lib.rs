//! `todo` (doc 08): a todo list is one Markdown file (`*.todo.md`,
//! `*.todo`), readable and editable anywhere. Changes are operations the
//! server applies to the file one at a time, so two people ticking tasks at
//! once never lose either tick.
//!
//! Routes (under `/p/todo`):
//! - `GET  /list?path=` → `{ list, etag }`
//! - `POST /op?path=` (`Op` or `{ "ops": [...] }`) → `{ list, etag, outcomes }`
//! - `GET  /agenda` → open tasks across every list: `{ tasks: [...] }`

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

pub use model::{Op, Task, TodoList};

static UI: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../../../web/plugins/todo/dist");

pub struct Todo;

pub fn is_todo(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with(".todo.md") || n.ends_with(".todo")
}

async fn load(
    ws: &stilla_plugin_api::Workspace,
    path: &VfsPath,
) -> stilla_plugin_api::Result<(TodoList, String)> {
    let (bytes, meta) = read_file(ws, path).await?;
    Ok((TodoList::parse(&String::from_utf8_lossy(&bytes)), meta.etag))
}

fn view_json(list: &TodoList) -> serde_json::Value {
    let mut l = list.clone();
    l.ensure_ids();
    serde_json::to_value(l.view()).unwrap_or_default()
}

async fn get_list(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = match request_workspace(&state, &req).await {
        Ok(found) => found,
        Err(refusal) => return refusal,
    };
    let path = match path_param(&req) {
        Ok(p) => p,
        Err(e) => return error_response(e),
    };
    match load(&ws, &path).await {
        Ok((list, etag)) => {
            HttpResponse::Ok().json(&json!({ "list": view_json(&list), "etag": etag }))
        }
        Err(e) => error_response(e),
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
        Ok(p) => p,
        Err(e) => return error_response(e),
    };
    let ops = match serde_json::from_slice::<OpBody>(&body) {
        Ok(OpBody::Many { ops }) => ops,
        Ok(OpBody::One(op)) => vec![*op],
        Err(e) => return error_response(Error::BadRequest(format!("not an operation: {e}"))),
    };
    let _held = lock_file(&ws, &path).await;
    let (mut list, etag) = match load(&ws, &path).await {
        Ok(found) => found,
        Err(e) => return error_response(e),
    };
    let before = list.to_markdown();
    let mut outcomes = Vec::new();
    for op in ops {
        match list.apply(op) {
            Ok(created) => outcomes.push(json!({ "task": created })),
            Err(e) => return error_response(Error::BadRequest(e.0)),
        }
    }
    let after = list.to_markdown();
    let mut etag = etag;
    if after != before {
        match write_file_as(&ws, &path, after.as_bytes(), &caller, "todo").await {
            Ok(meta) => etag = meta.etag,
            Err(e) => return error_response(e),
        }
    }
    HttpResponse::Ok()
        .json(&json!({ "list": view_json(&list), "etag": etag, "outcomes": outcomes }))
}

/// Every todo file in the workspace (bounded), skipping hidden folders.
fn todo_files(root: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, rel)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let child = format!("{rel}/{name}");
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push((e.path(), child)),
                Ok(t)
                    if t.is_file()
                        && (is_todo(&name) || name.to_ascii_lowercase().ends_with(".md")) =>
                {
                    out.push(child)
                }
                _ => {}
            }
            if out.len() >= 2000 {
                return out;
            }
        }
    }
    out.sort();
    out
}

async fn agenda(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = match request_workspace(&state, &req).await {
        Ok(found) => found,
        Err(refusal) => return refusal,
    };
    let root = ws.fs.root().to_path_buf();
    let files = tokio::task::spawn_blocking(move || todo_files(&root))
        .await
        .unwrap_or_default();
    let mut tasks = Vec::new();
    for f in files {
        let Ok(path) = VfsPath::parse(&f) else {
            continue;
        };
        let Ok((bytes, _)) = read_file(&ws, &path).await else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let list_file = is_todo(&f);
        // A document only counts when it has open tasks at all.
        if !list_file && !text.contains("- [ ]") && !text.contains("* [ ]") {
            continue;
        }
        let mut list = TodoList::parse(&text);
        // Ids only matter where tasks can be ticked from here (todo files).
        if list_file {
            list.ensure_ids();
        }
        let title = list.title();
        for t in list.tasks().filter(|t| !t.done) {
            tasks.push(json!({ "path": f, "list": title, "task": t, "editable": list_file }));
        }
    }
    HttpResponse::Ok().json(&json!({ "tasks": tasks }))
}

struct TodoExtractor;

impl Extractor for TodoExtractor {
    fn matches(&self, name: &str, _mime: &str) -> bool {
        is_todo(name)
    }
    fn extract(&self, _name: &str, bytes: &[u8]) -> Option<Extracted> {
        Some(Extracted {
            text: String::from_utf8_lossy(bytes).into_owned(),
            links: vec![],
        })
    }
}

static NEW_LIST: &[u8] = b"---\ntitle: Untitled list\n---\n## To do\n\n## Later\n";

impl Plugin for Todo {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: "todo",
            name: "Todo lists",
            version: env!("CARGO_PKG_VERSION"),
            api: stilla_plugin_api::API_VERSION,
        }
    }

    fn register(&self, r: &mut Registrar) {
        r.file_handler(FileHandler {
            id: "todo.list".into(),
            name: "Todo list".into(),
            mimes: vec!["application/vnd.stilla.todo".into()],
            extensions: vec!["todo".into()],
            // Above the document editor for `.todo.md`.
            priority: 30,
            edits: true,
            immersive: false,
        })
        .routes(|cfg| {
            cfg.route("/list", web::get().to(get_list));
            cfg.route("/op", web::post().to(post_op));
            cfg.route("/agenda", web::get().to(agenda));
        })
        .extractor(TodoExtractor)
        .template(Template {
            id: "todo.list".into(),
            label: "Todo list".into(),
            file_name: "Untitled.todo.md".into(),
            content: NEW_LIST,
        })
        .ui(&UI);
    }
}
