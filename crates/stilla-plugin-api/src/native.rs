//! Installed plugins (doc 03 "Native ABI"): shared libraries in
//! `<data_dir>/plugins/<id>/`, next to a `plugin.toml`:
//!
//! ```toml
//! id = "podcast-rss"
//! name = "Podcasts (RSS)"
//! version = "0.1.0"
//! library = "libstilla_podcast_rss.so"
//! abi = 1
//! ```
//!
//! Each is loaded at start (layout-checked by `abi_stable`) and wrapped into
//! the same [`Plugin`] trait built-ins implement: its mount providers,
//! metadata providers and downloaders join theirs. Calls run on worker
//! threads. A `.disabled` file in the plugin's folder turns it off at once
//! (its contributions refuse calls); loading a new or updated library
//! needs a restart. Only instance admins install plugins.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use abi_stable::library::lib_header_from_path;
use abi_stable::std_types::RResult;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use stilla_core::{Error, Result};
use stilla_plugin_abi::wire::{MountEntry, MountFile, MountInfo, MountRequest, NativeManifest};
use stilla_plugin_abi::{ABI_VERSION, PluginModRef};

use crate::mounts::MountProvider;
use crate::services::{
    BoxFut, DownloadCandidate, Downloader, Fetch, KeyNeed, MetaCandidate, MetaDetails, MetaQuery,
    MetadataProvider, ServiceCtx, ServiceInfo,
};
use crate::{API_VERSION, Manifest, Plugin, Registrar};

/// The plugin ABI this Stilla loads.
pub const ABI: u32 = ABI_VERSION;

/// `plugin.toml` of an installed plugin.
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct PluginToml {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    pub library: String,
    #[serde(default = "one")]
    pub abi: u32,
    /// What it says it does with the network, secrets…, shown before enabling.
    #[serde(default)]
    pub permissions: toml::Table,
    /// Calls running at once (default 8); more wait their turn.
    #[serde(default)]
    pub max_concurrent: Option<usize>,
    /// Seconds a call may take before the caller gets an error (default 60).
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

fn one() -> u32 {
    1
}

/// What the admin page shows about an installed plugin.
#[derive(Debug, Clone, Serialize)]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    /// Loaded in this run (else it needs a restart, or failed: `error`).
    pub loaded: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub mounts: Vec<MountInfo>,
    pub metadata: Vec<String>,
    pub downloaders: Vec<String>,
    pub permissions: serde_json::Value,
}

struct Inner {
    id: String,
    lib: PluginModRef,
    enabled: AtomicBool,
    /// One permit per running call, so a slow plugin cannot fill the
    /// worker pool; a call that times out keeps its permit until it
    /// really returns.
    slots: Arc<tokio::sync::Semaphore>,
    timeout: std::time::Duration,
}

type Loaded = Vec<(Installed, Option<Arc<Inner>>)>;
static STATE: LazyLock<Mutex<Loaded>> = LazyLock::new(Default::default);

pub fn plugins_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("plugins")
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

impl Inner {
    fn check(&self) -> Result<()> {
        if self.enabled.load(Ordering::Relaxed) {
            Ok(())
        } else {
            Err(Error::Forbidden(format!(
                "the {} plugin is turned off",
                self.id
            )))
        }
    }

    fn call_blocking(&self, contribution: &str, method: &str, input: &Value) -> Result<Value> {
        self.check()?;
        let call = self.lib.call();
        let input = input.to_string();
        match call(contribution.into(), method.into(), input.as_str().into()) {
            RResult::ROk(s) => serde_json::from_str(s.as_str()).map_err(|e| {
                Error::Io(std::io::Error::other(format!(
                    "{}: bad answer: {e}",
                    self.id
                )))
            }),
            RResult::RErr(e) => Err(Error::BadRequest(format!("{}: {e}", self.id))),
        }
    }

