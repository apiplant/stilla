//! `projects` (doc 09): requirements, use cases and actors of a product
//! tree in one `.sproj` YAML file, with issues on a kanban board.
//!
//! Routes (under `/p/projects`):
//! - `GET  /project?path=` → `{ project, etag, issues }` (`issues`: the live
//!   state of every linked card, by board and id)
//! - `POST /op?path=` (`Op` or `{ "ops": [...] }`)
//! - `POST /issue?path=` `{ product, code }`: a card for a requirement
//! - `POST /issues?path=` `{ product? }`: cards for every approved mandatory
//!   requirement without one
//! - `GET  /export?path=&format=md|csv|html`: an SRS document or a table
//!
//! When a card moves, the requirements it is linked to follow: all their
//! issues done → `implemented`; one reopened → back to `approved`.

pub mod diff;
pub mod export;
pub mod model;
pub mod store;

use std::collections::BTreeMap;

use include_dir::{Dir, include_dir};
use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_plugin_api::{
    AppState, Caller, Error, Extracted, Extractor, FileHandler, HostContext, Manifest, Plugin,
    Registrar, Result, State, Template, VfsPath, Workspace, error_response, host, lock_file,
    path_param, query_param, request_workspace, resolve_ref, write_file_as,
};
use stilla_plugin_kanban::{CardInput, Link, api as kanban};

pub use model::{Op, Project};

static UI: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../../../web/plugins/projects/dist");

pub struct Projects;

fn bad(e: model::OpError) -> Error {
    Error::BadRequest(e.0)
}

async fn load(ws: &Workspace, path: &VfsPath) -> Result<(Project, String)> {
    store::load(ws, path).await
}

/// Change a project under its lock; returns the project, its etag and what
/// each change returned.
async fn change(
    ws: &Workspace,
    path: &VfsPath,
    caller: Option<&Caller>,
    f: impl FnOnce(&mut Project) -> Result<Vec<Option<String>>>,
) -> Result<(Project, String, Vec<Option<String>>)> {
    let _held = lock_file(ws, path).await;
    let (mut project, etag) = load(ws, path).await?;
    let before = project.clone();
    let out = f(&mut project)?;
    if project == before {
        return Ok((project, etag, out));
    }
    let etag = store::save(ws, path, &project, &before, caller).await?;
    Ok((project, etag, out))
}

/// The live state of every card the project links to.
async fn issue_states(
    ws: &Workspace,
    caller: &stilla_plugin_api::Caller,
    project: &Project,
) -> serde_json::Value {
    let mut by_board: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (path, product) in project.products() {
        let Some(board) = project.board_for(&path) else {
            continue;
        };
        let ids = by_board.entry(board).or_default();
        for (_, r) in model::all_reqs(product) {
            ids.extend(r.issues.iter().cloned());
        }
    }
    let Ok(check) = stilla_plugin_api::folder_passwords::Check::load(ws.org, Some(caller)).await
    else {
        return json!({});
    };
    let mut out = serde_json::Map::new();
    for (board, ids) in by_board {
        if ids.is_empty() {
            continue;
        }
        let Ok(path) = resolve_ref(ws, &board).await else {
            continue;
        };
        if check.require_tree(&path).await.is_err()
            || stilla_plugin_api::access::acl(caller, ws.org, &path).await
                < stilla_plugin_api::access::Access::Read
        {
            continue;
        }
        let Ok(cards) = kanban::cards(ws, &path, &ids).await else {
            continue;
        };
        let mut m = serde_json::Map::new();
        for c in cards {
            m.insert(c.id.clone(), serde_json::to_value(&c).unwrap_or_default());
        }
        out.insert(board, serde_json::Value::Object(m));
    }
    serde_json::Value::Object(out)
}

macro_rules! ws_or_refuse {
    ($state:expr, $req:expr) => {
        match request_workspace(&$state, &$req).await {
            Ok(found) => found,
            Err(refusal) => return refusal,
        }
    };
}
macro_rules! ok_or_respond {
    ($e:expr) => {
        match $e {
            Ok(v) => v,
            Err(e) => return error_response(e),
        }
    };
}

