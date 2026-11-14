# 05 — Frontend (Solid.js 2)

## Stack

- **Solid.js 2 — latest RC** (`solid-js@next` at implementation time; pin exact version in `web/package.json`, bump deliberately).
  Use v2 primitives (async-aware `createMemo`/`createAsync`-style derivations, `<Loading>`/boundaries, actions/optimistic
  updates) — no v1-only APIs.
- Vite + TypeScript (strict), pnpm workspace.
- Router: Solid router release compatible with Solid 2.
- Styling: CSS with design tokens (CSS custom properties) + vanilla-extract or plain CSS modules. No heavy UI kit; build `@stilla/ui`.
- Icons: Lucide.
- Virtualized lists/grids: own `VirtualList` (Solid 2 friendly) — required for 100k-item dirs.
- Tests: Vitest + Playwright E2E.

## Packages

| Package | Purpose |
|---|---|
| `@stilla/sdk` | Typed API client (generated from Rust types via `ts-rs`/`specta`), event stream hook, collab client (`yjs` + websocket provider), plugin contract types. |
| `@stilla/ui` | Design system: Button, Input, Menu, ContextMenu, Dialog, Popover, Tooltip, Tabs, Table, Toast, CommandPalette, Breadcrumbs, Splitter, Avatar, Badge, Kbd, EmptyState, Skeleton, DatePicker, Select/Combobox, TagInput, Markdown renderer. |
| `shell` | App frame, routing, file manager, app host, settings/admin. |
| `plugins/*` | One per built-in plugin. |

## Routes

```
/f/*path            file manager (dir) or app host (file / typed dir)
/f/*path?view=raw   force generic view
/search?q=
/recent  /starred  /shared  /trash
/media              media library home (movies, shows, music, photos)
/settings/*  /admin/*
/s/:token           public share
```

## Shell layout (Notion-like neatness)

```
┌───────────┬──────────────────────────────────────────────────────┐
│ Sidebar   │ Top bar: breadcrumbs · search (⌘K) · view toggles ·   │
│ - Search  │          share · user                                 │
│ - Recent  ├──────────────────────────────────────────────────────┤
│ - Starred │                                                      │
│ - Home    │  Content: folder view (grid/list/gallery/columns)     │
│ - Media   │           OR app (doc editor, board, player, repo...) │
│ - Pinned  │                                                      │
│   folders │                                         ┌──────────┐ │
│ - Mounts  │                                         │Inspector │ │
│ - Trash   │                                         │(details, │ │
│           │                                         │backlinks,│ │
│           │                                         │activity) │ │
└───────────┴─────────────────────────────────────────┴──────────┘ ┘
```

Design language: generous whitespace, Inter (or system) font, subtle borders, 8px radius, soft shadows only on overlays,
light & dark themes, keyboard-first (all actions in command palette), smooth but short (120–180ms) transitions,
emoji/icon + cover image for any file or folder (stored in the DB `file_meta` table, keyed by stable file id).

## File manager features

- Views: list (sortable columns), grid (thumbnails), gallery (media), columns (Finder-like).
- Multi-select (shift/ctrl/drag-box), drag & drop move/copy, upload by drop (folders too), paste images.
- Context menu: Open, Open with…, Rename (inline), Duplicate, Move, Copy link, Share, Download (zip for dirs), Star, Tags, Delete, plugin actions.
- "New…" menu: folder + plugin templates (Document, Spreadsheet, Base, Todo list, Kanban board, Project, Automation, Git repo, Mount source).
- Live updates via SSE; optimistic UI with rollback.
- Folder README: if a dir has `README.md`/`index.sdoc`, render it above listing (Notion page-like folders).

## App host

- Resolves handler → lazy-imports plugin UI → renders in an error boundary with suspense skeleton.
- Provides `sdk` with scoped helpers: `sdk.client` (files, search, versions, the event stream), `sdk.navigate`, and
  the app props (`path`, `meta`). Collab apps open their own `y-websocket` provider and bind it to a Yjs document
  (`web/plugins/docs/src/collab.ts`); the socket is `/api/collab/<file id>`.
- Apps can register contextual commands and inspector panels while mounted.
- Unsaved-change guards and per-app `mode` (view/edit) honoring permissions.

## Import map

```html
<script type="importmap">{"imports":{
  "solid-js":"/assets/solid-js.js","solid-js/web":"/assets/solid-js-web.js","solid-js/store":"/assets/solid-js-store.js",
  "@stilla/sdk":"/assets/sdk.js","@stilla/ui":"/assets/ui.js","yjs":"/assets/yjs.js"}}</script>
```