    async fn call(
        self: &Arc<Self>,
        contribution: &str,
        method: &str,
        input: Value,
    ) -> Result<Value> {
        let busy = || {
            Error::Io(std::io::Error::other(format!(
                "the {} plugin is busy; try again",
                self.id
            )))
        };
        let permit = tokio::time::timeout(self.timeout, self.slots.clone().acquire_owned())
            .await
            .map_err(|_| busy())?
            .map_err(|_| busy())?;
        let me = self.clone();
        let (c, m) = (contribution.to_string(), method.to_string());
        let task = tokio::task::spawn_blocking(move || {
            let out = me.call_blocking(&c, &m, &input);
            drop(permit);
            out
        });
        match tokio::time::timeout(self.timeout, task).await {
            Ok(joined) => joined.map_err(|e| {
                Error::Io(std::io::Error::other(format!("plugin call failed: {e}")))
            })?,
            Err(_) => Err(Error::Io(std::io::Error::other(format!(
                "the {} plugin took longer than {} s",
                self.id,
                self.timeout.as_secs()
            )))),
        }
    }
}

fn typed<T: serde::de::DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v)
        .map_err(|e| Error::Io(std::io::Error::other(format!("plugin answer: {e}"))))
}

// --- wrappers ------------------------------------------------------------------

struct NativeMount {
    inner: Arc<Inner>,
    info: MountInfo,
}

impl MountProvider for NativeMount {
    fn info(&self) -> MountInfo {
        self.info.clone()
    }
    fn list<'a>(&'a self, req: &'a MountRequest) -> BoxFut<'a, Result<Vec<MountEntry>>> {
        Box::pin(async move {
            typed(
                self.inner
                    .call(
                        &self.info.id,
                        "mount.list",
                        serde_json::to_value(req).unwrap_or_default(),
                    )
                    .await?,
            )
        })
    }
    fn open<'a>(&'a self, req: &'a MountRequest) -> BoxFut<'a, Result<MountFile>> {
        Box::pin(async move {
            typed(
                self.inner
                    .call(
                        &self.info.id,
                        "mount.open",
                        serde_json::to_value(req).unwrap_or_default(),
                    )
                    .await?,
            )
        })
    }
}

/// `meta.info` / `dl.info` answers, made `'static` once at load.
fn service_info(v: &Value) -> Option<ServiceInfo> {
    let s = |k: &str| leak(v[k].as_str().unwrap_or(""));
    let id = v["id"].as_str().filter(|i| valid_id(i))?;
    Some(ServiceInfo {
        id: leak(id),
        name: s("name"),
        description: s("description"),
        kinds: v["kinds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|k| k.as_str().map(leak))
            .collect(),
        key: match v["key"].as_str() {
            Some("required") => KeyNeed::Required,
            Some("optional") => KeyNeed::Optional,
            _ => KeyNeed::None,
        },
        key_help: s("key_help"),
        homepage: s("homepage"),
        default_enabled: v["default_enabled"].as_bool().unwrap_or(true),
    })
}

fn ctx_json(ctx: &ServiceCtx) -> Value {
    serde_json::json!({ "key": ctx.key, "language": ctx.language })
}

struct NativeMeta {
    inner: Arc<Inner>,
    info: ServiceInfo,
}

impl MetadataProvider for NativeMeta {
    fn info(&self) -> ServiceInfo {
        self.info.clone()
    }
    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        q: &'a MetaQuery,
    ) -> BoxFut<'a, Result<Vec<MetaCandidate>>> {
        Box::pin(async move {
            let input = serde_json::json!({ "ctx": ctx_json(ctx), "query": q });
            typed(self.inner.call(self.info.id, "meta.search", input).await?)
        })
    }
    fn details<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        kind: &'a str,
        id: &'a str,
    ) -> BoxFut<'a, Result<MetaDetails>> {
        Box::pin(async move {
            let input = serde_json::json!({ "ctx": ctx_json(ctx), "kind": kind, "id": id });
            typed(self.inner.call(self.info.id, "meta.details", input).await?)
        })
    }
}

struct NativeDownloader {
    inner: Arc<Inner>,
    info: ServiceInfo,
}

