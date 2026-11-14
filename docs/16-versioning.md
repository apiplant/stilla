# 16 — File Versioning

Git repositories version themselves. **Everything else in a workspace is versioned by Stilla**: every write, from any
path (web UI, collab editor, upload, WebDAV, automation, plugin, or external edit detected by the watcher), produces a
recoverable version.

## Goals

- Restore any file to any retained version; restore deleted files; restore a whole folder "as of" a date.
- Per-app diffs (text, `.sdoc`, `.kanban`, `.sproj`, sheets) and a timeline in the inspector.
- Cheap: content-addressed + deduplicated + chunked, so 100 edits of a 50 MB file don't cost 5 GB.
- Retention policies (Time-Machine-like thinning + pinned named versions), per workspace and per path.

## Non-goals / exclusions

- Git repo directories (dir kind `git`) — excluded entirely; their history is git.
- `*.flow/runs/**` (automation outputs are already immutable run folders) — excluded by default.
- Plugin virtual directories (read-only remote content).
- Configurable excludes: `.stillaignore`-style `[versioning] exclude = ["**/*.tmp", "**/node_modules/**"]`; size threshold
  (default: files > 2 GB are versioned only on explicit request — media libraries usually opt out).

## Where versions are stored

Versions have two parts, stored in different places:

| Part | Where | Content |
|---|---|---|
| **Metadata** | Postgres (Stilla-owned tables below) | which file, seq, author, source, time, label/pin, ordered chunk list |
| **Bytes** | a **version store** directory on disk (content-addressed chunks) | the actual old content, deduplicated + zstd-compressed |

The version store lives **outside the workspace roots**, so users never see it in the file manager, sync tools/WebDAV
clients never touch it, and deleting a folder can't delete its history:

```
<data_dir>/                          # --data-dir, default: /var/lib/stilla
├── versions/
│   └── <org-slug>/                    # one store per workspace → export, deletion, usage reporting
│       ├── chunks/ab/cd/<blake3>    # zstd-compressed chunk (immutable, write-once)
│       └── tmp/                     # in-flight chunk writes (atomic rename into chunks/)
├── workspaces/<org-slug>/        # live files (the VFS roots)
├── index/<org-slug>/                  # tantivy (rebuildable)
└── cache/                           # thumbnails, transcodes (rebuildable)
```

- Per-workspace override via the `workspace_settings.versions_dir` field in the admin UI, e.g. put history on a bigger/slower disk than the live files.
- A `VersionStore` trait abstracts the backend: `LocalDirStore` (default) and `S3Store` (uses `apiplant-storage`'s S3 client; chunks as objects
  `versions/<org-slug>/<hash>`) — S3 is a later milestone (M7).
- Content is always **copied** into the store, never hardlinked: external tools edit files in place, which would silently change a "historical" version.
- **Backups** must include the version store and the Postgres dump together: chunks without metadata are unreadable, and metadata without chunks is useless. `stilla backup` snapshots both; `stilla versions verify` checks every referenced chunk exists and matches its hash.
- Deleting a workspace (apiplant `organization.after_delete` hook) moves its version store to `deleted/` with the workspace for the grace period, then removes it.

## Storage format: content-addressed store (CAS)

- Files are split with **FastCDC** (avg 1 MiB, min 256 KiB, max 4 MiB) → small edits in big files only add changed chunks.
- Files < 256 KiB are stored as a single chunk.
- Chunk refs are counted in DB; garbage collection job removes unreferenced chunks after retention pruning.
- Optional: CAS backend trait so chunks can live on S3 (reuse `apiplant-storage` S3 client) — later.

Rejected alternative: making each workspace a hidden git repo — poor on large binaries, global locking, no
per-file retention, slow status on big trees. (Still offered as an *export*: "export history to git".)

## Data model (Stilla-owned tables, all with `organization_id`)

```sql
file_versions(
  id BIGSERIAL PK, organization_id, file_id,         -- file_id is stable across renames (doc 04)
  seq INT,                                           -- 1,2,3… per file
  path_at_version TEXT, size BIGINT, content_hash TEXT,  -- blake3 of whole file
  manifest JSONB,                                    -- ordered chunk hashes (or single chunk)
  mime TEXT, author_user_id NULL, source TEXT,       -- web|collab|upload|webdav|automation|plugin|external|restore
  label TEXT NULL, pinned BOOL DEFAULT false,        -- named versions ("Sent to client") never pruned
  created_at TIMESTAMPTZ, UNIQUE(file_id, seq))
fs_events(id, organization_id, file_id, kind, from_path, to_path, version_id NULL, user_id, at)
  -- create|modify|move|delete|restore: powers folder point-in-time restore and the activity feed
chunk_refs(organization_id, hash, refcount, size)
```

## Write path

```
VFS write (any source)
  └─ VersioningLayer (wraps every writable provider, inside stilla-vfs)
       1. if excluded → plain write
       2. before overwrite: if current content not yet captured (hash ≠ latest version hash) → snapshot it (catches external edits we missed)
       3. atomic write new content
       4. snapshot new content → file_versions(seq+1) + fs_events(modify)
       5. emit FileVersioned event (inspector refresh, index)
```

