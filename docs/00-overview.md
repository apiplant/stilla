# Stilla — Project Overview

> Everything is a file. Every file opens in an app. Every app is a plugin.

Stilla is a self-hostable, single-binary workspace server written in Rust (ntex) with a
Solid.js 2 frontend. It merges three products into one file-centric model:

1. **File server** (Google Drive-like): browse, upload, share, search, preview.
2. **Media server** (Kodi/Jellyfin-like): library, streaming, transcoding, external sources via plugins, **retrogaming** (libretro/RetroArch).
3. **Work suite** (Notion / Docs / Sheets / Airtable / Trello / Jira-lite / GitHub-lite):
   documents, spreadsheets, databases, todo lists, kanban boards, requirements management,
   git repositories and automations (CI-like "actions").

## Core principles

| Principle | Meaning |
|---|---|
| **Files are the source of truth** | Every piece of user data lives in plain files on disk under the root directory. A document is a file, a kanban board is a file, a project is a file, a git repo is a directory, an automation is a directory. Deleting the database loses nothing but caches/indexes. |
| **Database is a derived index** | Postgres (shared with apiplant) + Tantivy store metadata, indexes, thumbnails. Rebuildable from the filesystem — except platform data (users, workspaces, shares, grants), per-file metadata (icons, tags, comments: DB-only) and version history, which must be backed up. |
| **Everything is a plugin** | Core = VFS + HTTP + auth + plugin host + DB. Git, media, docs, sheets, kanban, etc. are all plugins using the same public API — built-in ones are just compiled in. |
| **Plugins own API *and* UI** | A plugin can register HTTP routes (incl. protocol endpoints such as git smart-HTTP or WebDAV), file handlers, virtual directories, indexers, and Solid.js UI modules. |
| **Interoperability** | Files stay in open/readable formats (Markdown, JSON, YAML, CSV, XLSX). A git repo served by Stilla works with a normal `git` client. |
| **Everything is versioned** | Every non-git file write creates a recoverable version (dedup CAS, retention, per-app diffs). Git repos keep their own history. |
| **Platform from apiplant** | Users, multitenancy (organisation = workspace), permissions, API keys, OAuth and the auto-generated admin UI come from `apiplant-rs` used as a library. |
| **Self-hostable** | One `stilla` binary (frontend embedded) + Postgres. `docker compose up` gives both. |

## Starting the app

```
stilla serve --data-dir /var/lib/stilla --database-url postgres://… --bind 0.0.0.0:8080
```

- Always multitenant (apiplant organisations). Each workspace root is `<data_dir>/workspaces/<org-slug>/`, which is `/` in that workspace's VFS.
- `<data_dir>` also holds `versions/`, `index/`, `cache/`, `plugins/` (installed `.so` plugins), `runner/` (Firecracker images), `retroarch/` (shared RetroArch assets).
- First start: runs migrations, creates the global admin (interactive prompt or `STILLA_ADMIN_PASSWORD`) and their personal workspace, then indexes in the background.

## Document map

| Doc | Content |
|---|---|
| [01-architecture.md](01-architecture.md) | Workspace layout, crates, runtime, request flow |
| [02-vfs.md](02-vfs.md) | Virtual filesystem, mounts, providers, file types / MIME resolution |
| [03-plugin-system.md](03-plugin-system.md) | Plugin model (backend + UI), lifecycle, APIs, native `.so` plugins |
| [04-database-indexing.md](04-database-indexing.md) | Postgres schema, Tantivy search, watcher, indexing of plugin dirs |
| [05-frontend.md](05-frontend.md) | Solid.js 2 shell, file manager, app routing, design system |
| [06-apps-files-media.md](06-apps-files-media.md) | File manager features, media server, player, media source plugins |
| [07-apps-documents.md](07-apps-documents.md) | Docs/Notion editor, Markdown/TXT, Sheets/XLSX, Bases (Airtable) |
| [08-apps-tasks.md](08-apps-tasks.md) | Todo lists, Kanban boards |
| [09-apps-projects.md](09-apps-projects.md) | Requirements & use-case management |
| [10-apps-git.md](10-apps-git.md) | Git repository browser + smart HTTP |
| [11-apps-automations.md](11-apps-automations.md) | Automations (Actions-like), runners, artifacts |
| [12-security-auth.md](12-security-auth.md) | Users, ACLs, sharing, sandboxing |
| [13-roadmap.md](13-roadmap.md) | Milestones, ordering, definition of done |
| [14-open-questions.md](14-open-questions.md) | Decisions to confirm before/during implementation |
| [15-apiplant-integration.md](15-apiplant-integration.md) | apiplant as library: users, tenancy, admin UI, required upstream changes |
| [16-versioning.md](16-versioning.md) | File versioning for everything except git repos |
| [18-apiplant-features.md](18-apiplant-features.md) | apiplant-rs Cargo features refactor to drop unused deps (Stripe, Redis, V8, OTel, …) |
| [17-apps-retrogaming.md](17-apps-retrogaming.md) | Retrogaming: ROM library, libretro cores in browser, native RetroArch |
