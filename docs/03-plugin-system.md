# 03 — Plugin System

Everything beyond the VFS/HTTP/auth/DB core is a plugin. Built-in plugins use the **same** API as external ones
(they just link statically), which keeps the API honest.

## Plugin kinds

| Kind | How | Trust | Use |
|---|---|---|---|
| **Built-in** | Rust crate implementing `Plugin`, linked into the binary | full | All first-party apps. |
| **Installed** | **native shared library (`.so`)** + UI bundle, dropped into `<data_dir>/plugins/<id>/` | full (trusted code, like any locally installed software) | Third-party / own extensions: media sources, file handlers, indexers, apps. |

Installed plugins follow the same pattern apiplant uses for its functions (`apiplant-abi`): a **stable C ABI via
[`abi_stable`]**, defined in a small `stilla-plugin-abi` crate. A plugin built against ABI major `N` loads in any Stilla
host with ABI major `N`, regardless of compiler version. Only `#[repr(C)]`/`abi_stable` types and JSON strings cross the
boundary; ntex/tokio/sea-orm never do. The host wraps the FFI module into the same `Plugin` trait the built-ins use, so
the rest of Stilla can't tell the difference.

No WASM, no sidecar protocol. A plugin that needs an external tool (e.g. `yt-dlp`, `ffmpeg`) just spawns it itself.
**Marketplace later** (signed packages, versions, one-click install); for now: copy a folder or upload a `.tar.zst` in the admin UI.

## Manifest (`plugin.toml`)

```toml
id = "youtube"
name = "YouTube Source"
version = "0.1.0"
api = "1"                       # stilla plugin API major
kind = "native"                 # builtin | native
library = "libstilla_youtube.so" # per target: libraries = { "x86_64-linux" = "...", "aarch64-linux" = "..." }
abi = 1

[permissions]                   # declarative: shown to the admin on install and enforced by HostContext handles
                                # (best-effort: native code is trusted, this documents intent)
http = ["https://www.googleapis.com/*", "https://*.googlevideo.com/*"]
secrets = ["api_key"]
fs = []                         # VFS paths the plugin may read/write (scoped)
db = "kv"                       # none | kv | sql (own schema prefix)

[provides]
providers = ["youtube"]          # VFS provider ids (mountable)
handlers = []                    # file handler ids
routes = []                      # http route prefixes under /p/<id>/
indexers = []
dir_detectors = []
templates = []                   # "New…" menu entries
settings_schema = "settings.schema.json"

[ui]
entry = "ui/index.js"           # ES module, default export = UiPlugin
```

Installed plugins live in `<data_dir>/plugins/<id>/` (`plugin.toml`, the `.so`, `ui/`). Installed by an instance admin (apiplant global admin) only; enabled per workspace.

## Backend API (Rust)

```rust
pub trait Plugin: Send + Sync + 'static {
    fn manifest(&self) -> &Manifest;
    async fn init(&self, host: &HostContext) -> Result<()>;
    fn register(&self, r: &mut Registrar);   // declare everything below
    async fn shutdown(&self) -> Result<()> { Ok(()) }
}

impl Registrar {
    fn provider(&mut self, id: &str, factory: impl ProviderFactory);
    fn file_handler(&mut self, h: FileHandler);           // mime/glob → ui entry + server ops
    fn dir_detector(&mut self, d: impl DirDetector);
    fn routes(&mut self, f: impl FnOnce(&mut ntex::web::ServiceConfig)); // mounted at /p/<id>/ (or a reserved root prefix with permission, e.g. /git/)
    fn indexer(&mut self, i: impl Indexer);               // extract text/metadata/links for search
    fn thumbnailer(&mut self, t: impl Thumbnailer);
    fn job(&mut self, kind: &str, h: impl JobHandler);
    fn on_event(&mut self, filter: EventFilter, h: impl EventHandler);
    fn template(&mut self, t: Template);                  // "New Kanban board" etc.
    fn collab_schema(&mut self, mime: &str, s: impl CollabAdapter); // file <-> yrs doc
    fn migrations(&mut self, m: &'static [Migration]);    // own tables prefixed p_<id>_
}

pub struct HostContext {
    pub vfs: VfsHandle,        // ACL-checked as the acting user or as plugin principal
    pub db: PluginDb,          // scoped
    pub search: SearchHandle,
    pub jobs: JobsHandle,
    pub events: EventBus,
    pub secrets: SecretStore,
    pub http: HttpClient,      // allowlisted
    pub config: PluginConfig,
}
```

