//! Browser edits, commits, and pull requests for workspace Git repositories.

use std::path::{Path, PathBuf};

use git2::{BranchType, ObjectType, Oid, Repository, Signature, Tree};
use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::{Value, json};
use stilla_core::{Error, VfsPath};
use stilla_plugin_api::{AppState, Caller, State, Workspace};
use uuid::Uuid;

const MAX_EDIT: usize = 2 * 1024 * 1024;
const MAX_UPLOAD: usize = 32 * 1024 * 1024;

pub fn routes(cfg: &mut web::ServiceConfig<apiplant_server::Shared>) {
    cfg.service(
        web::resource("/api/fs/git/pulls")
            .route(web::get().to(list_pulls))
            .route(web::post().to(create_pull)),
    )
    .route("/api/fs/git/pulls/{id}", web::patch().to(update_pull))
    .service(
        web::resource("/api/fs/git/pulls/{id}/comments")
            .route(web::get().to(list_pull_comments))
            .route(web::post().to(create_pull_comment)),
    )
    .route("/api/fs/git/pulls/{id}/merge", web::post().to(merge_pull))
    .route("/api/fs/git/commit", web::post().to(commit_edit))
    .route("/api/fs/git/commit-batch", web::post().to(commit_batch))
    .route("/api/fs/git/branch", web::post().to(create_branch))
    .route("/api/fs/git/tag", web::post().to(create_tag))
    .route("/api/fs/git/revert", web::post().to(revert_commit))
    .route("/api/fs/git/upload", web::post().to(upload_file));
}

#[derive(Deserialize)]
struct RepoQuery {
    path: String,
}

#[derive(Deserialize)]
struct PullInput {
    title: String,
    #[serde(default)]
    body: String,
    source_branch: String,
    target_branch: String,
}

#[derive(Deserialize)]
struct PullUpdate {
    state: Option<String>,
    title: Option<String>,
    body: Option<String>,
}

#[derive(Deserialize)]
struct CommitInput {
    path: String,
    item: String,
    branch: String,
    message: String,
    base_revision: String,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    delete: bool,
}

#[derive(Deserialize)]
struct BatchEdit {
    item: String,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    delete: bool,
}

#[derive(Deserialize)]
struct BatchCommitInput {
    path: String,
    branch: String,
    message: String,
    base_revision: String,
    edits: Vec<BatchEdit>,
}

#[derive(Deserialize)]
struct BranchInput {
    path: String,
    name: String,
    #[serde(default = "default_revision")]
    revision: String,
}

#[derive(Deserialize)]
struct TagInput {
    path: String,
    name: String,
    revision: String,
    #[serde(default)]
    message: String,
}

#[derive(Deserialize)]
struct RevertInput {
    path: String,
    branch: String,
    commit: String,
    message: String,
}

fn default_revision() -> String {
    "HEAD".into()
}

#[derive(Deserialize)]
struct UploadQuery {
    path: String,
    item: String,
    branch: String,
    message: String,
}

async fn repository(
    state: &AppState,
    req: &HttpRequest,
    query: &RepoQuery,
    write: bool,
) -> Result<(Caller, std::sync::Arc<Workspace>, VfsPath, PathBuf), HttpResponse> {
    let (caller, workspace) = crate::fs::workspace(state, req).await?;
    let path = VfsPath::parse(&query.path).map_err(crate::fs::fail)?;
    let who = stilla_plugin_api::access::Who::of(&caller, workspace.org);
    let host = if write {
        crate::git::repository_for_write(&who, &workspace, &path).await
    } else {
        crate::git::repository_for(&who, &workspace, &path).await
    }
    .map_err(crate::fs::fail)?;
    Ok((caller, workspace, path, host))
}

fn valid_branch(repo: &Repository, reference: &str) -> Result<(), String> {
    let short = reference
        .strip_prefix("refs/heads/")
        .ok_or("Choose a local branch")?;
    let branch = repo
        .find_branch(short, BranchType::Local)
        .map_err(|_| "That branch no longer exists")?;
    if branch.get().peel_to_commit().is_err() {
        return Err("That branch has no commits yet".into());
    }
    Ok(())
}

fn open_repository(host: &Path) -> Result<Repository, String> {
    let dir = crate::git::local_git_dir(host).ok_or("Repository is unavailable")?;
    Repository::open_ext(
        &dir,
        git2::RepositoryOpenFlags::NO_SEARCH
            | git2::RepositoryOpenFlags::BARE
            | git2::RepositoryOpenFlags::NO_DOTGIT,
        std::iter::empty::<&Path>(),
    )
    .map_err(|err| format!("Git could not open this repository: {err}"))
}

async fn identity(state: &AppState, caller: &Caller) -> (String, String) {
    let Some(user) = caller.user_id() else {
        return ("Stilla user".into(), "user@stilla.invalid".into());
    };
    let Some(resource) = state.app.resources.get("user") else {
        return ("Stilla user".into(), format!("{user}@stilla.invalid"));
    };
    let table = format!("\"{}\"", resource.table_name().replace('"', "\"\""));
    let rows = crate::fs::files().db.query(
        &format!("SELECT coalesce(nullif(display_name, ''), split_part(email, '@', 1)) AS name, email FROM {table} WHERE id = $1::uuid"),
        &[json!(user)],
    ).await.unwrap_or_default();
    let row = rows.first();
    let email = row
        .and_then(|r| r["email"].as_str())
        .unwrap_or("user@stilla.invalid")
        .to_owned();
    let name = row
        .and_then(|r| r["name"].as_str())
        .unwrap_or("Stilla user")
        .to_owned();
    (name, email)
}

