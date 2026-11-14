//! The plugin API, v0 (doc 03).
//!
//! A plugin declares what it contributes in [`Plugin::register`]: file
//! handlers, HTTP routes (mounted at `/p/<id>/`), and a UI bundle (served at
//! `/plugins/<id>/ui/`). Its handlers reach Stilla through [`host`], which
//! is the same [`Stilla`] every built-in route uses, so a plugin cannot write
//! around versioning or permissions.
//!
//! Built-in plugins link this crate directly. Installed `.so` plugins
//! (`stilla-plugin-abi`) are wrapped by [`native`] into the same
//! [`Plugin`] trait.

pub mod access;
mod helpers;
pub mod mounts;
pub mod native;
mod registry;
pub mod services;
pub mod streaming;

pub use helpers::{
    actor, file_versions, lock_file, path_param, percent_decode, query_param, read_file,
    resolve_ref, user_handle, version_bytes, write_file, write_file_as,
};

use std::sync::{Arc, OnceLock};

pub use apiplant_server::{AppState, Shared, State};
pub mod folder_passwords;

#[derive(Clone, Default)]
pub struct Caller {
    inner: apiplant_server::Caller,
    credential: Option<blake3::Hash>,
}

impl std::ops::Deref for Caller {
    type Target = apiplant_server::Caller;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl Caller {
    pub async fn resolve(state: &AppState, req: &HttpRequest) -> Self {
        let inner = apiplant_server::Caller::resolve(state, req).await;
        let credential = if !inner.is_authenticated() {
            None
        } else if let Some(key) = req
            .headers()
            .get("x-api-key")
            .filter(|key| !key.as_bytes().is_empty())
        {
            Some(blake3::hash(key.as_bytes()))
        } else if let Some(auth) = req.headers().get("authorization") {
            Some(blake3::hash(auth.as_bytes()))
        } else {
            apiplant_server::session_cookie::session_token(&state.app.config.auth, req)
                .map(|token| blake3::hash(token.as_bytes()))
        };
        Self { inner, credential }
    }

    fn password_session(&self) -> Option<(uuid::Uuid, blake3::Hash)> {
        Some((self.user_id()?, self.credential?))
    }
}
pub use include_dir::Dir;
use ntex::web::{HttpRequest, HttpResponse, ServiceConfig};
pub use registry::{PluginInfo, PluginRegistry, RegistryError};
use serde::Serialize;
use serde_json::json;
pub use stilla_core::{Error, FileKind, FileMeta, FsEvent, INTERNAL_DIR, Result, VfsPath};
pub use stilla_db::{StillaDb, Version};
pub use stilla_platform::{Actor, Files, Stilla, Workspace};

/// The API major a plugin is built against.
pub const API_VERSION: u32 = 0;

#[derive(Debug, Clone, Serialize)]
pub struct Manifest {
    /// `[a-z0-9-]+`, unique; the plugin's URL prefix and handler-id prefix.
    pub id: &'static str,
    pub name: &'static str,
    pub version: &'static str,
    pub api: u32,
}

/// "This plugin can open these files."
#[derive(Debug, Clone, Serialize)]
pub struct FileHandler {
    /// `<plugin-id>.<name>`, e.g. `docs.editor`.
    pub id: String,
    /// Shown in "Open with…".
    pub name: String,
    /// MIME types; `image/*` matches a whole family.
    pub mimes: Vec<String>,
    /// File extensions without the dot, lower case.
    pub extensions: Vec<String>,
    /// Higher wins when several handlers match.
    pub priority: i32,
    /// Whether the handler also edits (not only views).
    pub edits: bool,
    /// The app takes the whole window (no sidebar or file toolbar), like a
    /// media centre; it gets a way back to the plain file view.
    #[serde(default)]
    pub immersive: bool,
}

impl FileHandler {
    pub fn matches(&self, mime: &str, name: &str) -> bool {
        let name = name.to_ascii_lowercase();
        self.mimes.iter().any(|m| match m.strip_suffix("/*") {
            Some(family) => mime.split('/').next() == Some(family),
            None => m == mime,
        }) || self
            .extensions
            .iter()
            .any(|ext| name.ends_with(&format!(".{ext}")))
    }
}

/// An entry in the "New…" menu.
#[derive(Debug, Clone, Serialize)]
pub struct Template {
    pub id: String,
    pub label: String,
    /// The default file name, e.g. `Untitled.kanban`.
    pub file_name: String,
    #[serde(skip)]
    pub content: &'static [u8],
}

pub type RouteFn = Arc<dyn Fn(&mut ServiceConfig<Shared>) + Send + Sync>;

pub use stilla_platform::extract::{Extracted, Extractor};
pub use yrs;

/// How a file becomes a live, co-edited document and back (doc 03:
/// `collab_schema`). The server loads the file into a Yjs document when the
/// first editor opens it, and saves the document back to the file as people
/// type; the plugin's editor binds to the same Yjs layout.
pub trait CollabCodec: Send + Sync {
    /// Which files: by name and type.
    fn matches(&self, name: &str, mime: &str) -> bool;
    /// Fill an empty document from the file.
    fn load(&self, doc: &yrs::Doc, name: &str, bytes: &[u8]);
    /// The file's bytes for the document as it is now. `previous` is the
    /// file as last read or written (for metadata the editor does not see).
    fn save(&self, doc: &yrs::Doc, name: &str, previous: &[u8]) -> Vec<u8>;
}

/// One change between two versions of a file, as a person would say it:
/// "card STL-12 moved from To do to Done" (doc 16, per-app diffs).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Change {
    /// `added`, `removed`, `changed` or `moved`.
    pub op: &'static str,
    /// What it is about: `STL-12`, `SHELF.WEB.R0F1`, a heading.
    pub key: String,
    pub title: String,
    /// The fields that changed: `status: draft → approved`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
}