impl Downloader for NativeDownloader {
    fn info(&self) -> ServiceInfo {
        self.info.clone()
    }
    fn available(&self) -> bool {
        self.inner.enabled.load(Ordering::Relaxed)
    }
    fn handles(&self, link: &str) -> bool {
        self.inner
            .call_blocking(
                self.info.id,
                "dl.handles",
                &serde_json::json!({ "link": link }),
            )
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }
    fn search<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        query: &'a str,
        kind: Option<&'a str>,
    ) -> BoxFut<'a, Result<Vec<DownloadCandidate>>> {
        Box::pin(async move {
            let input = serde_json::json!({ "ctx": ctx_json(ctx), "query": query, "kind": kind });
            typed(self.inner.call(self.info.id, "dl.search", input).await?)
        })
    }
    fn resolve<'a>(
        &'a self,
        ctx: &'a ServiceCtx,
        id_or_link: &'a str,
    ) -> BoxFut<'a, Result<Vec<Fetch>>> {
        Box::pin(async move {
            let input = serde_json::json!({ "ctx": ctx_json(ctx), "id": id_or_link });
            typed(self.inner.call(self.info.id, "dl.resolve", input).await?)
        })
    }
}

/// One installed plugin, as the registry sees it.
struct NativePlugin {
    inner: Arc<Inner>,
    manifest: Manifest,
    mounts: Vec<MountInfo>,
    metadata: Vec<ServiceInfo>,
    downloaders: Vec<ServiceInfo>,
}

impl Plugin for NativePlugin {
    fn manifest(&self) -> Manifest {
        self.manifest.clone()
    }
    fn register(&self, r: &mut Registrar) {
        let mounts = self
            .mounts
            .iter()
            .map(|info| {
                Arc::new(NativeMount {
                    inner: self.inner.clone(),
                    info: info.clone(),
                }) as Arc<dyn MountProvider>
            })
            .collect();
        let metadata = self
            .metadata
            .iter()
            .map(|info| {
                Arc::new(NativeMeta {
                    inner: self.inner.clone(),
                    info: info.clone(),
                }) as Arc<dyn MetadataProvider>
            })
            .collect();
        let downloaders = self
            .downloaders
            .iter()
            .map(|info| {
                Arc::new(NativeDownloader {
                    inner: self.inner.clone(),
                    info: info.clone(),
                }) as Arc<dyn Downloader>
            })
            .collect();
        r.add_shared(mounts, metadata, downloaders);
    }
}

fn read_toml(dir: &Path) -> Result<PluginToml> {
    let text = std::fs::read_to_string(dir.join("plugin.toml")).map_err(Error::Io)?;
    let t: PluginToml =
        toml::from_str(&text).map_err(|e| Error::BadRequest(format!("plugin.toml: {e}")))?;
    if !valid_id(&t.id) {
        return Err(Error::BadRequest(format!(
            "plugin id {:?} must be [a-z0-9-]+",
            t.id
        )));
    }
    if t.library.contains('/') || t.library.contains("..") {
        return Err(Error::BadRequest(
            "library must be a file name in the plugin's folder".into(),
        ));
    }
    Ok(t)
}

fn load_one(
    dir: &Path,
    t: &PluginToml,
) -> std::result::Result<(Arc<Inner>, NativeManifest), String> {
    if t.abi != ABI_VERSION {
        return Err(format!(
            "built for plugin ABI {}, this Stilla has {ABI_VERSION}",
            t.abi
        ));
    }
    let header = lib_header_from_path(&dir.join(&t.library)).map_err(|e| e.to_string())?;
    let lib = header
        .init_root_module::<PluginModRef>()
        .map_err(|e| e.to_string())?;
    let abi = lib.abi_version()();
    if abi != ABI_VERSION {
        return Err(format!(
            "the library speaks ABI {abi}, this Stilla {ABI_VERSION}"
        ));
    }
    let m: NativeManifest =
        serde_json::from_str(lib.manifest()().as_str()).map_err(|e| format!("manifest: {e}"))?;
    if m.id != t.id {
        return Err(format!(
            "the library says it is {:?}, plugin.toml {:?}",
            m.id, t.id
        ));
    }
    let inner = Arc::new(Inner {
        id: t.id.clone(),
        lib,
        enabled: AtomicBool::new(!dir.join(".disabled").exists()),
        slots: Arc::new(tokio::sync::Semaphore::new(
            t.max_concurrent.unwrap_or(8).clamp(1, 64),
        )),
        timeout: std::time::Duration::from_secs(t.timeout_secs.unwrap_or(60).clamp(1, 600)),
    });
    Ok((inner, m))
}