Inter-plugin calls: plugins can expose typed services (`host.service::<dyn KanbanApi>("kanban")`) — e.g.
`projects` uses `kanban` to create issues linked to requirements; `automations` uses `git` for push triggers.

> **Implemented today (M0–M2).** `Plugin` is `manifest`, `register(&self, r)` and an optional `init(host)`; the
> registrar has `file_handler`, `routes` (mounted at `/p/<id>/`), `ui`, `resource` (an apiplant resource, so the
> plugin gets tables, an API and an admin section), `template` ("New…" entries), `extractor` (text and file links for
> search and backlinks) and `collab` (`CollabCodec`: load a file into a yrs document, save it back). The rest above —
> providers, directory detectors, thumbnailers, jobs, event hooks, plugin migrations and the native ABI — is the
> target; see the roadmap for when each lands.

## Native ABI (`stilla-plugin-abi`, sketch)

```rust
#[repr(C)] #[derive(StableAbi)]
#[sabi(kind(Prefix(prefix_ref = PluginModRef)))]
pub struct PluginMod {
    pub abi_version: extern "C" fn() -> u32,
    pub manifest: extern "C" fn() -> RString,                     // plugin.toml as JSON
    #[sabi(last_prefix_field)]
    pub new_plugin: extern "C" fn(host: HostApi_TO<'static, RBox<()>>) -> RResult<PluginBox, RString>,
}

#[sabi_trait]
pub trait AbiPlugin: Send + Sync {
    fn register(&self) -> RString;                                 // JSON list of contributions (handlers, providers, routes, …)
    fn call(&self, contribution: RStr<'_>, method: RStr<'_>, input: RStr<'_>) -> FfiFuture<RResult<RString, RString>>;
    fn open_stream(&self, provider: RStr<'_>, path: RStr<'_>, range: ROption<ByteRange>) -> FfiFuture<RResult<StreamBox, RString>>;
    fn handle_http(&self, req: AbiRequest) -> FfiFuture<AbiResponse>;  // routes under /p/<id>/
}

#[sabi_trait]
pub trait HostApi: Send + Sync {                                   // what the plugin can call back
    fn vfs(&self, op: RStr<'_>, input: RStr<'_>) -> FfiFuture<RResult<RString, RString>>;  // ACL-checked
    fn db_query(&self, sql: RStr<'_>, params: RStr<'_>) -> FfiFuture<RResult<RString, RString>>; // own p_<id>_ schema
    fn kv_get(&self, key: RStr<'_>) -> ROption<RVec<u8>>;
    fn kv_set(&self, key: RStr<'_>, value: RSlice<'_, u8>);
    fn secret(&self, name: RStr<'_>) -> ROption<RString>;
    fn emit(&self, event: RStr<'_>, payload: RStr<'_>);
    fn log(&self, level: u8, msg: RStr<'_>);
}
```

A `stilla-plugin-sdk` crate hides the FFI: plugin authors implement the normal async `Plugin` trait and use
`stilla_plugin!(MyPlugin)`; the macro generates the `PluginMod` export. Template: `cargo stilla-plugin new`.

The installed `podcast-rss` example in `examples/plugins/` exposes feeds as folders of episodes.

Safety notes: a panic inside a plugin is caught at the FFI boundary (`catch_unwind`, `panic = "unwind"` like apiplant);
a crash (segfault) takes the process down, which is the accepted cost of native plugins → plugins are admin-installed only.

## UI plugin contract (frontend)

