//! The registry: every enabled plugin and what it contributed.

use std::sync::Arc;

use ntex::web::{self, HttpRequest, HttpResponse, ServiceConfig};
use serde::Serialize;
use stilla_core::FileMeta;

use crate::{API_VERSION, FileHandler, Manifest, Plugin, Registrar, RouteFn, Shared, Template};

#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    #[error("plugin id {0:?} must be [a-z0-9-]+")]
    BadId(String),
    #[error("two plugins have the id {0:?}")]
    Duplicate(String),
    #[error("plugin {id} needs plugin API {wanted}, this is {API_VERSION}")]
    Api { id: String, wanted: u32 },
    #[error("handler {handler:?} of plugin {id} must start with \"{id}.\"")]
    HandlerId { id: String, handler: String },
}

/// One plugin, as the shell sees it (`GET /api/plugins`).
#[derive(Debug, Clone, Serialize)]
pub struct PluginInfo {
    #[serde(flatten)]
    pub manifest: Manifest,
    /// URL of the UI module, when the plugin has one.
    pub ui: Option<String>,
    pub handlers: Vec<FileHandler>,
    pub templates: Vec<Template>,
}

struct Registered {
    plugin: Box<dyn Plugin>,
    info: PluginInfo,
    routes: Vec<RouteFn>,
    resources: Vec<&'static str>,
    extractors: Vec<Arc<dyn crate::Extractor>>,
    codecs: Vec<Arc<dyn crate::CollabCodec>>,
    differs: Vec<Arc<dyn crate::Differ>>,
    ui: Option<&'static include_dir::Dir<'static>>,
}

