# 13 — Roadmap

Each milestone ends with a runnable, demoable binary. Plugin architecture is built **first** so no feature is hard-wired into core.

## M0 — Foundations (week 1–2) — **done**
- Cargo + pnpm workspaces, CI (fmt, clippy, tests, web build), `stilla serve <dir>`.
- `stilla-core`, `stilla-vfs` (local provider, path safety, MIME/dir detection), `stilla-db` (Postgres, migrations), config, tracing.
- ntex HTTP: `/api/fs/*` (stat/list/raw with Range/upload/mkdir/move/copy/delete), SSE events, embedded assets.
- Plugin API v0 (`Plugin`, `Registrar`, `HostContext`), registry, built-in plugin loading.
- **apiplant-rs work, released before Stilla depends on it** (docs 15, 18): upgrade to latest ntex → Cargo features per subsystem (payments, ai, cache, telemetry, functions, typescript, … off for Stilla) → embeddable `Platform` → public `Caller`/`access::check` → embedded/merged resources → JWT-in-cookie transport.
- `stilla-platform`: embed apiplant (as a Rust library, multitenant on), workspaces at `workspaces/<org-slug>/`, Stilla resources, org hooks (workspace dirs), workspace switcher; admin UI at `/admin/`. Postgres via docker-compose for dev.
- `stilla-versions` v0: CAS + VersioningLayer on every write, versions list/raw/restore API (UI in M1).
- Frontend: Solid 2 RC shell, router, `@stilla/sdk`, `@stilla/ui` basics, import map, app host with dynamic plugin UI loading.
- **DoD**: browse/upload/download/rename/delete in a neat file manager; a "hello" plugin registers a handler + route + UI.
- **Status (done)**: all of the above, verified by `tests/e2e` (API suite + headless-browser smoke test) in CI. Differences from
  the plan: the shell uses its own small router (Solid Router 2 is still prerelease); org hooks and plugin resources use
  apiplant's `Platform::on` / `App::add_resource` (0.11.1); the history panel and text preview/editor from M1 already
  exist. Carried into M1: the mount table over `VfsProvider`, trash, ACL grants, Stilla's remaining resources.

## M1 — File manager complete + search (week 3–4) — **done**
- Views (list/grid/columns), DnD, context menus, multi-select, "New…" templates, trash, starred/recent, inspector.
- Versioning UI: History tab, text/image diffs, restore, labels/pins, folder "as of" view, retention jobs + admin rules.
- Watcher, scanner, job queue, Tantivy indexing, search API + ⌘K palette, thumbnails (images/video), previews (pdf/text/code).
- **DoD**: 100k files dir is smooth; search finds content of md/txt within seconds of saving.
- **Status (done)**: measured — a 100k-file folder lists in ~1.3 s (one request) and scrolls at 60 fps with ~30 rows
  in the DOM; a save is searchable in under a second; 20k files dropped in from outside are searchable in ~5 s. All of it
  is in `tests/e2e`. Differences from the plan: thumbnails are made on first request (cached by etag) rather than by
  jobs; code previews use a small built-in highlighter instead of Shiki; the folder "as of" view comes from history, so
  never-versioned files (inside git repos, > 2 GB) are not in it. Carried into M2: the mount table over `VfsProvider`,
  ACL grants, plugin `Indexer`s (the `.sdoc` text extractor comes with the docs plugin).