/// Load every installed plugin, as plugins for [`crate::PluginRegistry::new`]
/// (failures are logged and shown on the admin page).
pub fn load_all(data_dir: &Path, builtin_ids: &[&str]) -> Vec<Box<dyn Plugin>> {
    let mut out: Vec<Box<dyn Plugin>> = Vec::new();
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    state.clear();
    let Ok(rd) = std::fs::read_dir(plugins_dir(data_dir)) else {
        return out;
    };
    let mut dirs: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for dir in dirs {
        let t = match read_toml(&dir) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!(dir = %dir.display(), error = %e, "not a plugin");
                continue;
            }
        };
        let mut row = Installed {
            id: t.id.clone(),
            name: t.name.clone(),
            version: t.version.clone(),
            description: t.description.clone(),
            enabled: !dir.join(".disabled").exists(),
            loaded: false,
            error: None,
            mounts: Vec::new(),
            metadata: Vec::new(),
            downloaders: Vec::new(),
            permissions: serde_json::to_value(&t.permissions).unwrap_or_default(),
        };
        if builtin_ids.contains(&t.id.as_str()) || state.iter().any(|(r, _)| r.id == t.id) {
            row.error = Some("another plugin already has this id".into());
            state.push((row, None));
            continue;
        }
        match load_one(&dir, &t) {
            Ok((inner, m)) => {
                let info_of = |id: &str, method: &str| {
                    inner
                        .call_blocking(id, method, &Value::Null)
                        .ok()
                        .and_then(|v| service_info(&v))
                        .filter(|i| i.id == id)
                };
                let metadata: Vec<ServiceInfo> = m
                    .metadata
                    .iter()
                    .filter_map(|id| info_of(id, "meta.info"))
                    .collect();
                let downloaders: Vec<ServiceInfo> = m
                    .downloaders
                    .iter()
                    .filter_map(|id| info_of(id, "dl.info"))
                    .collect();
                let mounts: Vec<MountInfo> = m
                    .mounts
                    .iter()
                    .filter(|i| valid_id(&i.id))
                    .cloned()
                    .collect();
                row.loaded = true;
                row.mounts = mounts.clone();
                row.metadata = metadata.iter().map(|i| i.id.to_string()).collect();
                row.downloaders = downloaders.iter().map(|i| i.id.to_string()).collect();
                tracing::info!(plugin = %t.id, version = %t.version, mounts = mounts.len(), "installed plugin loaded");
                out.push(Box::new(NativePlugin {
                    inner: inner.clone(),
                    manifest: Manifest {
                        id: leak(&t.id),
                        name: leak(&t.name),
                        version: leak(&t.version),
                        api: API_VERSION,
                    },
                    mounts,
                    metadata,
                    downloaders,
                }));
                state.push((row, Some(inner)));
            }
            Err(e) => {
                tracing::warn!(plugin = %t.id, error = %e, "installed plugin not loaded");
                row.error = Some(e);
                state.push((row, None));
            }
        }
    }
    out
}

/// Installed plugins, loaded or not, plus any installed since start.
pub fn installed(data_dir: &Path) -> Vec<Installed> {
    let mut rows: Vec<Installed> = STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|(r, inner)| Installed {
            enabled: inner
                .as_ref()
                .map(|i| i.enabled.load(Ordering::Relaxed))
                .unwrap_or(r.enabled),
            ..r.clone()
        })
        .collect();
    if let Ok(rd) = std::fs::read_dir(plugins_dir(data_dir)) {
        for dir in rd.filter_map(|e| e.ok()).map(|e| e.path()) {
            if let Ok(t) = read_toml(&dir)
                && !rows.iter().any(|r| r.id == t.id)
            {
                rows.push(Installed {
                    id: t.id,
                    name: t.name,
                    version: t.version,
                    description: t.description,
                    enabled: !dir.join(".disabled").exists(),
                    loaded: false,
                    error: Some("installed since Stilla started: restart to load it".into()),
                    mounts: Vec::new(),
                    metadata: Vec::new(),
                    downloaders: Vec::new(),
                    permissions: serde_json::to_value(&t.permissions).unwrap_or_default(),
                });
            }
        }
    }
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    rows
}