#[derive(Deserialize)]
struct CommentInput {
    body: String,
}

async fn list_pull_comments(
    state: State<AppState>,
    req: HttpRequest,
    query: web::types::Query<RepoQuery>,
) -> HttpResponse {
    let (_, ws, path, _) = try_or!(repository(&state, &req, &query, false).await);
    let Some(id) = req
        .match_info()
        .get("id")
        .and_then(|id| Uuid::parse_str(id).ok())
    else {
        return HttpResponse::NotFound().build();
    };
    let comments = vfs!(
        crate::fs::files()
            .db
            .query(
                "SELECT c.id::text, c.author, c.body, c.created_at::text
         FROM stilla_git_pull_comment c JOIN stilla_git_pull_request p ON p.id = c.pull_request_id
         WHERE p.id = $1::uuid AND p.organization_id = $2::uuid AND p.repository_path = $3
         ORDER BY c.created_at, c.id",
                &[json!(id), json!(ws.org), json!(path.as_str())],
            )
            .await
    );
    HttpResponse::Ok()
        .header("Cache-Control", "no-store")
        .json(&json!({ "comments": comments }))
}

async fn create_pull_comment(
    state: State<AppState>,
    req: HttpRequest,
    query: web::types::Query<RepoQuery>,
    input: web::types::Json<CommentInput>,
) -> HttpResponse {
    let (caller, ws, path, _) = try_or!(repository(&state, &req, &query, false).await);
    if caller.user_id().is_none() {
        return crate::fs::fail(Error::Unauthorized);
    }
    let Some(id) = req
        .match_info()
        .get("id")
        .and_then(|id| Uuid::parse_str(id).ok())
    else {
        return HttpResponse::NotFound().build();
    };
    let body = input.body.trim();
    if body.is_empty() || body.chars().count() > 10_000 || body.contains(char::from(0)) {
        return crate::fs::fail(Error::BadRequest(
            "Enter a comment up to 10,000 characters".into(),
        ));
    }
    let (author, _) = identity(&state, &caller).await;
    let rows = vfs!(
        crate::fs::files()
            .db
            .query(
                "INSERT INTO stilla_git_pull_comment (id, pull_request_id, author, body)
         SELECT $4::uuid, id, $5, $6 FROM stilla_git_pull_request
         WHERE id = $1::uuid AND organization_id = $2::uuid AND repository_path = $3
         RETURNING id::text, author, body, created_at::text",
                &[
                    json!(id),
                    json!(ws.org),
                    json!(path.as_str()),
                    json!(Uuid::new_v4()),
                    json!(author),
                    json!(body)
                ],
            )
            .await
    );
    match rows.first() {
        Some(comment) => HttpResponse::Created().json(comment),
        None => HttpResponse::NotFound().build(),
    }
}

async fn list_pulls(
    state: State<AppState>,
    req: HttpRequest,
    query: web::types::Query<RepoQuery>,
) -> HttpResponse {
    let (_, ws, path, _) = try_or!(repository(&state, &req, &query, false).await);
    let sql = "SELECT p.id::text AS id, p.title, p.body, p.source_branch, p.target_branch, p.state, p.author, \
         p.created_at::text AS created_at, p.updated_at::text AS updated_at, p.merged_at::text AS merged_at, \
         p.merge_commit \
         FROM stilla_git_pull_request p \
         WHERE p.organization_id = $1::uuid AND p.repository_path = $2 ORDER BY p.created_at DESC LIMIT 200";
    let pulls = vfs!(
        crate::fs::files()
            .db
            .query(&sql, &[json!(ws.org), json!(path.as_str())])
            .await
    );
    HttpResponse::Ok()
        .header("Cache-Control", "no-store")
        .json(&json!({"pull_requests": pulls}))
}

