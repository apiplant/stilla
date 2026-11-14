# 06 — Files & Media

## `files` plugin

- Previews: images, PDF (pdf.js), text/code (syntax highlighting with Shiki, lazy), audio/video (delegates to media player), archives (list contents).
- Thumbnails: images (`image`), video (ffmpeg frame at 10%), PDF first page (pdfium optional), docs (render title + first lines).
- Trash with restore + retention policy.
- Versions: full versioning of every non-git file — see doc 16. Trash is a view over deleted files and their versions.
- Resumable uploads (tus-like), streamed zip downloads.
- WebDAV (`webdav` plugin, `dav-server` crate) so the root can be mounted in OS file managers.

## `media` plugin

### Library

A library is a **media directory** (doc 19): any folder turned into one of five kinds — movies, TV shows, music,
short videos, games — which then opens in a big-screen media UI backed by a library index and online metadata databases.

Scanner (job): ffprobe for duration/streams/codecs/tags; music tags via `lofty`; EXIF via `kamadak-exif`;
filename parsing for movies/shows (`Title (Year)`, `S01E02`); optional metadata agents (TMDB/MusicBrainz) as **plugins**.
Results → `p_media_items`, `p_media_streams`, artwork cached in `.stilla/cache/art/`. Sidecar `.nfo`/poster.jpg respected.

Library UI: home with continue-watching, recently added, per-library grids, show→season→episode, artist→album→track, photo timeline/map.
Playback progress stored per user (`p_media_progress`).

### Streaming

- Direct play: `/api/fs/raw` with Range (fast path, zero-copy where possible).
- Transcode when codec/container unsupported by client: `GET /stream/<file_id>/master.m3u8` → HLS via ffmpeg (segments generated on demand,
  cached in `.stilla/cache/transcode/` with LRU cap); hardware accel config (vaapi/nvenc/qsv) optional.
- Client capability detection (`MediaSource.isTypeSupported`, `canPlayType`) decides direct vs HLS (hls.js).
- Subtitles: external `.srt/.vtt/.ass` (converted to VTT), embedded extracted on demand.

### Web player (media handler UI)

- Video: custom Solid controls over `<video>` (+hls.js), keyboard shortcuts, PiP, fullscreen, speed, audio/sub track selection, chapters, resume, next-episode.
- Audio: persistent mini-player docked at bottom of shell across navigation, queue, shuffle/repeat, folder-as-playlist, `.m3u` support, waveform scrub (optional), MediaSession API.
- Images: lightbox with zoom/pan, slideshow, EXIF panel, prev/next within folder.
- Playlists are files (`.m3u8`, or `.splaylist` JSON) — files-first again.

### Streaming gallery

Open **Media → Streaming** in the web shell or **Streaming** in the native gallery picker. Select a provider to
browse its categories or search its catalog. Series list their seasons and episodes. Direct videos play in both
clients. The web gallery uses provider embeds where supported, and the native gallery opens those titles in the
system browser.

**Open Movies** is a small key-free sample of Blender animation. For **YouTube**, a workspace admin opens
**Provider settings**, saves a YouTube Data API v3 key, and enables the provider. Stilla keeps the key server-side.
YouTube handles embedded playback, and the gallery links to the watch page for videos that require it.

Plugins compiled with Stilla add catalogs through `Registrar::streaming_provider`. A provider returns categories,
pages of titles, and details with a direct, embedded, or external playback link. Browse and details use
`/p/media/streaming/browse` and `/p/media/streaming/detail` in the active workspace. Podcasts and other
file-like external sources can still use VFS mounts.

The legacy `youtube-source` plugin remains available for existing YouTube mounts. To move to the streaming gallery,
save a Data API key in the workspace and navigate to **Media → Streaming → YouTube**.