/// A structural diff of a plugin's format (`POST /api/fs/diff`). The
/// version compare view shows it above the line diff.
pub trait Differ: Send + Sync {
    fn matches(&self, name: &str) -> bool;
    /// `None` when either side does not parse (the line diff remains).
    fn diff(&self, old: &[u8], new: &[u8]) -> Option<Vec<Change>>;
}

/// What a plugin contributes, collected during [`Plugin::register`].
pub struct Registrar {
    pub(crate) id: &'static str,
    pub(crate) handlers: Vec<FileHandler>,
    pub(crate) routes: Vec<RouteFn>,
    pub(crate) ui: Option<&'static Dir<'static>>,
    pub(crate) templates: Vec<Template>,
    pub(crate) resources: Vec<&'static str>,
    pub(crate) extractors: Vec<Arc<dyn Extractor>>,
    pub(crate) codecs: Vec<Arc<dyn CollabCodec>>,
    pub(crate) differs: Vec<Arc<dyn Differ>>,
    pub(crate) metadata: Vec<Arc<dyn services::MetadataProvider>>,
    pub(crate) downloaders: Vec<Arc<dyn services::Downloader>>,
    pub(crate) subtitles: Vec<Arc<dyn services::SubtitleProvider>>,
    pub(crate) lyrics: Vec<Arc<dyn services::LyricsProvider>>,
    pub(crate) streaming: Vec<Arc<dyn streaming::StreamingProvider>>,
    pub(crate) mounts: Vec<Arc<dyn mounts::MountProvider>>,
}

impl Registrar {
    pub fn file_handler(&mut self, handler: FileHandler) -> &mut Self {
        self.handlers.push(handler);
        self
    }

    /// Routes, mounted under `/p/<plugin-id>`.
    pub fn routes(
        &mut self,
        f: impl Fn(&mut ServiceConfig<Shared>) + Send + Sync + 'static,
    ) -> &mut Self {
        self.routes.push(Arc::new(f));
        self
    }

    /// The UI bundle: a directory with an `index.js` ES module whose default
    /// export is the `UiPlugin` (doc 03).
    pub fn ui(&mut self, dir: &'static Dir<'static>) -> &mut Self {
        self.ui = Some(dir);
        self
    }

    /// An apiplant resource (TOML, as in `resources/*.toml`): a table, its
    /// API under `/api/platform`, and a section in the admin dashboard.
    /// Prefix its name with the plugin id (`media_library`).
    pub fn resource(&mut self, toml: &'static str) -> &mut Self {
        self.resources.push(toml);
        self
    }