## M2 — Documents (week 5–8) — **done**
- docs plugin: `.sdoc`, `.md` (WYSIWYG + source), `.txt`; slash menu, tables, embeds, `[[` file links, backlinks, export.
- `stilla-collab` (yrs rooms, WS, persistence to file, external-edit reconciliation); presence.
- **DoD**: two browsers co-edit a doc; links survive renames; markdown round-trips GFM test corpus.
- **Status (done)**: all three DoD checks run in `tests/e2e` (browser, two contexts): the editors see each other's
  presence and edits and the file on disk gets both; a `[[` link still opens the file after a rename; the six-file
  GFM corpus (basics, lists, blocks, tables, raw HTML/frontmatter/footnotes, callouts/toggles/marks) comes back byte
  for byte, both directly and through Yjs. The editor is TipTap over Yjs (the server speaks the `y-websocket`
  protocol with `yrs` rooms) with `/` and `[[` menus, a floating format bar and link editor, a block handle (turn
  into, duplicate, move, delete), callouts (saved as GFM alerts), toggles (saved as `<details>`), tables with a
  toolbar, highlighted code with a language picker, Markdown paste, outline, word count, and export to
  Markdown/HTML/PDF; `.txt` opens in a co-edited CodeMirror. Every save goes through `Files`, so it is versioned
  (coalesced per author), indexed and announced; a room flushes a moment after typing pauses, at least every few
  seconds, and when the last editor leaves. Backlinks are fed by a `links` table keyed by stable file id, and the
  panel refreshes as the index learns about a save. The 07 doc lists the M2.1 additions: Markdown source mode for
  `.md`; `@` mentions and `@today`/`@tomorrow`/`@yesterday`; page icons and covers; comments; non-image embeds
  (video, audio, files, Stilla-file previews, bookmarks); math (KaTeX), mermaid, columns; Shiki highlighting and
  mermaid previews. Code highlighting now uses Shiki rather than lowlight. Fixed on the way:
  `yrs` text offsets now count UTF-16 units like the browser (text with `—` no longer crashed the server); opening a
  document no longer changes it (a second editor could overwrite what the first was typing); file links keep their
  `stilla://` scheme; a no-op handshake update no longer marks a room dirty (it could save over an outside edit).
  M2.2 (doc 07): formulas and bookmarks edited in place instead of browser prompts, `$…$` typing, and `plot`,
  `chart` and `usecase` diagram blocks plus Mermaid class diagrams. Fixed: a document doubled after the server
  restarted while it was open (the editor's old state merged into a room rebuilt from the file); rooms now keep their
  Yjs history across closes and restarts, and an editor from another history is made to reload (doc 01). E2E:
  `web/e2e/editor.mjs` covers the editor features end to end.

## M3 — Tasks & Projects (week 9–12) — **done**
- todo plugin, kanban plugin (file + dir forms, KanbanApi), projects plugin (requirements, UCs, codes, matrix, diagrams, issue creation).
- Differs for `.sdoc`, `.kanban`, `.sproj`; requirement baselines = pinned versions.
- **DoD**: ShelfApp example project with UCs, nested reqs `R0F1`, issues created on a board and status synced back.
- **Status (done)**: `web/e2e/tasks.mjs` (in `tests/e2e/run.sh`) creates the ShelfApp example, adds `R1F1`, creates an
  issue from `R1` (card `SHELF-1` on `/ShelfApp.kanban`, linked back), drags the card to Done in the board and sees `R1`
  become `implemented`; it also covers bulk issues, the traceability matrix, the use case editor and diagrams, exports,
  boards in both forms, todo lists and the structural diffs. What is left of docs 08/09 is listed under "Not yet" there.

## M4 — Media (week 13–16) — **done**
- **Media directories** (doc 19): any folder can be made a Movies, TV shows, Music or Short videos directory; opening it shows a big-screen media UI instead of the file manager, from a library index built by scanning that folder and matching online databases (TMDB, TheTVDB, MusicBrainz + Cover Art Archive, …, as provider plugins). "Browse as folder" switches back.
- media plugin: scanner (ffprobe, tags, exif), direct play, HLS transcode, player (video/audio/image), mini-player, progress.
- `.so` plugin loading (`stilla-plugin-abi` + `stilla-plugin-sdk`), admin install/enable UI, `.mount` files, mount table UI; example `podcast-rss` + `youtube-source` plugins.
- Multi-workspace end-to-end (apiplant orgs), ACL grants, share links, OAuth/OIDC via apiplant.
- **Status**: media directories (all four kinds), the scanner and index, direct play and on-demand HLS, the media UI,
  metadata providers, downloaders, and our own player (subtitles drawn by us and downloaded, audio stream switching,
  synced lyrics fetched on scan, choices per person and show) are built and covered by `web/e2e/media.mjs` (doc 19
  "Built"). Installed `.so` plugins (`stilla-plugin-abi` + `stilla-plugin-sdk`, Admin → Plugins), `.mount` files
  and the `podcast-rss` and `youtube-source` examples are built and covered by `tests/e2e/plugins.sh` (doc 03, doc 02
  "Built"). Workspaces, members with roles, path grants, OIDC/OAuth sign-in and read-only share links are built
  (doc 12 "Built"), and edit share links (guests co-edit documents under a name) and the mount table followed. The
  phone half of the DoD is checked on an emulated Pixel 7 in `web/e2e/media.mjs` (a transcoded film plays, the
  player fits the screen); not yet on a real phone. Media collections are built (doc 19 "fourth stage"); albums wait
  for the Photos kind (M4.5). Still missing: a keyless
  subtitle source (none reachable today).
- **Subtitles and lyrics, downloaded**: subtitle providers (metadata-style plugins, keyless first, e.g.
  OpenSubtitles with an optional key, Podnapisi, Addic7ed for TV) for films, TV episodes and clips, matched by
  file hash, then title/year/episode; pick a language, saved as a sidecar `.srt` next to the video. Lyrics for music
  (LRCLIB, keyless, synced `.lrc` when available, else plain), saved as a sidecar `.lrc`; embedded lyrics tags are read
  too. Fetched automatically on scan for the user's preferred languages, or on demand from the player ("Find
  subtitles…" / "Find lyrics…"). Clips with yt-dlp also take the source's own subtitles (`--write-subs`).
- **Own player UI, no native browser controls**: one custom control bar for video (and the music player): play/pause,
  seek bar with buffered range and hover time, volume/mute, speed, next/previous, fullscreen, picture-in-picture,
  auto-hide on idle, the same keys and TV-remote focus. Subtitles are drawn by us (parsed SRT/VTT/ASS-as-text from
  sidecars, embedded tracks extracted by ffmpeg to WebVTT), with a **subtitle menu**: off / each track / download
  more, a delay offset, and size. An **audio menu** lists every audio stream (language, codec, channels from
  ffprobe); switching uses the browser's audio tracks when it plays directly, otherwise restarts HLS with that
  stream mapped, keeping the position. The music player shows synced lyrics scrolling with the song (plain lyrics
  when not synced). The chosen subtitle and audio language are remembered per user and per show.
- **Media collections**: hand-picked sets of items, with playlists scoped to one media gallery (ordered, play all /
  shuffle, drag to reorder, up next),
  a **collection** for films and shows (a shelf like "Christmas films", sorted by title or year), an **album** for
  photos (cover, slideshow, shared like any album). Items stay where they are; a collection holds references, so
  one item can be in many. Stored per workspace, owned by a user, shareable with the workspace or a share link;
  shown as their own row on each library's home, and openable full-screen in the media UI.
- **DoD**: watch a movie that needs transcoding on a phone; browse a YouTube channel as a folder and play a video; a folder of films becomes a poster wall with correct titles and artwork; a TV folder shows seasons and "next up"; a film with two audio tracks switches language mid-film in our own player, finds and shows downloaded subtitles; a song shows synced lyrics; a gallery playlist plays in order and shuffles.

## M4.5 — Photos, accounts and quotas
- **Photos** (a fifth media directory kind, doc 19): a Google Photos–style timeline (by day / month / year, a
  scrubber), albums, a map from GPS, favourites, a lightbox with zoom and EXIF; HEIC/RAW previews; videos inline.
- **Every library has its own index in the database** (not only a JSON cache): `p_media_items`, `p_media_people`,
  `p_media_faces`, `p_media_art`, so libraries can be searched, filtered and extended (albums, favourites, faces).
- **Face detection and grouping** for photos, on the server (a small ONNX model run as a background job), with
  "People" clusters a user names; names become searchable.
- **Accounts, workspaces and quotas**: everyone who signs up gets a personal workspace with the default quota and can
  invite people to it, or create more organisations and invite others there. The super admin has global settings
  (sign-up open/closed, the default quota for new users) and can raise or lower one user's quota. Usage counts live
  files (history does not count, doc 16); writes over quota are refused with a clear message.
- **Status**: Photos (timeline, scrubber, albums, places, favourites, lightbox with zoom and EXIF, HEIC/RAW
  previews, videos), the database index (`p_media_items`, cross-library search) and favourites are built (doc 19
  "M4.5, first stage"). Accounts and quotas are built: sign-up open or closed at run time (password and OAuth
  alike), a default quota, one person's own quota, usage over the workspaces a person owns (history not counted, the
  trash counted until emptied), writes and uploads over it refused with 507 before bytes move, Admin → Accounts and a
  storage meter in the sidebar (`stilla_platform::quota`, `tests/e2e/quotas.sh`). Face detection and People clusters
  are now built too (InsightFace/ArcFace, doc 19 "people, and what a photo shows"). Still missing: a keyless subtitle
  source (none reachable today).
