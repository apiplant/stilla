# 17 — Retrogaming (`games` plugin)

**Stilla is a UI for RetroArch.** Stilla doesn't host emulators itself. It provides the library, the file browsing and the
launcher/player screens, and delegates emulation, cores, core updates and save formats to **RetroArch**, doing things
the way RetroArch does them. Users supply their own ROMs and BIOS; Stilla ships no game content.

## Library

A games library is a **media directory of kind Games** (doc 19): any folder, turned into one from its menu.
Layout is free; system detection uses folder names, extensions and headers.

Scanner (`games.scan` job) mirrors **RetroArch's own scanner**:
- Uses RetroArch's **database files** (`libretro-database` `.rdb`, the same ones RetroArch downloads) to identify ROMs by CRC/serial.
- Writes per-system **RetroArch playlists** (`.lpl`, JSON) into the user's RetroArch folder, so native RetroArch sees the same library.
- Artwork: **libretro-thumbnails** (Named_Boxarts / Named_Snaps / Named_Titles), the same source and naming RetroArch uses; cached in `<data_dir>/cache/games/`.
- Optional richer metadata (descriptions, genres) via a scraper plugin, stored in DB.
- Multi-disc via `.m3u`; archives handled like RetroArch does (core-dependent).
- Results → `p_games_items` (system, title, crc, db match, playlist, artwork, last played, play time per user).

## Cores and assets: obtained the way RetroArch does

- Cores, core info files, databases, thumbnails, shaders, overlays and assets come from **RetroArch's online updater sources**
  (libretro buildbot URLs as configured in `retroarch.cfg`: `core_updater_buildbot_cores_url`, `core_updater_buildbot_assets_url`).
- Stilla's admin "Core updater" screen is a UI over that same mechanism. Native RetroArch can also run its own updater, since they share directories.
- Core choice per system follows RetroArch's core info files (`.info`: supported extensions, required BIOS + MD5), and the user can pick when several cores match.

## Playing

### 1. In the browser: RetroArch Web Player
- Uses the official **RetroArch Emscripten build** (`retroarch.js` + emscripten cores from the buildbot) inside a Stilla-styled player frame.
  It is RetroArch itself, so its menu (Quick Menu, shaders, remaps, cheats, states, rewind) is available unchanged. Stilla adds an outer UI: library, game page, launch, fullscreen, save-slot browser.
- Stilla generates the per-user `retroarch.cfg` for the web player from the same user config as native RetroArch (below), and syncs the
  emscripten virtual FS (`/home/web_user/retroarch/userdata`) ⇄ the user's RetroArch folder on Stilla through the VFS API (saves, states, configs, remaps, screenshots).
- ROM and BIOS are streamed in from the VFS on launch.

### 2. Native RetroArch (TV / HTPC / desktop)
- `stilla-retro-agent` (small Rust daemon) runs next to a native RetroArch install, registers with Stilla using an API key, and mounts or syncs the user's
  RetroArch folder and the ROM library (WebDAV mount or on-demand cache).
- "Play on <device>" from the web UI → the agent launches `retroarch -L <core> <rom> --config <user cfg>`. Control (pause, save state, quit, screenshot) goes through
  RetroArch's **network command interface** (UDP 55355).

## Saves: a user folder laid out the way RetroArch lays it out

Each user has a RetroArch home in their personal workspace (visible, versioned by doc 16):

```
/RetroArch/                      # in the user's personal workspace
├── retroarch.cfg                # user's RetroArch config (shared by web player + native agent; Stilla edits a whitelisted subset in its UI)
├── saves/                       # savefile_directory   (.srm etc.)
├── states/                      # savestate_directory  (.state, .state.png)
├── screenshots/                 # screenshot_directory
├── config/                      # rgui_config_directory: per-core / per-game overrides, remaps/
├── playlists/                   # playlist_directory (.lpl written by Stilla's scanner)
├── cheats/  shaders/ (user presets)
└── system/                      # system_directory: BIOS (or point at a shared BIOS folder in a workspace)
```

- Directory keys and sorting options (`sort_savefiles_enable`, `sort_savestates_enable`, `…_by_content_enable`) are **RetroArch's**, so a save made in the browser is picked up by native RetroArch and vice versa (same core required, as in RetroArch).
- Shared, read-only assets (cores, databases, thumbnails, system-wide shaders) live in `<data_dir>/retroarch/` and are not per user.
- Saves and states get version history (coalescing 5 min) → "restore yesterday's save".

## UI

- `/games` home: continue playing, recently added, per-system shelves (RetroArch playlists), filters, favourites (RetroArch `content_favorites.lpl`).
- Game page: box art/snap/title screen, metadata, save states (thumbnails from `.state.png`), play time, "Play in browser" / "Play on <device>".
- Opening a ROM in the file manager launches it.
- Gamepad-navigable big-picture mode.

## Later
- Netplay (RetroArch netplay; relay through Stilla for browser players).
- RetroAchievements (configured through RetroArch's own `cheevos_*` settings).

## Built (browser library stage)

- The media directory kind `games` scans common ROM extensions into game and system rows. The Games menu exposes system shelves,
  recently added games, collections, and search. Selecting a game opens its information page, where online metadata can be refreshed,
  manually matched, or edited. Game records use the existing media collection references, so games can be added to collections.
- Game box art and screenshots use `libretro-thumbnails`; Wikidata and Wikipedia provide game descriptions, release years, genres,
  and lead artwork when a title matches. The system row supplies the platform context used by RetroArch's thumbnail set.
- Selecting a game opens the locally hosted WebRetro v6.5 RetroArch WebAssembly frontend. Its 24 bundled cores cover the systems
  shipped with that upstream build; Stilla chooses a core from the detected system. The frontend provides its own RetroArch menu,
  controls, cheats, shaders, screenshots, SRAM and save-state import/export. ROMs are fetched from the authenticated workspace raw
  file route. The WebRetro MIT license and upstream notice are included under `web/plugins/media/dist/retroarch/`.
- The Games test library is `/Media/Games`; the supplied Pokémon Red ROM is stored there for local testing. Its paired Red/Blue
  Wikidata entry provides the description, with the ROM-specific libretro box art preferred for the cover.

The browser frontend currently keeps SRAM and states in the browser's IndexedDB and export/import controls. Sync to `/RetroArch/`,
RetroArch's online core updater and `.lpl` playlist generation, native RetroArch agents, and netplay are not implemented yet.