async fn create_pull(
    state: State<AppState>,
    req: HttpRequest,
    query: web::types::Query<RepoQuery>,
    body: web::types::Json<PullInput>,
) -> HttpResponse {
    let (caller, ws, path, host) = try_or!(repository(&state, &req, &query, true).await);
    let Some(user) = caller.user_id() else {
        return crate::fs::fail(Error::Unauthorized);
    };
    let (author, _) = identity(&state, &caller).await;
    let title = body.title.trim();
    let source = body.source_branch.trim();
    let target = body.target_branch.trim();
    if title.is_empty() || title.chars().count() > 200 || body.body.len() > 20_000 {
        return crate::fs::fail(Error::BadRequest(
            "A pull request needs a title (up to 200 characters) and a description under 20 KiB"
                .into(),
        ));
    }
    if source == target {
        return crate::fs::fail(Error::BadRequest(
            "Choose different source and target branches".into(),
        ));
    }
    let source_owned = source.to_owned();
    let target_owned = target.to_owned();
    let git_check = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let repo = open_repository(&host)?;
        valid_branch(&repo, &source_owned)?;
        valid_branch(&repo, &target_owned)
    })
    .await;
    match git_check {
        Ok(Ok(())) => {}
        Ok(Err(error)) => return crate::fs::fail(Error::BadRequest(error.into())),
        Err(error) => {
            return HttpResponse::InternalServerError().json(&json!({"error": error.to_string()}));
        }
    }
    let id = Uuid::new_v4();
    vfs!(crate::fs::files().db.execute(
        "INSERT INTO stilla_git_pull_request (id, organization_id, repository_path, title, body, source_branch, target_branch, created_by, author) \
         VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6, $7, $8::uuid, $9)",
        &[json!(id), json!(ws.org), json!(path.as_str()), json!(title), json!(body.body.trim()), json!(source), json!(target), json!(user), json!(author)],
    ).await);
    HttpResponse::Created().json(&json!({"id": id, "title": title, "body": body.body.trim(), "source_branch": source, "target_branch": target, "state": "open"}))
}

async fn update_pull(
    state: State<AppState>,
    req: HttpRequest,
    query: web::types::Query<RepoQuery>,
    body: web::types::Json<PullUpdate>,
) -> HttpResponse {
    let (_, ws, path, _) = try_or!(repository(&state, &req, &query, true).await);
    let Some(id) = req
        .match_info()
        .get("id")
        .and_then(|id| Uuid::parse_str(id).ok())
    else {
        return HttpResponse::NotFound().build();
    };
    if body
        .state
        .as_deref()
        .is_some_and(|state| state != "open" && state != "closed")
    {
        return crate::fs::fail(Error::BadRequest(
            "Pull requests can be opened or closed".into(),
        ));
    }
    let title = body.title.as_deref().map(str::trim);
    let description = body.body.as_deref().map(str::trim);
    if title.is_some_and(|title| title.is_empty() || title.chars().count() > 200)
        || description.is_some_and(|body| body.len() > 20_000)
        || (body.state.is_none() && title.is_none() && description.is_none())
    {
        return crate::fs::fail(Error::BadRequest(
            "Provide a pull request change with a title up to 200 characters and description under 20 KiB".into(),
        ));
    }
    let count = vfs!(crate::fs::files().db.execute(
        "UPDATE stilla_git_pull_request SET \
            state = coalesce($4, state), title = coalesce($5, title), body = coalesce($6, body), updated_at = now() \
         WHERE id = $1::uuid AND organization_id = $2::uuid AND repository_path = $3 \
           AND (state <> 'merged' OR $4 IS NULL)",
        &[json!(id), json!(ws.org), json!(path.as_str()), json!(body.state), json!(title), json!(description)],
    ).await);
    if count == 0 {
        HttpResponse::NotFound().build()
    } else {
        HttpResponse::Ok()
            .json(&json!({"id": id, "state": body.state, "title": title, "body": description}))
    }
}

async fn merge_pull(
    state: State<AppState>,
    req: HttpRequest,
    query: web::types::Query<RepoQuery>,
) -> HttpResponse {
    let (caller, ws, path, host) = try_or!(repository(&state, &req, &query, true).await);
    let Some(id) = req
        .match_info()
        .get("id")
        .and_then(|id| Uuid::parse_str(id).ok())
    else {
        return HttpResponse::NotFound().build();
    };
    let rows = vfs!(crate::fs::files().db.query(
        "SELECT title, source_branch, target_branch FROM stilla_git_pull_request WHERE id = $1::uuid AND organization_id = $2::uuid AND repository_path = $3 AND state = 'open'",
        &[json!(id), json!(ws.org), json!(path.as_str())],
    ).await);
    let Some(row) = rows.first() else {
        return HttpResponse::NotFound().build();
    };
    let title = row["title"].as_str().unwrap_or("Pull request").to_owned();
    let source = row["source_branch"].as_str().unwrap_or_default().to_owned();
    let target = row["target_branch"].as_str().unwrap_or_default().to_owned();
    let (author, email) = identity(&state, &caller).await;
    let merge_message = format!("Merge pull request {id}: {title}");
    let merge_result = tokio::task::spawn_blocking(move || {
        let repo = open_repository(&host)?;
        let signature = Signature::now(&author, &email).map_err(|error| error.to_string())?;
        merge_branch(&repo, &source, &target, &signature, &merge_message).map(|id| id.to_string())
    })
    .await;
    let commit = match merge_result {
        Ok(Ok(commit)) => commit,
        Ok(Err(error)) if error == "CONFLICT" => return HttpResponse::Conflict().json(&json!({"error": "This pull request has merge conflicts. Resolve them on the source branch, then try again."})),
        Ok(Err(error)) => return HttpResponse::BadRequest().json(&json!({"error": error})),
        Err(error) => return HttpResponse::InternalServerError().json(&json!({"error": error.to_string()})),
    };
    vfs!(crate::fs::files().db.execute(
        "UPDATE stilla_git_pull_request SET state = 'merged', merged_at = now(), updated_at = now(), merge_commit = $4 WHERE id = $1::uuid AND organization_id = $2::uuid AND repository_path = $3 AND state = 'open'",
        &[json!(id), json!(ws.org), json!(path.as_str()), json!(commit)],
    ).await);
    HttpResponse::Ok().json(&json!({"id": id, "state": "merged", "merge_commit": commit}))
}

