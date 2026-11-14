# 01 — Architecture

## High level

```
┌──────────────────────────── Browser ─────────────────────────────┐
│  Solid.js 2 shell (file manager, router, design system)          │
│   └─ dynamically imported plugin UI modules (apps, panels, ...)  │
└──────────────▲─────────────────────────────▲─────────────────────┘
               │ REST/JSON + SSE/WebSocket    │ protocol endpoints
               │ /api/...                     │ (/git/..., /dav/..., /stream/...)
┌──────────────┴──────────── stilla (ntex) ───┴─────────────────────┐
│  HTTP layer: auth middleware, router, static assets (embedded)    │
│  Plugin host: registry, routes, file handlers, hooks, event bus   │
│  VFS: mount table → providers (local fs, plugin-virtual, ...)     │
│  Services: DB (Postgres)   , Search (Tantivy), Watcher (notify),  │
│            Jobs (background queue), Blob cache, Thumbnailer       │
│  Built-in plugins: files, media, docs, sheets, bases, todo,       │
│            kanban, projects, git, automations, webdav             │
│  Installed plugins: native .so (abi_stable), admin-installed      │
└───────────────────────────────────────────────────────────────────┘
               │
          Workspace roots on disk + .stilla/ (index, versions CAS, cache)      Postgres (apiplant + Stilla tables)
```

## Tech choices

| Area | Choice | Notes |
|---|---|---|
| HTTP server | **ntex 4.8** (same version as apiplant-rs; tokio feature) | ntex-files not used for core serving; custom range-aware streaming handler. WebSockets via `ntex::ws`. |
| Async runtime | tokio (via ntex `tokio` feature) | Needed for sea-orm, notify, gix blocking pools. |
| Platform | **apiplant-rs used as a Rust library** (crate dependencies, not the `apiplant` binary/CLI) | Users, orgs/tenancy, permissions, API keys, OAuth, admin dashboard. Doc 15. |
| Database | **Postgres** via apiplant (sea-orm/sea-query) | Stilla-owned derived tables via its own migrations, every row scoped by `organization_id`. |
| Versioning | own CAS: `fastcdc` + `blake3` + `zstd` | Doc 16. |
| Retro cores | RetroArch itself: RetroArch Web Player build (browser) + native RetroArch (via agent) | Doc 17. |
| Full-text search | **Tantivy** | Index in `.stilla/index/`. |
| FS watching | `notify` + debouncer | Feeds indexer and live UI updates. |
| Git | `gix` (gitoxide) for reads; smart-HTTP via `git http-backend` CGI fallback initially, native gix server later | See doc 10. |
| Media probing | `ffprobe` / `ffmpeg` (external binary, optional) | Transcode + thumbnails; feature-detected at startup. |
| Images | `image` + `fast_image_resize`, `libheif` optional | Thumbnails. |
| XLSX | `calamine` (read), `rust_xlsxwriter` (write) | Doc 07. |
| CRDT / collab | **`yrs`** (Yjs Rust port) | Realtime co-editing for docs/sheets/boards; persisted back into the plain file. |
| Installed plugins | native `.so` over a stable ABI (`abi_stable`, same approach as `apiplant-abi`) | Doc 03. |
| Automation sandbox | **Firecracker** microVMs | Doc 11. |
| Auth | provided by apiplant (argon2, JWT, API keys, OAuth) ; JWT also carried in an HttpOnly cookie (upstream addition) | Docs 12, 15. |
| Frontend | **Solid.js 2.0**, Vite, TypeScript, `@solidjs/router` (v2-compatible) | Doc 05. |
| Editor | TipTap/ProseMirror core (framework-agnostic) wrapped in Solid, y-prosemirror | Doc 07. |
| Serialization | serde, serde_json, serde_yaml(-ng), toml | |
| Config | `stilla.toml` in `.stilla/` + CLI flags + env (`STILLA_*`) | |
| Logging | `tracing` + `tracing-subscriber` | |

> Rule: always pin Solid to the **latest 2.x RC** available at implementation time (`solid-js@next` check), and keep all plugin UIs on the same version via a shared import map (doc 05).

## Repository layout (cargo workspace + pnpm workspace)