async fn get_project(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    let (project, etag) = ok_or_respond!(load(&ws, &path).await);
    let issues = issue_states(&ws, &caller, &project).await;
    let file_id = host().files.db.file_id(ws.org, &path).await.ok();
    HttpResponse::Ok()
        .json(&json!({ "project": project, "etag": etag, "issues": issues, "file_id": file_id }))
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
    let (caller, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    let ops = match serde_json::from_slice::<OpBody>(&body) {
        Ok(OpBody::Many { ops }) => ops,
        Ok(OpBody::One(op)) => vec![*op],
        Err(e) => return error_response(Error::BadRequest(format!("not an operation: {e}"))),
    };
    let (project, etag, out) = ok_or_respond!(
        change(&ws, &path, Some(&caller), |p| {
            ops.into_iter().map(|op| p.apply(op).map_err(bad)).collect()
        })
        .await
    );
    let issues = issue_states(&ws, &caller, &project).await;
    let outcomes: Vec<_> = out
        .into_iter()
        .map(|code| json!({ "code": code }))
        .collect();
    HttpResponse::Ok()
        .json(&json!({ "project": project, "etag": etag, "issues": issues, "outcomes": outcomes }))
}

#[derive(Deserialize)]
struct IssueBody {
    product: String,
    code: String,
}

/// Mandatory → high, desirable → medium, optional → low.
fn card_priority(p: &str) -> Option<String> {
    Some(
        match p {
            "mandatory" => "high",
            "desirable" => "medium",
            "optional" => "low",
            _ => return None,
        }
        .into(),
    )
}

/// A card on the product's board for one requirement; the requirement
/// lists it in `issues`.
async fn create_issue(
    ws: &Workspace,
    path: &VfsPath,
    product: &str,
    code: &str,
    caller: &Caller,
) -> Result<kanban::CardRef> {
    let (project, _) = load(ws, path).await?;
    let board = project.board_for(product).ok_or_else(|| {
        Error::BadRequest(format!(
            "{product} has no board: set one in the product settings"
        ))
    })?;
    let board_path = resolve_ref(ws, &board).await?;
    stilla_plugin_api::access::require(
        caller,
        ws.org,
        &board_path,
        stilla_plugin_api::access::Access::Write,
    )
    .await?;
    stilla_plugin_api::folder_passwords::Check::load(ws.org, Some(caller))
        .await?
        .require_tree(&board_path)
        .await?;
    // A board named but not there yet: start it, numbered with the root key.
    if !ws.fs.exists(&board_path).await? {
        let b = stilla_plugin_kanban::Board::new(
            &format!("{} issues", project.product.name),
            &project.product.key,
        );
        write_file_as(ws, &board_path, &b.to_yaml(), caller, "projects").await?;
    }
    let p = project.product(product).map_err(bad)?;
    let r = model::find_req(&p.requirements, code)
        .ok_or_else(|| Error::NotFound(format!("requirement {code}")))?;
    // `[WEB.R0F1]`: the code without the root key.
    let short = match product.split_once('.') {
        Some((_, rest)) => format!("{rest}.{code}"),
        None => code.to_string(),
    };
    let file_id = host().files.db.file_id(ws.org, path).await?;
    let mut description = r.description.clone();
    if !r.acceptance.is_empty() {
        description.push_str("\n\n**Acceptance**\n\n");
        for a in &r.acceptance {
            description.push_str(&format!("- {a}\n"));
        }
    }
    let card = kanban::create_card_as(
        ws,
        &board_path,
        CardInput {
            title: format!("[{short}] {}", r.title),
            description: description.trim().to_string(),
            priority: card_priority(&r.priority),
            labels: vec![],
            links: vec![Link {
                kind: "requirement".into(),
                reference: format!("stilla://f/{file_id}#{product}.{code}"),
            }],
            ..Default::default()
        },
        caller,
    )
    .await?;
    let id = card.id.clone();
    let (product, code) = (product.to_string(), code.to_string());
    change(ws, path, Some(caller), move |p| {
        let prod = p.product_mut(&product).map_err(bad)?;
        let r = model::find_req_mut(&mut prod.requirements, &code)
            .ok_or_else(|| Error::NotFound(format!("requirement {code}")))?;
        if !r.issues.contains(&id) {
            r.issues.push(id);
        }
        Ok(vec![])
    })
    .await?;
    Ok(card)
}

async fn post_issue(
    state: State<AppState>,
    req: HttpRequest,
    body: ntex::util::Bytes,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    let Ok(b) = serde_json::from_slice::<IssueBody>(&body) else {
        return error_response(Error::BadRequest("expected { product, code }".into()));
    };
    let card = ok_or_respond!(create_issue(&ws, &path, &b.product, &b.code, &caller).await);
    HttpResponse::Ok().json(&json!({ "card": card }))
}

#[derive(Deserialize, Default)]
struct BulkBody {
    #[serde(default)]
    product: Option<String>,
}

async fn post_issues(
    state: State<AppState>,
    req: HttpRequest,
    body: ntex::util::Bytes,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    let b: BulkBody = serde_json::from_slice(&body).unwrap_or_default();
    let (project, _) = ok_or_respond!(load(&ws, &path).await);
    let mut todo = Vec::new();
    for (ppath, product) in project.products() {
        if b.product
            .as_ref()
            .is_some_and(|only| !ppath.starts_with(only.as_str()))
        {
            continue;
        }
        for (_, r) in model::all_reqs(product) {
            if r.status == "approved" && r.priority == "mandatory" && r.issues.is_empty() {
                todo.push((ppath.clone(), r.code.clone()));
            }
        }
    }
    let mut created = Vec::new();
    for (product, code) in todo {
        created.push(ok_or_respond!(
            create_issue(&ws, &path, &product, &code, &caller).await
        ));
    }
    HttpResponse::Ok().json(&json!({ "created": created }))
}

/// `POST /snapshot?path=`: the SRS as a document next to the project
/// (`Name SRS 2026-11-15.sdoc`), editable and versioned like any other.
async fn post_snapshot(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    let (project, _) = ok_or_respond!(load(&ws, &path).await);
    let stem = path.name().trim_end_matches(".sproj").to_string();
    let day = chrono_day();
    let parent = path
        .parent()
        .unwrap_or_else(|| VfsPath::parse("/").expect("root"));
    let mut target = ok_or_respond!(parent.join(&format!("{stem} SRS {day}.sdoc")));
    let mut n = 2;
    while ws.fs.exists(&target).await.unwrap_or(false) {
        target = ok_or_respond!(parent.join(&format!("{stem} SRS {day} ({n}).sdoc")));
        n += 1;
    }
    ok_or_respond!(
        write_file_as(
            &ws,
            &target,
            export::sdoc(&project).as_bytes(),
            &caller,
            "projects"
        )
        .await
    );
    HttpResponse::Ok().json(&json!({ "path": target }))
}

fn chrono_day() -> String {
    // Days since the epoch → a civil date, without a time crate.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

async fn get_export(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    let (project, _) = ok_or_respond!(load(&ws, &path).await);
    let stem = path.name().trim_end_matches(".sproj").to_string();
    let (body, mime, ext) = match query_param(&req, "format").as_deref() {
        Some("csv") => (export::csv(&project), "text/csv; charset=utf-8", "csv"),
        Some("html") => (export::html(&project), "text/html; charset=utf-8", "html"),
        Some("sdoc") => (
            export::sdoc(&project),
            "application/vnd.stilla.doc+json",
            "sdoc",
        ),
        _ => (
            export::markdown(&project),
            "text/markdown; charset=utf-8",
            "md",
        ),
    };
    HttpResponse::Ok()
        .header("content-type", mime)
        .header(
            "content-disposition",
            format!("attachment; filename=\"{}.{ext}\"", stem.replace('"', "")),
        )
        .body(body)
}

/// `GET /history?path=&key=SHELF.WEB.R1`: every version that changed one
/// requirement or use case, newest first, with what changed.
async fn get_history(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = ws_or_refuse!(state, req);
    let path = ok_or_respond!(path_param(&req));
    let Some(key) = query_param(&req, "key") else {
        return error_response(Error::BadRequest("missing ?key=".into()));
    };
    if store::is_folder(&ws, &path).await {
        // Each requirement is its own file there: its history is that file's.
        return HttpResponse::Ok().json(&json!({ "entries": [], "folder": true }));
    }
    let versions = ok_or_respond!(stilla_plugin_api::file_versions(&ws, &path).await);
    // The last 120 versions are plenty for a requirement's story.
    let versions: Vec<_> = versions
        .into_iter()
        .rev()
        .take(120)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let mut entries = Vec::new();
    let mut previous: Option<Project> = None;
    for v in versions {
        let Ok(bytes) = stilla_plugin_api::version_bytes(&ws, v.id).await else {
            continue;
        };
        let Ok(now) = Project::parse(&bytes) else {
            continue;
        };
        if let Some(before) = &previous {
            for c in diff::diff(before, &now)
                .into_iter()
                .filter(|c| c.key == key)
            {
                entries.push(json!({
                    "seq": v.seq,
                    "at": v.created_at,
                    "author": v.author_user_id,
                    "source": v.source,
                    "op": c.op,
                    "details": c.details,
                }));
            }
        } else {
            // The first version we see: was it there already?
            let exists = now.products().iter().any(|(p, prod)| {
                model::all_reqs(prod)
                    .iter()
                    .any(|(_, r)| format!("{p}.{}", r.code) == key)
                    || prod
                        .use_cases
                        .iter()
                        .any(|u| format!("{p}.{}", u.code) == key)
            });
            if exists {
                entries.push(json!({ "seq": v.seq, "at": v.created_at, "author": v.author_user_id, "source": v.source, "op": "present", "details": [] }));
            }
        }
        previous = Some(now);
    }
    entries.reverse();
    // Names for authors.
    let mut names = serde_json::Map::new();
    for e in &entries {
        if let Some(id) = e["author"].as_str()
            && !names.contains_key(id)
            && let Ok(uuid) = uuid::Uuid::parse_str(id)
            && let Some(h) = stilla_plugin_api::user_handle(Some(uuid)).await
        {
            names.insert(id.to_string(), h.into());
        }
    }
    HttpResponse::Ok().json(&json!({ "entries": entries, "people": names }))
}

/// A card moved: the requirements it is linked to follow.
async fn card_moved(m: kanban::CardMoved) -> Result<()> {
    let ws = host().workspaces.get_known(m.org).await?;
    let board = kanban::load(&ws, &m.board).await?;
    let Some(card) = board.card(&m.card) else {
        return Ok(());
    };
    for link in card.links.iter().filter(|l| l.kind == "requirement") {
        let Some((file, fq)) = link.reference.split_once('#') else {
            continue;
        };
        let Ok(path) = resolve_ref(&ws, file).await else {
            continue;
        };
        let Some((product, code)) = fq.rsplit_once('.') else {
            continue;
        };
        let (project, _) = load(&ws, &path).await?;
        let Ok(p) = project.product(product) else {
            continue;
        };
        let Some(r) = model::find_req(&p.requirements, code) else {
            continue;
        };
        let Some(board_ref) = project.board_for(product) else {
            continue;
        };
        let Ok(board_path) = resolve_ref(&ws, &board_ref).await else {
            continue;
        };
        let states = kanban::cards(&ws, &board_path, &r.issues).await?;
        let all_done = !states.is_empty() && states.iter().all(|c| c.done || c.archived);
        let sync = project.sync.clone().unwrap_or_default();
        if !sync.enabled {
            return Ok(());
        }
        let next = if all_done && sync.from.contains(&r.status) && r.status != sync.done {
            sync.done.clone()
        } else if !all_done && r.status == sync.done && sync.reopened != sync.done {
            sync.reopened.clone()
        } else {
            continue;
        };
        let op = Op::UpdateRequirement {
            product: product.into(),
            code: code.into(),
            patch: model::ReqPatch {
                status: Some(next.clone()),
                ..Default::default()
            },
        };
        change(&ws, &path, None, |p| Ok(vec![p.apply(op).map_err(bad)?])).await?;
        tracing::info!(%path, code = fq, status = %next, "requirement follows its issues");
    }
    Ok(())
}

/// Search: `SHELF.WEB.R0F1 Support OAuth`, each requirement and use case.
struct ProjectExtractor;

impl Extractor for ProjectExtractor {
    fn matches(&self, name: &str, _mime: &str) -> bool {
        name.to_ascii_lowercase().ends_with(".sproj")
    }
    fn extract(&self, _name: &str, bytes: &[u8]) -> Option<Extracted> {
        let project = Project::parse(bytes).ok()?;
        let mut text = String::new();
        for (path, p) in project.products() {
            text.push_str(&format!("{path} {}\n{}\n", p.name, p.description));
            for (_, r) in model::all_reqs(p) {
                text.push_str(&format!(
                    "{path}.{} {} type:{} priority:{} status:{}\n{}\n",
                    r.code, r.title, r.kind, r.priority, r.status, r.description
                ));
            }
            for u in &p.use_cases {
                text.push_str(&format!("{path}.{} {} {}\n", u.code, u.title, u.goal));
            }
        }
        Some(Extracted {
            text,
            links: vec![],
        })
    }
}

static NEW_PROJECT: std::sync::LazyLock<Vec<u8>> = std::sync::LazyLock::new(|| {
    let mut p = Project::new("PROJ", "Untitled project");
    p.id.clear();
    p.to_yaml()
});

impl Plugin for Projects {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: "projects",
            name: "Projects",
            version: env!("CARGO_PKG_VERSION"),
            api: stilla_plugin_api::API_VERSION,
        }
    }

    fn register(&self, r: &mut Registrar) {
        r.file_handler(FileHandler {
            id: "projects.project".into(),
            name: "Requirements & use cases".into(),
            mimes: vec![
                "application/vnd.stilla.project+yaml".into(),
                "inode/x-stilla-project".into(),
            ],
            extensions: vec!["sproj".into()],
            priority: 20,
            edits: true,
            immersive: false,
        })
        .routes(|cfg| {
            cfg.route("/project", web::get().to(get_project));
            cfg.route("/op", web::post().to(post_op));
            cfg.route("/issue", web::post().to(post_issue));
            cfg.route("/issues", web::post().to(post_issues));
            cfg.route("/export", web::get().to(get_export));
            cfg.route("/history", web::get().to(get_history));
            cfg.route("/snapshot", web::post().to(post_snapshot));
        })
        .extractor(ProjectExtractor)
        .differ(diff::ProjectDiffer)
        .template(Template {
            id: "projects.project".into(),
            label: "Project (requirements)".into(),
            file_name: "Untitled.sproj".into(),
            content: NEW_PROJECT.as_slice(),
        })
        .template(Template {
            id: "projects.example".into(),
            label: "Example project (ShelfApp)".into(),
            file_name: "ShelfApp.sproj".into(),
            content: export::EXAMPLE.as_bytes(),
        })
        .ui(&UI);
    }

    fn init(&self, _host: &HostContext) -> anyhow::Result<()> {
        let mut moves = kanban::on_card_moved();
        ntex::rt::spawn(async move {
            loop {
                match moves.recv().await {
                    Ok(m) => {
                        if let Err(e) = card_moved(m).await {
                            tracing::warn!(error = %e, "could not sync a requirement with its card");
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
        });
        Ok(())
    }
}