    /// Teach search (and backlinks) what is in this plugin's files.
    pub fn extractor(&mut self, extractor: impl Extractor + 'static) -> &mut Self {
        self.extractors.push(Arc::new(extractor));
        self
    }

    /// Make this plugin's files co-editable (`/api/collab/<file id>`).
    pub fn collab(&mut self, codec: impl CollabCodec + 'static) -> &mut Self {
        self.codecs.push(Arc::new(codec));
        self
    }

    /// A metadata provider for media directories (doc 19).
    pub fn metadata_provider(&mut self, p: impl services::MetadataProvider + 'static) -> &mut Self {
        self.metadata.push(Arc::new(p));
        self
    }

    /// A downloader: search a source or take a link, fetch files.
    pub fn downloader(&mut self, d: impl services::Downloader + 'static) -> &mut Self {
        self.downloaders.push(Arc::new(d));
        self
    }

    /// A subtitle source for films, episodes and clips.
    pub fn subtitle_provider(&mut self, p: impl services::SubtitleProvider + 'static) -> &mut Self {
        self.subtitles.push(Arc::new(p));
        self
    }

    /// A catalog of streamable titles and their playback links.
    pub fn streaming_provider(
        &mut self,
        p: impl streaming::StreamingProvider + 'static,
    ) -> &mut Self {
        self.streaming.push(Arc::new(p));
        self
    }

    /// A mount provider: folders whose contents come from somewhere else.
    pub fn mount_provider(&mut self, p: impl mounts::MountProvider + 'static) -> &mut Self {
        self.mounts.push(Arc::new(p));
        self
    }

    /// Already shared contributions (installed plugins).
    pub(crate) fn add_shared(
        &mut self,
        mounts: Vec<Arc<dyn mounts::MountProvider>>,
        metadata: Vec<Arc<dyn services::MetadataProvider>>,
        downloaders: Vec<Arc<dyn services::Downloader>>,
    ) {
        self.mounts.extend(mounts);
        self.metadata.extend(metadata);
        self.downloaders.extend(downloaders);
    }

    /// A lyrics source for music.
    pub fn lyrics_provider(&mut self, p: impl services::LyricsProvider + 'static) -> &mut Self {
        self.lyrics.push(Arc::new(p));
        self
    }

    /// Diff this plugin's files by their structure, not their lines.
    pub fn differ(&mut self, differ: impl Differ + 'static) -> &mut Self {
        self.differs.push(Arc::new(differ));
        self
    }

    pub fn template(&mut self, template: Template) -> &mut Self {
        self.templates.push(template);
        self
    }

    pub fn id(&self) -> &'static str {
        self.id
    }
}

/// What a plugin is handed at start-up (doc 03). Grows as services land:
/// search, jobs and secrets join `stilla` here.
#[derive(Clone)]
pub struct HostContext {
    pub stilla: Arc<Stilla>,
}

pub trait Plugin: Send + Sync + 'static {
    fn manifest(&self) -> Manifest;
    /// Declare contributions. Runs before the platform boots, so resources
    /// declared here are migrated with everything else.
    fn register(&self, r: &mut Registrar);
    /// Start-up, once Stilla is running and before requests are served:
    /// open what the plugin needs, start its background work. An error stops
    /// the server, naming the plugin.
    fn init(&self, host: &HostContext) -> anyhow::Result<()> {
        let _ = host;
        Ok(())
    }
}

static HOST: OnceLock<Arc<Stilla>> = OnceLock::new();

/// Set the host once, at boot.
pub fn set_host(stilla: Arc<Stilla>) {
    let _ = HOST.set(stilla);
}

/// Stilla, for plugin and built-in handlers.
pub fn host() -> &'static Stilla {
    HOST.get()
        .expect("stilla_plugin_api::set_host was not called")
}