- Snapshotting streams the bytes through the chunker while writing (one pass, no re-read) for uploads.
- **Coalescing**: many writes to the same file by the same author within a window (default 10 min for collab/autosave
  sources, 0 for explicit uploads) **replace** the last unpinned version instead of appending — keeps history meaningful.
- **Collab docs** (yrs): file flushes are frequent; versions are cut on: idle 2 min, last editor leaves, explicit
  "Save version" (labelled + pinned), or coalescing window end. Version entry lists all contributing authors.
- **Delete**: final content is already versioned; `fs_events(delete)`; trash (doc 06) becomes a view over deleted files
  with versions → "Restore" recreates from latest version. Trash and versions share one storage.
- **Move/rename**: `fs_events(move)` only, history follows `file_id`.
- **External edits** (watcher): changed hash → snapshot with `source=external`, author unknown.

## Retention

Default policy (per workspace, overridable per path prefix via `version_retention` resource in admin UI):

```toml
keep_all_for = "24h"
hourly_for   = "7d"      # keep newest per hour
daily_for    = "90d"
weekly_for   = "1y"
max_versions_per_file = 500
max_storage = "unlimited" # optional absolute cap; history does NOT count against the workspace quota
pinned = "forever"
deleted_files_for = "30d"
```

Prune + GC run as nightly jobs; dry-run report in admin UI. Quota applies to live files only; history size is reported separately (admin UI) but never counted.

## API

```
GET  /api/fs/versions?path=&cursor=          → list (seq, time, author, source, size, label, pinned)
GET  /api/fs/raw?path=&version=<seq>          → historical content (Range supported)
GET  /api/fs/diff?path=&from=<seq>&to=<seq|current>  → plugin-provided diff (JSON) or text diff
POST /api/fs/versions/restore {path, seq, as_copy?}  → writes content as new version (source=restore); never destroys history
POST /api/fs/versions/label   {path, seq, label, pinned}
DELETE /api/fs/versions {path, seq}           → admin only (e.g. leaked secret); deletes chunks if unreferenced
GET  /api/fs/snapshot?path=<dir>&at=<ts>      → virtual read-only listing of the folder as it was
POST /api/fs/snapshot/restore {path, at, mode: overwrite|into_new_folder}
GET  /api/fs/activity?path=<dir>              → fs_events feed
```

Point-in-time folder view is also mounted as a virtual provider: `/.history/<path>@2026-11-14T10:00` — browsable
in the file manager like any folder (files-as-abstraction).

## Diffs — plugin hook

```rust
pub trait Differ: Send + Sync {
    fn matches(&self, mime: &str) -> bool;
    async fn diff(&self, old: Bytes, new: Bytes) -> Result<DiffDoc>;   // JSON rendered by the plugin's UI
}
// Registrar::differ(...); UI contribution: previews["diff:<mime>"]
```

| Type | Diff |
|---|---|
| text/markdown/code | line + word diff (`similar` crate), side-by-side or inline |
| `.sdoc` | structural block diff (added/removed/changed blocks, rendered inline with highlights) |
| `.kanban` | cards added/removed/moved column/edited fields |
| `.sproj` | requirements/UCs added/removed/changed (by code) |
| `.ssheet`/`.xlsx` | changed cells per sheet |
| `.sbase` | schema changes + rows added/removed/changed |
| images | side-by-side / swipe / onion skin |
| other binary | metadata only + download both |

## UI

- Inspector "History" tab: timeline grouped by day, author avatars, source icon, labels; click → preview that version in the
  file's own app in **read-only mode** (`mode: "view"`, `version: seq` passed to the app) with "Restore" / "Compare with current" / "Download".
- Apps with collab (docs, kanban, sheets) show "Version history" mode with diff highlighting.
- Folder context menu: "Show folder as of…" (date picker) and "Restore deleted items".
- Admin: retention rules, storage usage, prune preview.

## Interaction with other features

- **Index**: only the current version is indexed (history search is a later feature).
- **Shares**: share links always serve current version unless created with `version=seq` (immutable link).
- **Automations**: `fs.changed` triggers receive `{old_seq, new_seq}`; actions `fs/restore-version`, `fs/label-version`.
- **Projects/Requirements**: baselines = pinned labelled versions of the `.sproj` ("Baseline v1.0"); compare baseline vs current via the `.sproj` differ.
- **Backups**: `.stilla/versions/` must be included in backups (it is not rebuildable).

**Built (M3).** The differ hook is `Registrar::differ(impl Differ)`: `matches(name)` and `diff(old, new) -> Option<Vec<Change>>`,
where a `Change` is `{ op: added|removed|changed|moved, key, title, details[] }`. `POST /api/fs/diff { name, old, new }`
runs the file's differ (`{ changes: null }` when there is none). Kanban (cards added, removed, archived, moved between
columns, fields changed; columns), projects (products, requirements and use cases by fully-qualified code, field by
field — so a pinned baseline compares with now) and documents (blocks added, removed and edited, by the heading they
sit under; `.sdoc` as its Markdown) have one. The compare dialog lists the changes and keeps the line diff a click away.