async fn commit_edit(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<CommitInput>,
) -> HttpResponse {
    let query = RepoQuery {
        path: body.path.clone(),
    };
    let (caller, _, _, host) = try_or!(repository(&state, &req, &query, true).await);
    if caller.user_id().is_none() {
        return crate::fs::fail(Error::Unauthorized);
    }
    let content = if body.delete {
        if body.content.is_some() {
            return crate::fs::fail(Error::BadRequest(
                "A delete cannot include file content".into(),
            ));
        }
        None
    } else {
        let Some(content) = body.content.as_ref() else {
            return crate::fs::fail(Error::BadRequest("File content is required".into()));
        };
        if content.len() > MAX_EDIT {
            return crate::fs::fail(Error::TooLarge(
                "Browser editor files are limited to 2 MiB".into(),
            ));
        }
        Some(content.as_bytes().to_vec())
    };
    let (author, email) = identity(&state, &caller).await;
    let item = body.item.clone();
    let branch = body.branch.clone();
    let base_revision = body.base_revision.clone();
    let message = body.message.trim().to_owned();
    if let Err(error) = check_commit_message(&message) {
        return crate::fs::fail(error);
    }
    match tokio::task::spawn_blocking(move || {
        commit_blob(
            &host,
            &item,
            &branch,
            content.as_deref(),
            Some(base_revision.as_str()),
            &author,
            &email,
            &message,
        )
    })
    .await
    {
        Ok(Ok(commit)) => HttpResponse::Created().json(&json!({"commit": commit})),
        Ok(Err(error)) if error.starts_with("CONFLICT:") => {
            HttpResponse::Conflict().json(&json!({"error": error.trim_start_matches("CONFLICT: ")}))
        }
        Ok(Err(error)) => HttpResponse::BadRequest().json(&json!({"error": error})),
        Err(error) => {
            HttpResponse::InternalServerError().json(&json!({"error": error.to_string()}))
        }
    }
}