- **DoD**: a phone's camera roll uploaded into a Photos directory shows as a timeline with places and people; a new
  user starts with an empty personal workspace and the default quota; the super admin doubles one user's quota.

## M5 — Sheets, Bases, Git (week 17–22)
- sheets plugin (IronCalc evaluation, xlsx/csv/ssheet), bases plugin (fields, views, forms, API).
- git plugin: smart HTTP via http-backend, repo browser, commits/diffs/blame, card auto-links.
- **Git history, done properly**: a commit graph (branches and merges drawn as lanes), filter by author / path /
  message, compare two commits or branches, file history and blame side by side, checkout a branch, create a branch
  or tag, revert a commit — from the repo folder's own view, keyboard friendly.
- **A real code editor** for source files (CodeMirror 6, already used for `.txt` and Markdown source): syntax for
  the common languages, a file tree of the folder, tabs, search and replace across files, go to line / symbol,
  minimap-free but with folding, bracket matching, multiple cursors, format on save where a formatter is configured,
  and the same live co-editing and version history as documents. Opens by default for code files.
- **DoD**: `git clone/push` against Stilla; edit an xlsx and reopen in Excel; base with kanban/calendar views.

## M6 — Automations (week 23–26)
- `.flow` dirs, YAML schema, triggers (manual, schedule, file, git push, kanban, webhook), DAG executor, Firecracker runner (`stilla-runner` + `stilla-vm-agent`, images, snapshots, vsock, network policy), artifacts, live logs, UI.
- Built-in actions from plugins: git/checkout, fs/*, artifacts/*, kanban/*, http/request, notify/*.
- **DoD**: push to repo triggers build, artifacts appear in `runs/N/artifacts/`, failure creates a kanban card.

## M6.5 — Retrogaming (week 27–29)
- The **Games** kind of media directory (doc 19) on the same index and UI, with libretro-database, libretro-thumbnails, IGDB and ScreenScraper providers.
- games plugin: RetroArch-compatible scanner (`.rdb` databases, `.lpl` playlists, libretro-thumbnails), core updater UI over RetroArch's buildbot sources, RetroArch Web Player embedding with per-user RetroArch folder sync, big-picture mode.
- `stilla-retro-agent` + native RetroArch launch via network commands.
- **DoD**: SNES/GBA/PSX game from library plays in browser with a gamepad; save on desktop, continue on TV via RetroArch.

## M7 — Polish & 1.0
- Netplay, RetroAchievements.
- Plugin marketplace (signed packages).
- Pull requests, WebDAV, SSH git, docx/pandoc, charts in sheets, mobile layout pass, accessibility audit, perf budgets, docs site, Docker image, plugin SDK docs & templates (`cargo stilla-plugin new`, `pnpm create stilla-plugin`).

## M7.5 — Theming

- **Media gallery theming**: the media UI (poster walls, player chrome, lightbox, People screens) becomes
  themeable per workspace and per user — accent colour, density, light/dark, and a few built-in palettes
  (cinema dark, daylight, high-contrast). Saved as a plain `.theme.toml` in the workspace so it versions and
  syncs like any file; kiosk/TV mode locks the theme.
- **Files view theming**: the file manager (list/grid/columns views, inspector, context menus) gets the same
  theme system — accent, density, light/dark, and the same `.theme.toml` storage, so a workspace can look
  consistent across the files and media surfaces.

## M8 — Configurable dashboard and *arr / home automation integrations

- **Dashboard** (a new kind of home, configurable per workspace and per user, "cooler than
  glanceapp.com"): a grid of widgets anyone can arrange — clock/weather, calendar, RSS/Atom,
  bookmarks, search, media "continue watching/playing", downloads queue, *arr wanted/missing,
  Home Assistant entities, Spoolman inventory, server stats. Drag to reorder, resize, pick
  columns; saved as a plain `.dashboard.toml` in the workspace so it versions and syncs like
  any file. Themes, light/dark, kiosk/TV mode, public read-only share link.
- **Downloaders / integrations** (as `Downloader` and `Service` plugins, configured under
  Sources with an API key or base URL): Seerr (request movies/shows), Sonarr (TV), Radarr
  (films), Prowlarr (indexers), Bazarr (subtitles), Maintainerr (cleanup rules),
  FlareSolverr (Cloudflare bypass proxy for the above), a generic torrent downloader
  (magnet links and `.torrent`, via the server's torrent client), Spoolman (3D-print
  spool inventory and remaining weight), and Home Assistant (entities, scenes, dashboards).
  Each integration exposes its wanted/missing queue to the dashboard widgets and to "Get
  more" where it makes sense.

## M8.5 — Streaming sources and ebook libraries
- **Streaming media galleries**, available in both the desktop app and the web app. People can search provider catalogs
  and browse categories without first mounting a remote directory. A provider plugin owns catalog fetching and playback
  resolution, so services can be added independently (for example, YouTube, reanime.to, and miruro.to); start with free
  services and leave room for paid APIs such as Netflix later. YouTube uses the official Data API and its API key is
  configured in provider settings. A provider can return a single video or a structured series with seasons and
  episodes. This replaces the mounted-directory YouTube playlist plugin.
- **Ebook galleries and viewers**, available in both the desktop app and the web app. Add PDF, EPUB, MOBI and other
  standard ebook formats as a first-class media type, with a polished reading experience, library browsing, resume
  position, and format-appropriate navigation and rendering.
- **Streaming and ebook UI polish**: give both galleries a focused design pass in the web app and desktop app, with
  desktop as the priority. Refine discovery, library and reader layouts, navigation, typography, spacing, empty and
  loading states, and playback/reading controls so they feel coherent and comfortable at desktop sizes.
- **DoD**: search a streaming provider, browse its categories, and play a video; open a series, choose a season and
  episode, and resume playback on desktop and web; configure a YouTube API key in provider settings; read and resume a
  PDF, EPUB, and MOBI book in both apps; the old YouTube mount is no longer required for streaming playback; the
  streaming gallery and ebook reader have consistent, polished desktop layouts in both apps.

## Cross-cutting quality gates
- Rust: `clippy -D warnings`, unit tests per crate, integration tests spinning a server on a temp root, path traversal fuzzing (cargo-fuzz).
- Web: Vitest units, Playwright E2E per plugin happy path.
- Perf budgets: list 10k entries < 150ms server; first paint < 1s on LAN; doc open < 300ms.
- Every file format has a versioned schema (`stilla: <kind>/<n>`) + JSON Schema in `schemas/` + migration code.