/// Turn an installed plugin on or off (at once; remembered across restarts).
pub fn set_enabled(data_dir: &Path, id: &str, on: bool) -> Result<()> {
    if !valid_id(id) {
        return Err(Error::BadRequest("bad plugin id".into()));
    }
    let dir = plugins_dir(data_dir).join(id);
    if !dir.join("plugin.toml").exists() {
        return Err(Error::NotFound(format!("plugin {id}")));
    }
    let flag = dir.join(".disabled");
    if on {
        let _ = std::fs::remove_file(&flag);
    } else {
        std::fs::write(&flag, b"").map_err(Error::Io)?;
    }
    for (row, inner) in STATE.lock().unwrap_or_else(|e| e.into_inner()).iter_mut() {
        if row.id == id {
            row.enabled = on;
            if let Some(i) = inner {
                i.enabled.store(on, Ordering::Relaxed);
            }
        }
    }
    Ok(())
}

/// Install from a `.tar.gz` holding `plugin.toml` and the library (at its
/// top, or in one folder). Replaces an installed plugin with the same id;
/// takes effect at the next start.
pub fn install_archive(data_dir: &Path, bytes: &[u8]) -> Result<PluginToml> {
    let staging = plugins_dir(data_dir).join(format!(".staging-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&staging).map_err(Error::Io)?;
    let result = (|| {
        let mut ar = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
        let mut total = 0u64;
        let bad =
            |e: std::io::Error| Error::BadRequest(format!("not a .tar.gz plugin archive: {e}"));
        for entry in ar.entries().map_err(bad)? {
            let mut entry = entry.map_err(bad)?;
            if !matches!(
                entry.header().entry_type(),
                tar::EntryType::Regular | tar::EntryType::Directory
            ) {
                continue; // no links, devices…
            }
            total += entry.header().size().unwrap_or(0);
            if total > 512 << 20 {
                return Err(Error::BadRequest("the archive is too large".into()));
            }
            // `unpack_in` refuses paths that leave the folder.
            entry.unpack_in(&staging).map_err(Error::Io)?;
        }
        // The plugin is at the top, or in the only folder.
        let mut root = staging.clone();
        if !root.join("plugin.toml").exists() {
            let dirs: Vec<PathBuf> = std::fs::read_dir(&staging)
                .map_err(Error::Io)?
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            match dirs.as_slice() {
                [one] if one.join("plugin.toml").exists() => root = one.clone(),
                _ => return Err(Error::BadRequest("no plugin.toml in the archive".into())),
            }
        }
        let t = read_toml(&root)?;
        if !root.join(&t.library).is_file() {
            return Err(Error::BadRequest(format!(
                "the archive has no {}",
                t.library
            )));
        }
        let target = plugins_dir(data_dir).join(&t.id);
        if target.exists() {
            let old = plugins_dir(data_dir).join(format!(".old-{}-{}", t.id, uuid::Uuid::new_v4()));
            std::fs::rename(&target, &old).map_err(Error::Io)?;
            let _ = std::fs::remove_dir_all(&old);
        }
        std::fs::rename(&root, &target).map_err(Error::Io)?;
        Ok(t)
    })();
    let _ = std::fs::remove_dir_all(&staging);
    result
}

/// Remove an installed plugin (its files; it stays loaded until restart, turned off).
pub fn uninstall(data_dir: &Path, id: &str) -> Result<()> {
    if !valid_id(id) {
        return Err(Error::BadRequest("bad plugin id".into()));
    }
    let dir = plugins_dir(data_dir).join(id);
    if !dir.join("plugin.toml").exists() {
        return Err(Error::NotFound(format!("plugin {id}")));
    }
    for (row, inner) in STATE.lock().unwrap_or_else(|e| e.into_inner()).iter_mut() {
        if row.id == id {
            if let Some(i) = inner {
                i.enabled.store(false, Ordering::Relaxed);
            }
            row.enabled = false;
            row.error = Some("uninstalled: gone after a restart".into());
        }
    }
    std::fs::remove_dir_all(&dir).map_err(Error::Io)
}