/// An error as a response: `{ "error": message }` with the error's status.
pub fn error_response(e: Error) -> HttpResponse {
    let status = e.status();
    if status >= 500 {
        tracing::error!(error = %e, "request failed");
    }
    let message = match &e {
        // Never echo host paths from an i/o error.
        Error::Io(_) => "internal error".to_string(),
        other => other.to_string(),
    };
    let body = match &e {
        Error::FolderLocked(path) => json!({ "error": message, "locked_path": path }),
        _ => json!({ "error": message }),
    };
    HttpResponse::builder(
        ntex::http::StatusCode::from_u16(status)
            .unwrap_or(ntex::http::StatusCode::INTERNAL_SERVER_ERROR),
    )
    .json(&body)
}

/// The workspace a request names without `X-Organization`: `?ws=<org id>`.
/// For what a browser loads by URL (`<img>`, `<video>`, a download link),
/// which carries the session cookie but cannot set headers.
fn workspace_param(req: &HttpRequest) -> Option<uuid::Uuid> {
    req.query_string()
        .split('&')
        .find_map(|pair| pair.strip_prefix("ws="))
        .and_then(|id| uuid::Uuid::parse_str(id).ok())
}

/// The caller and the workspace they act in, or the response refusing them.
///
/// The workspace is `X-Organization`, or `?ws=` for URL-loaded resources;
/// either needs membership of that organisation (or a global admin).
pub async fn request_workspace(
    state: &AppState,
    req: &HttpRequest,
) -> Result<(Caller, Arc<Workspace>), HttpResponse> {
    let (caller, ws) = resolve_workspace(state, req).await?;
    // Path-based routes check workspace permissions before revealing a lock.
    if let Some(raw) = query_param(req, "path").filter(|p| !p.is_empty())
        && let Ok(path) = VfsPath::parse(&raw)
    {
        if !access::may_list_acl(&caller, ws.org, &path).await {
            return Err(error_response(Error::NotFound(path.to_string())));
        }
        let check = folder_passwords::Check::load(ws.org, Some(&caller))
            .await
            .map_err(error_response)?;
        let aggregate_plugin = ["/p/media/", "/p/kanban/", "/p/projects/"]
            .iter()
            .any(|prefix| req.path().starts_with(prefix));
        let result = if aggregate_plugin {
            check.require_tree(&path).await
        } else {
            check.require(&path).await
        };
        result.map_err(error_response)?;
    }
    Ok((caller, ws))
}

/// Resolve membership for routes that manage or unlock folder passwords.
pub async fn resolve_workspace(
    state: &AppState,
    req: &HttpRequest,
) -> Result<(Caller, Arc<Workspace>), HttpResponse> {
    let caller = Caller::resolve(state, req).await;
    let org = match (caller.active_org, workspace_param(req)) {
        (Some(org), _) => {
            caller.require(state, req, "member").await?;
            org
        }
        (None, Some(org)) => {
            let Some(principal) = &caller.principal else {
                return Err(error_response(Error::Unauthorized));
            };
            // The same rule `member` applies to the header: belong to it,
            // or administer the deployment. An impersonated session is
            // already narrowed to its pinned organisation by apiplant.
            if principal.membership(org).is_none() && !caller.global_admin {
                return Err(error_response(Error::Forbidden("forbidden".into())));
            }
            org
        }
        (None, None) => {
            if caller.principal.is_none() {
                return Err(error_response(Error::Unauthorized));
            }
            // A header apiplant would not accept (not a member): refused, as
            // apiplant's own routes refuse it.
            if req.headers().contains_key("x-organization") {
                return Err(error_response(Error::Forbidden("forbidden".into())));
            }
            return Err(error_response(Error::BadRequest(
                "pick a workspace: send X-Organization".into(),
            )));
        }
    };
    let ws = host()
        .workspaces
        .get(state, org)
        .await
        .map_err(error_response)?;
    Ok((caller, ws))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handler_matching() {
        let h = FileHandler {
            id: "media.viewer".into(),
            name: "Viewer".into(),
            mimes: vec!["image/*".into(), "application/pdf".into()],
            extensions: vec!["heic".into()],
            priority: 0,
            edits: false,
            immersive: false,
        };
        assert!(h.matches("image/png", "a.png"));
        assert!(h.matches("application/pdf", "a.pdf"));
        assert!(h.matches("application/octet-stream", "IMG.HEIC"));
        assert!(!h.matches("imagex/png", "a.txt"));
        assert!(!h.matches("text/plain", "a.txt"));
    }
}