```ts
// @stilla/sdk
export interface UiPlugin {
  id: string;
  apps?: Record<string, AppComponent>;        // keyed by handler id, e.g. "kanban.board"
  workspaceApps?: Record<string, (props: { sdk: Sdk }) => unknown>;
  panels?: PanelContribution[];               // sidebar / inspector panels
  fileActions?: FileAction[];                 // context menu items
  newItems?: NewItemContribution[];           // "New…" menu
  settings?: Component<SettingsProps>;
  previews?: Record<string, PreviewComponent>; // small inline previews in grid/inspector
}
export type AppComponent = Component<{ path: string; meta: FileMeta; sdk: Sdk; mode: "view" | "edit" }>;
```

- Loaded with dynamic `import()`; `solid-js`, `solid-js/web`, `@stilla/sdk`, `@stilla/ui` are **externals** resolved through an
  import map provided by the shell → one Solid runtime, shared reactivity, consistent design.
- Built-in plugin UIs are built with the same Vite library config (`web/plugin.vite.config.ts`) as external ones.
- Installed plugin UIs are trusted (same origin), consistent with the `.so` being trusted code.

## Lifecycle

`discover → validate manifest → check api version → permission approval (external) → init → register → ready`.
Enable/disable at runtime for external plugins (routes guarded by an enabled flag). Unloading a `.so` requires a restart; disabling is immediate.
Built-ins can be disabled via config (`[plugins] disabled = ["media"]`) at startup.

**Built (M3).** Three more built-in plugins use the same API: `todo`, `kanban` and `projects`. Helpers every plugin
route needs are in `stilla_plugin_api` (`path_param`, `query_param`, `read_file`, `write_file`, `lock_file` — one writer
per file — `resolve_ref` for `stilla://f/<id>` links, `user_handle`). One plugin calls another as a Rust crate
(`projects` depends on `stilla-plugin-kanban` and uses its `api` module); plugins also contribute differs
(`Registrar::differ`, doc 16). Plugin UIs can share code from `web/plugins/shared` (bundled into each).

**Media services (M4).** Plugins can also add metadata providers and downloaders (`Registrar::metadata_provider`,
`Registrar::downloader`; traits in `stilla_plugin_api::services`, doc 19), and mark a file handler `immersive` to
take the whole window (the app then gets `AppProps.leave`).

**Built (M4): installed plugins.** `stilla-plugin-abi` is the boundary: one `abi_stable` root module (`PluginMod`:
`abi_version`, `manifest`, `call(contribution, method, input)`), layout-checked at load, with only JSON strings
crossing it (`wire`: `NativeManifest`, `MountEntry`, `MountFile`…). Unlike the sketch above, calls are synchronous:
the host runs each on a worker thread, so no async runtime crosses the boundary and a plugin can simply block on the
network or a child process. Each plugin runs at most `max_concurrent` calls at once (plugin.toml, default 8; more wait) and a call
answers within `timeout_secs` (default 60) or fails; a timed-out call keeps its slot until it really returns, so a
stuck plugin cannot take over the worker pool. `stilla-plugin-sdk` hides the rest: implement `NativePlugin` (or `Mounts`), write
`stilla_plugin!(MyPlugin)` in a `cdylib` crate that also depends on `abi_stable`, and package it with
`scripts/package-plugin.sh <folder>` (→ `target/plugins/<id>-<version>.tar.gz`). The SDK's `http_get` sends
Stilla's User-Agent and refuses addresses on the server's own network; panics are caught at the boundary.
At start, `native::load_all` loads `<data_dir>/plugins/<id>/` (`plugin.toml` + library) and wraps each into the same
`Plugin` trait: its mount providers, metadata providers (`meta.*`) and downloaders (`dl.*`) join the built-ins'.
**Admin → Plugins** (`/plugins`, instance administrators only; `GET /api/admin/plugins`): install from a `.tar.gz`
(loaded at the next start), turn on and off at once (a `.disabled` file; calls are refused while off), remove.
The `podcast-rss` example exposes feeds as folders of episodes. `youtube-source` provides compatibility for existing
YouTube mounts. YouTube discovery is in the streaming gallery, where compiled plugins contribute via
`Registrar::streaming_provider`. `Registrar::mount_provider` adds mount providers from compiled plugins.