```
stilla/
├── Cargo.toml                 # workspace
├── crates/
│   ├── stilla/                # binary: CLI (clap), boot, wiring
│   ├── stilla-core/           # shared types: VfsPath, FileMeta, errors, ids
│   ├── stilla-vfs/            # VFS, mount table, providers, file-type resolution
│   ├── stilla-platform/       # apiplant embedding: embedded app dir, resources, hooks, Caller → WorkspaceCtx
│   ├── stilla-db/             # Stilla-owned tables & repositories (org-scoped), migrations
│   ├── stilla-versions/       # CAS, VersioningLayer, retention, snapshots, differ registry
│   ├── stilla-search/         # tantivy schema, indexer, query
│   ├── stilla-http/           # ntex app, middleware, core routes, asset embedding
│   ├── stilla-plugin-api/     # the public Plugin trait + host context (what plugins depend on)
│   ├── stilla-plugin-abi/     # stable FFI contract for .so plugins
│   ├── stilla-plugin-sdk/     # author-facing crate + stilla_plugin! macro
│   ├── stilla-plugin-host/    # registry, lifecycle, .so loader
│   ├── stilla-jobs/           # background job queue (persisted in Postgres, `FOR UPDATE SKIP LOCKED`)
│   ├── stilla-collab/         # yrs rooms, websocket sync, persistence adapters
│   └── plugins/
│       ├── files/             # generic file ops, previews, thumbnails, trash
│       ├── media/             # library, scanner, streaming, transcoding
│       ├── docs/              # .sdoc + .md + .txt
│       ├── sheets/            # .ssheet + .xlsx + .csv
│       ├── bases/             # .sbase (Airtable-like)
│       ├── todo/              # .todo
│       ├── kanban/            # .kanban
│       ├── projects/          # .sproj requirements management
│       ├── git/               # repos, smart HTTP
│       ├── automations/       # .flow directories, runner
│       ├── games/             # retrogaming: ROM library, cores, saves, RetroArch agent
│       └── webdav/            # optional: mount the VFS over WebDAV
├── web/
│   ├── package.json           # pnpm workspace
│   ├── shell/                 # main SPA (file manager + app host)
│   ├── sdk/                   # @stilla/sdk: typed API client, plugin UI contract, hooks
│   ├── ui/                    # @stilla/ui: design system components
│   └── plugins/<name>/        # UI part of each built-in plugin (built to ES modules)
├── examples/plugins/          # youtube-source (.so), rss-podcasts, etc.
└── docs/
```

Each built-in plugin = Rust crate `crates/plugins/<name>` **+** UI package `web/plugins/<name>`.
The UI bundle is embedded in the binary (`rust-embed`/`include_dir`) and served at
`/plugins/<id>/ui/<file>`.

## Request flow example: opening `/Work/Spec.sdoc`

1. Shell navigates to `/f/Work/Spec.sdoc`.
2. `GET /api/fs/stat?path=/Work/Spec.sdoc` → `FileMeta { kind: File, mime: application/vnd.stilla.doc+json, size, mtime, handlers: ["docs.editor", "files.raw"] }`.
3. Shell picks the default handler `docs.editor` → `import("/plugins/docs/ui/index.js")` → mounts `EditorApp` with `{ path, meta, sdk }`.
4. Editor opens `ws /api/collab/<file-id>?ws=<org>`; server loads file → yrs doc; edits sync live and are flushed back to `Spec.sdoc` (a moment after typing pauses, atomically, through the versioning write path).
5. Watcher sees the write → indexer job updates Tantivy + the `links` table (backlinks).

## Concurrency / persistence rules

- **Atomic writes**: write to `.<name>.stilla-tmp` + fsync + rename.
- **Optimistic concurrency** for non-collab writes: `If-Match: <etag>` (etag = mtime+size+inode hash or content hash).
- **Room history**: a room keeps its Yjs state in `<data_dir>/.stilla/collab/<file id>.y` with the etag of the file it
  matches. Reopened on an unchanged file (the last editor left, or the server restarted), the room has the same
  history, so an editor that reconnects with what it had merges into it rather than adding the document a second
  time. An editor whose state comes from another history (the file changed while it was away) is closed with code
  4409 and remounts with a fresh document.
- **External edits**: the watcher tells an open collab room; a room with nothing unsaved reloads the file and every editor follows; a room with unsaved edits keeps them and saves over the file (the outside content was captured into history by the indexer).
- **Long work** (indexing, thumbnails, transcoding, automations) → `stilla-jobs` queue, never in request handlers.

## Events

An in-process event bus (`tokio::sync::broadcast`) with typed events:
`FileCreated/Modified/Deleted/Moved`, `IndexUpdated`, `JobProgress`, `AutomationRun*`, plugin-defined events.
Frontend subscribes via a single `GET /api/events` SSE stream (filtered by paths the client watches + ACL).
