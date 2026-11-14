# 14 — Decisions

All initial questions are resolved. New questions get appended under "Open".

## Resolved

| # | Topic | Decision |
|---|---|---|
| 1 | Native formats | `.sdoc` JSON; `.kanban` / `.sproj` / `flow.yaml` YAML; todo lists Markdown. |
| 2 | Per-file metadata (icon, cover, tags, comments, props) | **DB only** (`file_meta`, `tags`, `comments` keyed by stable `file_id`); no sidecar files. Backed up with the DB dump. |
| 3 | Tenancy | **Always multitenant via apiplant** organisations; a personal install = one user + personal workspace. |
| 4 | Formula engine | IronCalc (Rust, compiled to WASM for the browser). |
| 5 | Rich editor | ProseMirror/TipTap core + Solid node views. |
| 6 | Git server | `git http-backend` first. |
| 7 | Automation runners | **Firecracker microVMs only**; no unsandboxed host process runner (doc 11). |
| 8 | Plugins | Installed locally as **native `.so`** over a stable ABI (`abi_stable`, as in apiplant functions); trusted code; UI same-origin. Marketplace later. No WASM/sidecar plugins. |
| 9 | Requirement codes | `R<n>` top-level, `<parent><TypeLetter><n>` children, priority not in code, product key prefix in the fully-qualified code. |
| 10 | Solid 2 RC ecosystem | Accept in-house replacements where needed. |
| 11 | Database | Postgres for apiplant and Stilla; no SQLite. |
| 12 | apiplant | Used as a **Rust library**; changes (ntex upgrade to latest, `Platform` embedding, public permission checks, embedded/merged resources, JWT also carried in a cookie) land in apiplant-rs and are published. API-key login already exists. |
| 13 | Workspace layout | `<data_dir>/workspaces/<org-slug>/` (slug, not id); slug rename = directory rename via hook. |
| 14 | Versioning | Defaults in doc 16 accepted; **history does not count against quota**. Stored in `<data_dir>/versions/<org-slug>/` + Postgres metadata. |
| 15 | Retro cores | Obtained the way RetroArch does (its buildbot/online-updater sources). Stilla is a UI for RetroArch. |
| 17 | apiplant dependencies | apiplant-server is split into Cargo features (doc 18). Stilla enables `email`, `oauth`, `queues` and `admin` only. `typescript` and `storage` are off: everything is Rust, and Stilla owns `/files`. |
| 16 | Saves | Per-user `/RetroArch/` folder using RetroArch's own directory config (`saves/`, `states/`, …), shared by the web player and native RetroArch. |

## Open
- (none yet)