pub struct PluginRegistry {
    plugins: Vec<Registered>,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl PluginRegistry {
    /// Register `plugins`, skipping the ids in `disabled`.
    pub fn new(
        plugins: Vec<Box<dyn Plugin>>,
        disabled: &[String],
    ) -> Result<PluginRegistry, RegistryError> {
        let mut out: Vec<Registered> = Vec::new();
        let mut services = crate::services::Services::default();
        for plugin in plugins {
            let manifest = plugin.manifest();
            let id = manifest.id;
            if !valid_id(id) {
                return Err(RegistryError::BadId(id.into()));
            }
            if manifest.api != API_VERSION {
                return Err(RegistryError::Api {
                    id: id.into(),
                    wanted: manifest.api,
                });
            }
            if out.iter().any(|p| p.info.manifest.id == id) {
                return Err(RegistryError::Duplicate(id.into()));
            }
            if disabled.iter().any(|d| d == id) {
                tracing::info!(plugin = id, "plugin disabled");
                continue;
            }
            let mut r = Registrar {
                id,
                handlers: Vec::new(),
                routes: Vec::new(),
                ui: None,
                templates: Vec::new(),
                resources: Vec::new(),
                extractors: Vec::new(),
                codecs: Vec::new(),
                differs: Vec::new(),
                metadata: Vec::new(),
                downloaders: Vec::new(),
                subtitles: Vec::new(),
                lyrics: Vec::new(),
                streaming: Vec::new(),
                mounts: Vec::new(),
            };
            plugin.register(&mut r);
            services.metadata.append(&mut r.metadata);
            services.downloaders.append(&mut r.downloaders);
            services.subtitles.append(&mut r.subtitles);
            services.lyrics.append(&mut r.lyrics);
            services.streaming.append(&mut r.streaming);
            for m in r.mounts.drain(..) {
                crate::mounts::add(m);
            }
            if let Some(h) = r
                .handlers
                .iter()
                .find(|h| !h.id.starts_with(&format!("{id}.")))
            {
                return Err(RegistryError::HandlerId {
                    id: id.into(),
                    handler: h.id.clone(),
                });
            }
            let ui =
                r.ui.as_ref()
                    .and_then(|dir| dir.get_file("index.js"))
                    .map(|file| {
                        let version = blake3::hash(file.contents()).to_hex();
                        format!("/plugins/{id}/ui/index.js?v={version}")
                    });
            tracing::info!(
                plugin = id,
                handlers = r.handlers.len(),
                "plugin registered"
            );
            out.push(Registered {
                plugin,
                info: PluginInfo {
                    manifest,
                    ui,
                    handlers: r.handlers,
                    templates: r.templates,
                },
                routes: r.routes,
                resources: r.resources,
                extractors: r.extractors,
                codecs: r.codecs,
                differs: r.differs,
                ui: r.ui,
            });
        }
        crate::services::set_services(services);
        Ok(PluginRegistry { plugins: out })
    }

    /// Every plugin resource, named by its plugin, for `App::add_resource`.
    pub fn resources(&self) -> Vec<(String, &'static str)> {
        self.plugins
            .iter()
            .flat_map(|p| {
                let source = format!("plugin {}", p.info.manifest.id);
                p.resources.iter().map(move |r| (source.clone(), *r))
            })
            .collect()
    }

    /// Every plugin's extractors, in registration order.
    pub fn extractors(&self) -> Vec<Arc<dyn crate::Extractor>> {
        self.plugins
            .iter()
            .flat_map(|p| p.extractors.iter().cloned())
            .collect()
    }

    /// The codec that makes a file co-editable, if any.
    pub fn codec_for(&self, name: &str, mime: &str) -> Option<Arc<dyn crate::CollabCodec>> {
        self.plugins
            .iter()
            .flat_map(|p| &p.codecs)
            .find(|c| c.matches(name, mime))
            .cloned()
    }

    /// The structural differ for a file, if any.
    pub fn differ_for(&self, name: &str) -> Option<Arc<dyn crate::Differ>> {
        self.plugins
            .iter()
            .flat_map(|p| &p.differs)
            .find(|d| d.matches(name))
            .cloned()
    }

    /// Run every plugin's [`Plugin::init`], in registration order.
    pub fn init(&self, host: &crate::HostContext) -> anyhow::Result<()> {
        for p in &self.plugins {
            p.plugin.init(host).map_err(|e| {
                anyhow::anyhow!("plugin {} failed to start: {e:#}", p.info.manifest.id)
            })?;
        }
        Ok(())
    }

    pub fn plugins(&self) -> impl Iterator<Item = &PluginInfo> {
        self.plugins.iter().map(|p| &p.info)
    }

    /// A template by id, with its content.
    pub fn template(&self, id: &str) -> Option<&Template> {
        self.plugins
            .iter()
            .flat_map(|p| &p.info.templates)
            .find(|t| t.id == id)
    }

    /// Handler ids for a file, best first, ending with `files.raw`.
    pub fn handlers_for(&self, mime: &str, name: &str) -> Vec<String> {
        let mut found: Vec<&FileHandler> = self
            .plugins
            .iter()
            .flat_map(|p| &p.info.handlers)
            .filter(|h| h.matches(mime, name))
            .collect();
        found.sort_by_key(|h| std::cmp::Reverse(h.priority));
        let mut ids: Vec<String> = found.into_iter().map(|h| h.id.clone()).collect();
        ids.push("files.raw".into());
        ids
    }

    /// Fill `meta.handlers`.
    pub fn annotate(&self, meta: &mut FileMeta) {
        if meta.kind == stilla_core::FileKind::File || meta.mime != "inode/directory" {
            meta.handlers = self.handlers_for(&meta.mime, &meta.name);
        }
    }

    fn ui_file(&self, id: &str, path: &str) -> Option<&'static include_dir::File<'static>> {
        let decoded = percent_encoding::percent_decode_str(path)
            .decode_utf8()
            .ok()?;
        if std::path::Path::new(decoded.as_ref())
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return None;
        }
        self.plugins
            .iter()
            .find(|p| p.info.manifest.id == id)?
            .ui?
            .get_file(decoded.as_ref())
    }

    /// Mount every plugin's routes under `/p/<id>`.
    pub fn configure(&self, cfg: &mut ServiceConfig<Shared>) {
        for plugin in &self.plugins {
            let routes = plugin.routes.clone();
            if routes.is_empty() {
                continue;
            }
            cfg.service(
                web::scope(format!("/p/{}", plugin.info.manifest.id)).configure(move |s| {
                    for f in &routes {
                        f(s);
                    }
                }),
            );
        }
    }

    /// `GET /plugins/{id}/ui/{path}*`
    pub fn serve_ui(&self, req: &HttpRequest) -> HttpResponse {
        let id = req.match_info().get("id").unwrap_or_default();
        let path = req.match_info().get("path").unwrap_or_default();
        match self.ui_file(id, path) {
            Some(file) => {
                let mime = mime_guess::from_path(path)
                    .first_raw()
                    .unwrap_or("application/octet-stream");
                HttpResponse::Ok()
                    .header("content-type", mime)
                    .header("cache-control", "no-cache")
                    .header("x-content-type-options", "nosniff")
                    .body(file.contents())
            }
            None => HttpResponse::NotFound().json(&serde_json::json!({ "error": "not found" })),
        }
    }
}