async fn commit_batch(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<BatchCommitInput>,
) -> HttpResponse {
    let query = RepoQuery {
        path: body.path.clone(),
    };
    let (caller, _, _, host) = try_or!(repository(&state, &req, &query, true).await);
    if caller.user_id().is_none() {
        return crate::fs::fail(Error::Unauthorized);
    }
    if body.edits.is_empty() || body.edits.len() > 100 {
        return crate::fs::fail(Error::BadRequest(
            "A batch must contain between 1 and 100 file changes".into(),
        ));
    }
    let message = body.message.trim().to_owned();
    if let Err(error) = check_commit_message(&message) {
        return crate::fs::fail(error);
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut edits = Vec::with_capacity(body.edits.len());
    let mut total = 0usize;
    for edit in &body.edits {
        if edit.delete == edit.content.is_some() {
            return crate::fs::fail(Error::BadRequest(
                "Each file change must contain content or be marked for deletion".into(),
            ));
        }
        let path = match VfsPath::parse(&edit.item) {
            Ok(path) if !path.is_root() => path,
            _ => {
                return crate::fs::fail(Error::BadRequest(
                    "Choose a valid file path for every change".into(),
                ));
            }
        };
        let item = path.as_str().trim_start_matches('/').to_owned();
        if !seen.insert(item.clone()) {
            return crate::fs::fail(Error::BadRequest(
                "A batch cannot change the same file more than once".into(),
            ));
        }
        let content = match edit.content.as_deref() {
            Some(content) if content.len() <= MAX_EDIT => {
                total = total.saturating_add(content.len());
                Some(content.as_bytes().to_vec())
            }
            Some(_) => {
                return crate::fs::fail(Error::TooLarge(
                    "Each edited file is limited to 2 MiB".into(),
                ));
            }
            None => None,
        };
        if total > 16 * 1024 * 1024 {
            return crate::fs::fail(Error::TooLarge(
                "A multi-file commit is limited to 16 MiB of text".into(),
            ));
        }
        edits.push((item, content));
    }
    let (author, email) = identity(&state, &caller).await;
    let branch = body.branch.clone();
    let base_revision = body.base_revision.clone();
    match tokio::task::spawn_blocking(move || {
        commit_blobs(
            &host,
            &branch,
            &edits,
            Some(base_revision.as_str()),
            &author,
            &email,
            &message,
        )
    })
    .await
    {
        Ok(Ok(commit)) => HttpResponse::Created().json(&json!({"commit": commit})),
        Ok(Err(error)) if error.starts_with("CONFLICT:") => {
            HttpResponse::Conflict().json(&json!({"error": error.trim_start_matches("CONFLICT: ")}))
        }
        Ok(Err(error)) => HttpResponse::BadRequest().json(&json!({"error": error})),
        Err(error) => {
            HttpResponse::InternalServerError().json(&json!({"error": error.to_string()}))
        }
    }
}

async fn create_branch(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<BranchInput>,
) -> HttpResponse {
    let query = RepoQuery {
        path: body.path.clone(),
    };
    let (caller, _, _, host) = try_or!(repository(&state, &req, &query, true).await);
    if caller.user_id().is_none() {
        return crate::fs::fail(Error::Unauthorized);
    }
    let name = body.name.trim().to_owned();
    if let Err(error) = check_short_ref("branch", &name) {
        return crate::fs::fail(error);
    }
    let revision = body.revision.trim().to_owned();
    let created = tokio::task::spawn_blocking(move || -> Result<String, String> {
        let repo = open_repository(&host)?;
        let commit = resolve_commit(&repo, &revision)?;
        let branch = repo
            .branch(&name, &commit, false)
            .map_err(|error| format!("Could not create branch: {error}"))?;
        branch
            .get()
            .name()
            .map(str::to_owned)
            .ok_or_else(|| "The branch name is not valid UTF-8".into())
    })
    .await;
    match created {
        Ok(Ok(reference)) => HttpResponse::Created().json(&json!({"name": reference})),
        Ok(Err(error)) => HttpResponse::BadRequest().json(&json!({"error": error})),
        Err(error) => {
            HttpResponse::InternalServerError().json(&json!({"error": error.to_string()}))
        }
    }
}

async fn create_tag(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<TagInput>,
) -> HttpResponse {
    let query = RepoQuery {
        path: body.path.clone(),
    };
    let (caller, _, _, host) = try_or!(repository(&state, &req, &query, true).await);
    if caller.user_id().is_none() {
        return crate::fs::fail(Error::Unauthorized);
    }
    let name = body.name.trim().to_owned();
    if let Err(error) = check_short_ref("tag", &name) {
        return crate::fs::fail(error);
    }
    let message = body.message.trim().to_owned();
    if message.is_empty() || message.chars().count() > 10_000 || message.contains('\0') {
        return crate::fs::fail(Error::BadRequest(
            "Enter an annotated tag message (up to 10,000 characters)".into(),
        ));
    }
    let revision = body.revision.trim().to_owned();
    let (author, email) = identity(&state, &caller).await;
    let result_name = name.clone();
    let created = tokio::task::spawn_blocking(move || -> Result<String, String> {
        let repo = open_repository(&host)?;
        let commit = resolve_commit(&repo, &revision)?;
        let signature = Signature::now(&author, &email).map_err(|error| error.to_string())?;
        let id = repo
            .tag(&name, commit.as_object(), &signature, &message, false)
            .map_err(|error| format!("Could not create tag: {error}"))?;
        Ok(id.to_string())
    })
    .await;
    match created {
        Ok(Ok(id)) => HttpResponse::Created()
            .json(&json!({"name": format!("refs/tags/{result_name}"), "id": id})),
        Ok(Err(error)) => HttpResponse::BadRequest().json(&json!({"error": error})),
        Err(error) => {
            HttpResponse::InternalServerError().json(&json!({"error": error.to_string()}))
        }
    }
}

async fn revert_commit(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<RevertInput>,
) -> HttpResponse {
    let query = RepoQuery {
        path: body.path.clone(),
    };
    let (caller, _, _, host) = try_or!(repository(&state, &req, &query, true).await);
    if caller.user_id().is_none() {
        return crate::fs::fail(Error::Unauthorized);
    }
    let branch = body.branch.trim().to_owned();
    if !branch.starts_with("refs/heads/") {
        return crate::fs::fail(Error::BadRequest(
            "Choose a local branch to receive the revert".into(),
        ));
    }
    let commit = body.commit.trim().to_owned();
    let message = body.message.trim().to_owned();
    if let Err(error) = check_commit_message(&message) {
        return crate::fs::fail(error);
    }
    let (author, email) = identity(&state, &caller).await;
    let reverted = tokio::task::spawn_blocking(move || {
        revert_on_branch(&host, &branch, &commit, &author, &email, &message)
    })
    .await;
    match reverted {
        Ok(Ok(commit)) => HttpResponse::Created().json(&json!({"commit": commit})),
        Ok(Err(error)) if error == "CONFLICT" => HttpResponse::Conflict().json(&json!({"error": "This revert conflicts with the selected branch. The branch was left unchanged."})),
        Ok(Err(error)) => HttpResponse::BadRequest().json(&json!({"error": error})),
        Err(error) => {
            HttpResponse::InternalServerError().json(&json!({"error": error.to_string()}))
        }
    }
}

fn check_short_ref(kind: &str, name: &str) -> Result<(), Error> {
    let prefix = if kind == "branch" {
        "refs/heads/"
    } else {
        "refs/tags/"
    };
    let reference = format!("{prefix}{name}");
    if name.is_empty()
        || name.chars().count() > 200
        || name.starts_with('-')
        || !git2::Reference::is_valid_name(&reference)
    {
        Err(Error::BadRequest(format!("Enter a valid {kind} name")))
    } else {
        Ok(())
    }
}

fn resolve_commit<'repo>(
    repo: &'repo Repository,
    revision: &str,
) -> Result<git2::Commit<'repo>, String> {
    if revision.is_empty() || revision.len() > 100 {
        return Err("Choose a branch, tag or commit".into());
    }
    repo.revparse_single(revision)
        .and_then(|object| object.peel_to_commit())
        .map_err(|_| "That revision could not be found".into())
}

async fn upload_file(
    state: State<AppState>,
    req: HttpRequest,
    query: web::types::Query<UploadQuery>,
    mut payload: web::types::Payload,
) -> HttpResponse {
    if req
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .is_none_or(|value| !value.starts_with("application/octet-stream"))
    {
        return HttpResponse::UnsupportedMediaType().build();
    }
    let repo_query = RepoQuery {
        path: query.path.clone(),
    };
    let (caller, _, _, host) = try_or!(repository(&state, &req, &repo_query, true).await);
    let (author, email) = identity(&state, &caller).await;
    let message = query.message.trim();
    if let Err(error) = check_commit_message(message) {
        return crate::fs::fail(error);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = payload.recv().await {
        let Ok(chunk) = chunk else {
            return crate::fs::fail(Error::BadRequest("The file upload was interrupted".into()));
        };
        if bytes.len() + chunk.len() > MAX_UPLOAD {
            return crate::fs::fail(Error::TooLarge("Git uploads are limited to 32 MiB".into()));
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.is_empty() {
        return crate::fs::fail(Error::BadRequest(
            "Choose a non-empty file to upload".into(),
        ));
    }
    let item = query.item.clone();
    let branch = query.branch.clone();
    let message = message.to_owned();
    match tokio::task::spawn_blocking(move || {
        commit_blob(
            &host,
            &item,
            &branch,
            Some(&bytes),
            None,
            &author,
            &email,
            &message,
        )
    })
    .await
    {
        Ok(Ok(commit)) => HttpResponse::Created().json(&json!({"commit": commit})),
        Ok(Err(error)) => HttpResponse::BadRequest().json(&json!({"error": error})),
        Err(error) => {
            HttpResponse::InternalServerError().json(&json!({"error": error.to_string()}))
        }
    }
}

fn check_commit_message(message: &str) -> Result<(), Error> {
    if message.trim().is_empty() || message.chars().count() > 10_000 || message.contains('\0') {
        Err(Error::BadRequest(
            "Enter a commit message (up to 10,000 characters)".into(),
        ))
    } else {
        Ok(())
    }
}

fn commit_blob(
    host: &Path,
    item: &str,
    branch: &str,
    content: Option<&[u8]>,
    base_revision: Option<&str>,
    name: &str,
    email: &str,
    message: &str,
) -> Result<Value, String> {
    let repo = open_repository(host)?;
    let empty_repo = repo.is_empty().map_err(|error| error.to_string())?;
    if empty_repo {
        if !branch.starts_with("refs/heads/") || !git2::Reference::is_valid_name(branch) {
            return Err("Choose a valid default branch".into());
        }
        if repo.find_reference(branch).is_ok() {
            return Err("That branch already exists".into());
        }
    } else {
        valid_branch(&repo, branch)?;
    }
    let item = VfsPath::parse(item).map_err(|error| error.to_string())?;
    if item.is_root() {
        return Err("Choose a file path".into());
    }
    let names: Vec<_> = item.as_str().trim_start_matches('/').split('/').collect();
    let parent = if empty_repo {
        None
    } else {
        Some(
            repo.find_reference(branch)
                .map_err(|error| error.to_string())?
                .peel_to_commit()
                .map_err(|error| error.to_string())?,
        )
    };
    let parent_tree = if let Some(parent) = &parent {
        parent.tree().map_err(|error| error.to_string())?
    } else {
        let empty_tree = repo
            .treebuilder(None)
            .map_err(|error| error.to_string())?
            .write()
            .map_err(|error| error.to_string())?;
        repo.find_tree(empty_tree)
            .map_err(|error| error.to_string())?
    };
    if let Some(parent) = &parent {
        ensure_paths_unchanged(
            &repo,
            base_revision,
            parent,
            &[item.as_str().trim_start_matches('/').to_owned()],
        )?;
    }
    let existing = parent_tree
        .get_path(Path::new(item.as_str().trim_start_matches('/')))
        .ok();
    if content.is_none() && existing.is_none() {
        return Err("That file no longer exists on the selected branch".into());
    }
    let file_mode = existing
        .map(|entry| {
            if entry.filemode() == 0o100755 {
                0o100755
            } else {
                0o100644
            }
        })
        .unwrap_or(0o100644);
    let object = content
        .map(|bytes| repo.blob(bytes).map(|oid| (oid, file_mode)))
        .transpose()
        .map_err(|error| error.to_string())?;
    let tree_id = rewrite_tree(&repo, &parent_tree, &names, object)?;
    let tree = repo.find_tree(tree_id).map_err(|error| error.to_string())?;
    let signature = Signature::now(name, email).map_err(|error| error.to_string())?;
    let parents: Vec<_> = parent.iter().collect();
    let commit_id = repo
        .commit(None, &signature, &signature, message, &tree, &parents)
        .map_err(|error| error.to_string())?;
    if let Some(parent) = &parent {
        repo.reference_matching(
            branch,
            commit_id,
            true,
            parent.id(),
            "Stilla browser commit",
        )
        .map_err(|error| {
            format!("CONFLICT: The branch changed while you were editing. Reload and try again. ({error})")
        })?;
    } else {
        repo.reference(branch, commit_id, false, "Stilla initial browser commit")
            .map_err(|error| format!("Could not create the default branch ({error})"))?;
    }
    let commit = repo
        .find_commit(commit_id)
        .map_err(|error| error.to_string())?;
    Ok(
        json!({"id": commit_id.to_string(), "summary": commit.summary().unwrap_or("(untitled commit)"), "message": commit.message(), "author": name, "time": commit.time().seconds(), "parents": commit.parent_ids().map(|id| id.to_string()).collect::<Vec<_>>() }),
    )
}

fn commit_blobs(
    host: &Path,
    branch: &str,
    edits: &[(String, Option<Vec<u8>>)],
    base_revision: Option<&str>,
    name: &str,
    email: &str,
    message: &str,
) -> Result<Value, String> {
    let repo = open_repository(host)?;
    valid_branch(&repo, branch)?;
    let branch_ref = repo
        .find_reference(branch)
        .map_err(|error| error.to_string())?;
    let parent = branch_ref
        .peel_to_commit()
        .map_err(|error| error.to_string())?;
    let parent_tree = parent.tree().map_err(|error| error.to_string())?;
    let changed_paths = edits
        .iter()
        .map(|(item, _)| item.clone())
        .collect::<Vec<_>>();
    ensure_paths_unchanged(&repo, base_revision, &parent, &changed_paths)?;
    let mut current_tree_id = parent_tree.id();

    for (item, content) in edits {
        let path = VfsPath::parse(item).map_err(|error| error.to_string())?;
        if path.is_root() {
            return Err("Choose a file path for every change".into());
        }
        let names: Vec<_> = path.as_str().trim_start_matches('/').split('/').collect();
        let current_tree = repo
            .find_tree(current_tree_id)
            .map_err(|error| error.to_string())?;
        let existing = current_tree
            .get_path(Path::new(path.as_str().trim_start_matches('/')))
            .ok();
        if content.is_none() && existing.is_none() {
            return Err(format!("{} no longer exists on the selected branch", path));
        }
        let file_mode = existing
            .as_ref()
            .map(|entry| {
                if entry.filemode() == 0o100755 {
                    0o100755
                } else {
                    0o100644
                }
            })
            .unwrap_or(0o100644);
        let object = content
            .as_deref()
            .map(|bytes| repo.blob(bytes).map(|oid| (oid, file_mode)))
            .transpose()
            .map_err(|error| error.to_string())?;
        current_tree_id = rewrite_tree(&repo, &current_tree, &names, object)?;
    }

    if current_tree_id == parent_tree.id() {
        return Err("These changes do not change any files".into());
    }
    let tree = repo
        .find_tree(current_tree_id)
        .map_err(|error| error.to_string())?;
    let signature = Signature::now(name, email).map_err(|error| error.to_string())?;
    let commit_id = repo
        .commit(None, &signature, &signature, message, &tree, &[&parent])
        .map_err(|error| error.to_string())?;
    repo.reference_matching(
        branch,
        commit_id,
        true,
        parent.id(),
        "Stilla multi-file browser commit",
    )
    .map_err(|error| {
        format!(
            "CONFLICT: The branch changed while you were editing. Reload and try again. ({error})"
        )
    })?;
    let commit = repo
        .find_commit(commit_id)
        .map_err(|error| error.to_string())?;
    Ok(commit_json(&commit, name))
}

fn ensure_paths_unchanged(
    repo: &Repository,
    base_revision: Option<&str>,
    current: &git2::Commit<'_>,
    paths: &[String],
) -> Result<(), String> {
    let Some(base_revision) = base_revision else {
        return Ok(());
    };
    let base = resolve_commit(repo, base_revision).map_err(|_| {
        "CONFLICT: The editor snapshot is no longer available. Reload before committing.".to_owned()
    })?;
    if base.id() != current.id()
        && !repo
            .graph_descendant_of(current.id(), base.id())
            .map_err(|error| error.to_string())?
    {
        return Err(
            "CONFLICT: The selected branch moved to a different history. Reload before committing."
                .into(),
        );
    }
    let base_tree = base.tree().map_err(|error| error.to_string())?;
    let current_tree = current.tree().map_err(|error| error.to_string())?;
    for item in paths {
        let path = Path::new(item);
        let expected = base_tree
            .get_path(path)
            .ok()
            .map(|entry| (entry.id(), entry.filemode()));
        let actual = current_tree
            .get_path(path)
            .ok()
            .map(|entry| (entry.id(), entry.filemode()));
        if expected != actual {
            return Err(format!(
                "CONFLICT: {item} changed on this branch while you were editing. Reload the file and apply your changes again."
            ));
        }
    }
    Ok(())
}

fn revert_on_branch(
    host: &Path,
    branch: &str,
    revision: &str,
    name: &str,
    email: &str,
    message: &str,
) -> Result<Value, String> {
    let repo = open_repository(host)?;
    valid_branch(&repo, branch)?;
    let branch_ref = repo
        .find_reference(branch)
        .map_err(|error| error.to_string())?;
    let tip = branch_ref
        .peel_to_commit()
        .map_err(|error| error.to_string())?;
    let target = resolve_commit(&repo, revision)?;
    if target.parent_count() != 1 {
        return Err(
            "This action currently supports reverting non-merge commits with one parent".into(),
        );
    }
    if tip.id() != target.id()
        && !repo
            .graph_descendant_of(tip.id(), target.id())
            .map_err(|error| error.to_string())?
    {
        return Err("The selected commit is not on the target branch".into());
    }
    let mut index = repo
        .revert_commit(&target, &tip, 0, None)
        .map_err(|error| error.to_string())?;
    if index.has_conflicts() {
        return Err("CONFLICT".into());
    }
    let tree_id = index
        .write_tree_to(&repo)
        .map_err(|error| error.to_string())?;
    let tree = repo.find_tree(tree_id).map_err(|error| error.to_string())?;
    if tree.id() == tip.tree_id() {
        return Err("This revert would not change the selected branch".into());
    }
    let signature = Signature::now(name, email).map_err(|error| error.to_string())?;
    let commit_id = repo
        .commit(None, &signature, &signature, message, &tree, &[&tip])
        .map_err(|error| error.to_string())?;
    repo.reference_matching(branch, commit_id, true, tip.id(), "Stilla browser revert")
        .map_err(|error| {
            format!("The branch changed while creating the revert. Reload and try again. ({error})")
        })?;
    let commit = repo
        .find_commit(commit_id)
        .map_err(|error| error.to_string())?;
    Ok(commit_json(&commit, name))
}

fn commit_json(commit: &git2::Commit<'_>, author: &str) -> Value {
    json!({
        "id": commit.id().to_string(),
        "summary": commit.summary().unwrap_or("(untitled commit)"),
        "message": commit.message(),
        "author": author,
        "time": commit.time().seconds(),
        "parents": commit.parent_ids().map(|id| id.to_string()).collect::<Vec<_>>()
    })
}

fn rewrite_tree(
    repo: &Repository,
    base: &Tree<'_>,
    parts: &[&str],
    object: Option<(Oid, i32)>,
) -> Result<Oid, String> {
    let Some(name) = parts.first() else {
        return Err("Choose a file path".into());
    };
    let mut builder = repo
        .treebuilder(Some(base))
        .map_err(|error| error.to_string())?;
    if parts.len() == 1 {
        match object {
            Some((oid, mode)) => {
                builder
                    .insert(name, oid, mode)
                    .map_err(|error| error.to_string())?;
            }
            None => {
                builder
                    .remove(name)
                    .map_err(|error| format!("That file no longer exists: {error}"))?;
            }
        }
    } else {
        let child = match base.get_name(name) {
            Some(entry) if entry.kind() == Some(ObjectType::Tree) => repo
                .find_tree(entry.id())
                .map_err(|error| error.to_string())?,
            Some(_) => return Err(format!("{name} is a file, not a folder")),
            None => {
                let empty = repo
                    .treebuilder(None)
                    .map_err(|error| error.to_string())?
                    .write()
                    .map_err(|error| error.to_string())?;
                repo.find_tree(empty).map_err(|error| error.to_string())?
            }
        };
        let updated = rewrite_tree(repo, &child, &parts[1..], object)?;
        let updated_tree = repo.find_tree(updated).map_err(|error| error.to_string())?;
        if updated_tree.is_empty() {
            builder.remove(name).map_err(|error| error.to_string())?;
        } else {
            builder
                .insert(name, updated, 0o040000)
                .map_err(|error| error.to_string())?;
        }
    }
    builder.write().map_err(|error| error.to_string())
}

fn merge_branch(
    repo: &Repository,
    source: &str,
    target: &str,
    signature: &Signature<'_>,
    message: &str,
) -> Result<Oid, String> {
    valid_branch(repo, source)?;
    valid_branch(repo, target)?;
    let source_commit = repo
        .find_reference(source)
        .map_err(|error| error.to_string())?
        .peel_to_commit()
        .map_err(|error| error.to_string())?;
    let target_ref = repo
        .find_reference(target)
        .map_err(|error| error.to_string())?;
    let target_commit = target_ref
        .peel_to_commit()
        .map_err(|error| error.to_string())?;
    let mut index = repo
        .merge_commits(&target_commit, &source_commit, None)
        .map_err(|error| error.to_string())?;
    if index.has_conflicts() {
        return Err("CONFLICT".into());
    }
    let tree_id = index
        .write_tree_to(repo)
        .map_err(|error| error.to_string())?;
    let tree = repo.find_tree(tree_id).map_err(|error| error.to_string())?;
    let commit = repo
        .commit(
            None,
            signature,
            signature,
            message,
            &tree,
            &[&target_commit, &source_commit],
        )
        .map_err(|error| error.to_string())?;
    repo.reference_matching(
        target,
        commit,
        true,
        target_commit.id(),
        "Stilla pull request merge",
    )
    .map_err(|error| {
        format!("Target branch changed while merging. Reload and try again. ({error})")
    })?;
    Ok(commit)
}
