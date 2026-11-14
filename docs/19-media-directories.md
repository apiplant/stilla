# 19 — Media directories

Any folder can be **turned into a media directory**. Opening it no longer
shows the file manager: it shows a big-screen, 10-foot style media UI (posters,
backdrops, shelves, a player) driven by a **media library index** of what is
in that folder, enriched from online metadata databases. The files stay
exactly where they are, as they are; "Browse as folder" always switches back.

This replaces the earlier `.library.toml` marker of doc 06 and the separate
library marker of doc 17: there is one mechanism for all seven kinds.

## Media directory kinds

| Kind | What the index understands | Metadata sources (provider plugins) | UI |
|---|---|---|---|
| **Movies** | one film per file or per folder (`Title (Year)/`), editions, extras, external/embedded subtitles, `.nfo` + `poster.jpg` sidecars | TMDB, OMDb (IMDb ids), Fanart.tv | poster wall, genre/year/collection shelves, detail page with cast, trailer, resume |
| **TV shows** | show → season → episode from folder and file names (`S01E02`, `1x02`, absolute numbering, specials), multi-episode files | TheTVDB, TMDB TV, Fanart.tv | show wall, season and episode lists, "next up", watched marks |
| **Music** | artist → album → track from tags (ID3, Vorbis, MP4) then folders; compilations, multi-disc, cover art | MusicBrainz + Cover Art Archive, Discogs, Last.fm, lyrics (LRCLIB) | artists/albums grid, album page, queue, the persistent mini-player |
| **Short videos** | clips, home videos, recordings, downloaded channels: date-first, no external identity | none required (EXIF/creation date, optional channel metadata from the source plugin) | timeline / feed grid with hover previews, autoplay next |
| **Photos** | pictures (JPEG, PNG, WebP, GIF, HEIC/HEIF/AVIF, camera RAW) and videos, by when they were taken (EXIF); each folder an album | none: EXIF (date, place, camera, exposure) | timeline by day/month/year with a scrubber, albums, places map, favourites, lightbox with zoom and details |
| **Games** | systems and ROMs, RetroArch-style (doc 17): `.rdb` CRC/serial matching, playlists, multi-disc `.m3u` | libretro-database + libretro-thumbnails, IGDB, ScreenScraper, TheGamesDB | system shelves, box art wall, launcher (doc 17) |
| **eBooks** | one book per file, with an optional matching cover image (`Book.jpg` or `Book-cover.jpg`) | filename and local metadata overrides | title wall, recently added, continue reading, page reader |

## Turning a folder into a media directory

- From the folder's menu or the inspector: **Make a media directory → kind**.
- Stored as `media_library` rows (an apiplant resource, per workspace, contributed by the
  `media` plugin with `Registrar::resource`): `path` (by stable folder id, so a rename keeps it), `kind`,
  enabled providers and their options (language, region, preferred artwork), scan schedule.
- Also expressible as a file for files-first setups: `.stilla-media.toml` in the folder (`kind = "movies"`),
  read on scan; the resource wins when both exist.
- A directory is a media directory for everybody in the workspace; what each person has watched or
  played is per user.
- Nesting: a media directory inside another one is a separate library; scans do not overlap.

## Reading eBooks

Choose **Make a media directory → eBooks** or set `kind = "ebooks"` in the
folder marker. Books open in the web and Linux Gallery readers. The web file
manager can also open a supported book directly. Both readers offer page
navigation, zoom, chapter navigation for books with a table of contents, and
adjustable text size for reflowable books. Gallery reading positions are saved
per workspace member and can be resumed in either client.

For reading, install MuPDF's `mutool` on the Stilla server. It renders PDF, EPUB,
FictionBook (FB2), CBZ and XPS. Install Calibre's optional `ebook-convert` on
the server to read DRM-free MOBI, AZW/AZW3/AZW4, PRC, PDB, LIT, LRF, FBZ, CBR and
CB7. Stilla converts those formats to EPUB in a temporary cache. Book rendering
uses the original file for directly supported formats.

## The library index

- A **scan job** per media directory (on creation, on watcher changes under it, nightly reconcile)
  walks the folder and builds the index in plugin tables (doc 04 naming):
  `p_media_items` (kind, title, sort title, year, ids per provider, parent: show/season/album/system,
  number, runtime, the file id(s) it is made of), `p_media_people`, `p_media_art` (poster, backdrop,
  thumb, logo: cached under `<data_dir>/cache/media/`), `p_media_streams` (codecs, tracks, from ffprobe),
  and per user `p_media_progress` (position, watched, play count, last played, rating).
- Identification order: sidecars (`.nfo`, `.cue`, embedded tags) → file/folder name parsing →
  provider search by name (+ year) → manual match from the UI ("Fix match"), which pins the provider id.
- The index is a **projection**: deleting it loses nothing but watched state, which lives in its own table
  and follows items by provider id and file id. Index rows follow renames (stable file ids, doc 16).
- Indexed text (titles, overviews, people) also feeds workspace search (doc 04), so ⌘K finds
  "Blade Runner" and "Vangelis".

## Metadata providers

- Each database is a **provider plugin** implementing `MetadataProvider`
  (`search(kind, query, year) → candidates`, `details(id) → item, people, art`, `rate_limit()`),
  built-in or installed `.so` (doc 03). Providers are enabled per media directory, with an order.
- API keys are workspace **secrets** (doc 15 `secret` resource); providers that need none
  (MusicBrainz, libretro-database) work out of the box.
- Responses are cached (per provider, per id, with TTL) so rescans do not hit the network, and requests
  respect each service's rate limits and terms; artwork is downloaded once.
- Offline-first: with no provider (or no network), items still appear with names from files and
  embedded art; matching can be redone later.

## The media UI

- Opening a media directory in the shell mounts the `media` plugin's app for the directory kind
  (a typed directory, doc 02 "directory apps"), with **Browse as folder** in its header.
- Big-screen friendly: large artwork, horizontal shelves, keyboard / remote / gamepad navigation
  (arrow keys, Enter, Back), a "TV mode" that hides the shell chrome, readable at 3 m.
- Home of a media directory: Continue watching / playing, Recently added, Next up (TV), shelves by
  genre / decade / collection / artist / system; then a full wall with sort and filters.
- Detail pages: backdrop, logo, overview, cast and crew, technical info (resolution, HDR, audio
  channels), versions and extras, trailer, "Play", "Resume from 42:10", "Mark watched".
- Playback uses the M4 players (direct play or HLS, doc 06); games use the RetroArch player (doc 17).
- Progress is reported every few seconds and on pause/exit; the next episode / track autoplays.

## Roadmap placement

- **M4 (Media)**: media directories for Movies, TV shows, Music and Short videos; the scanner and index;
  TMDB, TheTVDB, MusicBrainz + Cover Art Archive providers; the media UI and players.
- **M6.5 (Retrogaming)**: the Games kind on the same index and UI, with libretro-database,
  libretro-thumbnails, IGDB and ScreenScraper providers.
- **DoD (M4)**: a folder of films becomes a poster wall with correct titles and artwork within minutes;
  a TV folder shows seasons and "next up"; a music folder plays as albums; switching back to
  "Browse as folder" shows the same files untouched.

## Built (M4, first stage)

`stilla-plugin-media` and `web/plugins/media`; try it with `scripts/make-media-samples.sh <folder> [--mark]`, which
makes films, a TV show, two albums and clips with ffmpeg.

- **Turning a folder into one**: the folder's menu → "Make a media directory: Movies / TV shows / Music / Short videos"
  writes `.stilla-media.toml` (`kind`, optional `title`); "Stop being a media directory" removes it. The folder's type
  becomes `inode/x-stilla-media`, opened by the `media.library` app; "Open with → Browse as folder" shows the files.
  (The `media_library` resource with per-directory provider settings is not built yet; the file is the source.)
- **Index**: `scan.rs` builds it per kind from sidecars (`movie.nfo`, `tvshow.nfo`, `poster`/`folder`/`cover`,
  `fanart`/`backdrop`, `<stem>-poster`, `seasonNN-poster`, `.srt`/`.vtt`), ffprobe (duration, codecs, resolution, HDR,
  channels, tags, embedded covers) and names (`names.rs`: `Title (Year)`, release names, `S01E02`, `1x02`,
  multi-episode, `Season N`, `Specials`, `NN - Track`, `D-NN Track`; extras folders, trailers and samples skipped).
  Nested media directories are their own libraries. The index is a JSON cache under
  `<data_dir>/cache/media/index/`; probes are reused for unchanged files. Scans run in the background on first open,
  on "Rescan", and a few seconds after files under the folder are added, removed or moved.
- **Progress** is per person in `p_media_progress` (position, duration, watched, play count): past 95 %, or within 30 s
  of the end for anything over two minutes, counts as watched.
- **Playback**: direct play when the browser can (MP4/WebM/audio it supports); otherwise HLS made on demand — one
  ffmpeg run per 6-second segment (H.264 + AAC, or AAC alone), cached under `cache/media/hls/`, at most three ffmpeg
  processes at once — so seeking never waits for a whole transcode. Embedded covers and video frames are extracted
  once (`/p/media/art`); subtitles are served as WebVTT. Video and audio files opened from the file manager use the
  same fallback.
- **UI**: dark 10-foot style; arrow keys move between tiles, Enter opens, Backspace goes back; "TV mode" is full
  screen. Movies: continue watching, recently added, a shelf per genre, a wall with filter and sort; detail page
  with backdrop, overview, technical badges, Play / Resume / From the start / Mark watched. TV: next up, recently
  added, show wall; show page with season tabs, episodes with watched marks and progress. Music: recently added,
  artists, album wall; album and artist pages; a docked player with queue, shuffle, repeat and Media Session.
  Short videos: grouped by month, previews on hover, autoplay in order. The video player resumes, reports progress
  every 5 s and on pause/exit, offers "up next" with a countdown, and has keyboard controls (space, ←/→, f, n, Esc).

Not yet: online metadata providers (TMDB, TheTVDB, MusicBrainz + Cover Art Archive) and "Fix match"; titles in
workspace search; the mini-player docked in the shell across navigation; trailers, cast and crew.

## Built (M4, second stage): the media centre, metadata and downloads

- **Full screen**: a media directory's app is *immersive* (`FileHandler.immersive`): the shell hides its sidebar and
  file toolbar and the app gets `leave()`. Its top bar has the library, Search, Get more, Sources, Rescan, TV (full
  screen), **Files** (the plain folder, `?as=files`; "Open as Media library" goes back) and a clock. Under it, category
  tiles per kind (films: Home, Genres, Title, Year, Unwatched, Recently added; TV: Next up, Shows…; music: Albums,
  Artists, Genres, Years…), then shelves and walls over the focused item's fanart. Icons are monochrome SVG.
- **Services** are pluggable (`stilla_plugin_api::services`): a `MetadataProvider` (`search`, `details`) or a
  `Downloader` (`search`, `handles(link)`, `resolve` → HTTP fetches, a program, or a native transfer) declares
  whether it needs a key (`none`, `optional`, `required`). Any plugin adds them with `Registrar::metadata_provider`
  and `Registrar::downloader`. A shared `ServiceCtx` gives an HTTP client that caches responses on disk and keeps to
  each host's rate limit. Per workspace (`p_service_settings`): on/off, order, API key (admins only; never sent back), and
  options such as yt-dlp's cookies (a file or a browser, also admins only).
- **Metadata** (`stilla-plugin-metadata`), no setup: TVmaze (shows, episodes, stills, cast), Wikidata + Wikipedia
  (films: summary, lead image, director, cast, IMDb/TMDB ids), MusicBrainz + Cover Art Archive (albums, artists,
  covers; one request a second), Wikidata + Wikipedia (game descriptions and lead artwork), and libretro-thumbnails
  (game box art by system). With a key: TMDB (films and TV, posters, backdrops, cast, every episode). After a scan
  each film, show, album, artist and game is matched — only when title and year agree — and posters, plots, genres,
  cast, ratings and episode titles fill in what the files lack. Open a game to rescan its metadata or correct a match.
  Remote images are fetched once by the server under an opaque id (the server never fetches a URL a browser sends).
  **Fix match** searches the providers and pins an entry, or "not in any database"; pins live next to the files in
  `.stilla-media-matches.json`.
- **Downloads** (`stilla-plugin-downloads`): **Get more** searches the enabled downloaders, or takes a link; pick
  results (each in its own `Title (Year)` folder if wanted) and they download into the library, with progress and
  cancel. The job list is scoped to the open library; failed or cancelled jobs can resume from retained partial
  files. Built in: MEGA links via megadl-rs (folder links list their files to pick), a direct link, the Internet
  Archive (public-domain films, music, software; licence shown), yt-dlp when installed. Files are staged inside the
  workspace and adopted like uploads (versioned, indexed). The server refuses links into its own network (loopback,
  private, link-local) and checks every redirect.

**Social media (Rust port of Social-Media-Downloader).** The `social` downloader takes a link to a public post and
lists its pictures and videos (a gallery or carousel item by item, or all at once): X/Twitter (syndication API),
Reddit (its API with your free "installed app" id, or the public JSON; DASH video and audio merged by ffmpeg),
Bluesky (public AppView: pictures, galleries, HLS video), Mastodon (any instance's status API), TikTok (page data),
Instagram (public embed page), Facebook and Threads (OpenGraph). Files are named after the platform, the author and
the post. Stilla identifies itself with its own User-Agent; a platform that refuses apps gets a clear error, not a
disguised request. When the social extractor understands a link, the generic "this link" results are not offered.

## Built (M4, third stage): our own player, subtitles, audio streams, lyrics

- **Player UI**: video and music use our controls, never the browser's (`<video>` has no `controls`; the file viewer
  plays through the same player). The control bar has play/pause, previous/next, ±10 s, a seek bar with the buffered
  range and the time under the pointer, volume, the time, subtitles, audio (when a file has more than one stream),
  speed, picture-in-picture and full screen. It hides after 3 s of playing without activity. Keys: Space/k, j/l and
  ←/→ (±10 s), ↑ (volume), ↓ (to the controls, where ←/→ move between buttons, for TV remotes), m, f, p,
  c (cycle subtitles), a (cycle audio), z/x (subtitle delay), n (next), Esc/Backspace (close a menu, then the player).
- **Subtitles** are drawn by the player (`parseVtt`), from sidecars (`Film.it.srt`; the language is read from the
  name, and non-UTF-8 files are converted) and from text streams inside the file (`/subs?stream=N`, extracted by
  ffmpeg to WebVTT and cached). Picture subtitles (PGS, VobSub) are listed as not showable. The menu has off, each
  track, **Download subtitles…**, a delay (±0.1 s, kept per show) and a size.
- **Download subtitles** asks the subtitle services (`SubtitleProvider`, `Registrar::subtitle_provider`) with the
  file's OpenSubtitles hash, title, year, season and episode (and the IMDb id when known), in the person's languages;
  results made for this exact file come first. The chosen one is saved next to the video as
  `<name>.<lang>.srt`. Built in: **OpenSubtitles** and **SubDL**, both needing a free key (Sources). No keyless
  subtitle service is reachable today: Podnapisi's API no longer resolves, and Addic7ed has no API.
- **Audio streams** come from ffprobe (`/tracks`: language, title, codec, channels). Choosing another one uses the
  browser's `audioTracks` when it plays the file directly and supports them (Safari); otherwise the stream restarts
  through HLS with that stream mapped (`a=N`, cached per stream), at the same position.
- **Choices are remembered** per person (`p_media_prefs`): subtitle language (or off), audio language, size, volume
  and subtitle languages as defaults, and per show (or film) too. With no choice, forced subtitles in the audio's
  language are shown.
- **Lyrics**: the music player's Lyrics panel shows a `.lrc`/`.txt` next to the song or lyrics in its tags; if there
  are none it asks the lyrics services (`LyricsProvider`; built in: **LRCLIB**, no key) and saves what it finds as
  `<song>.lrc`. Synced lyrics highlight and scroll with the song, and a line can be clicked to jump there.
- **After each scan** (`auto.rs`), lyrics are fetched for songs that have none, and subtitles for videos in the
  languages people here chose in the player, but only ones made for the exact file (hash match). Each item is tried
  at most once a month, up to 200 songs and 10 subtitles per scan. `auto = false` in `.stilla-media.toml` turns it
  off for a library.
- **yt-dlp** downloads also save the source's own subtitles (not automatic captions) as `<name>.<lang>.srt`.
- **yt-dlp sign-in** (Sources → yt-dlp → Sign-in) handles sites that refuse anonymous requests ("Sign in to confirm
  you're not a bot"): upload a Netscape `cookies.txt` exported from a browser logged in to the site, or name a browser
  installed on the server (`firefox`, `chrome`, `chrome:Default`). The options are kept for the workspace, the cookies
  file stays on the server, and every yt-dlp use (downloads, YouTube metadata) picks them up. An uploaded file wins
  over a browser.

## Built (M4, fourth stage): media collections

- **Collections** (`collections.rs`, `p_media_collections` + `p_media_collection_items`) are hand-picked sets of items.
  A **playlist** takes songs, clips or episodes from its own media gallery, in order; a **collection** takes films and
  shows; an **album** takes photos and videos. The server refuses an item of the wrong kind or a playlist item from a
  different gallery.
- Items are **references** (library path + item id, which is a hash of the file's place in the library), never
  copies: one item can be in many collections, and a file that leaves its library drops out ("N items are not shown").
  Items in folders the viewer may not read are left out as well.
- A collection belongs to whoever made it. It is **shared** with the workspace by default, or kept to its owner
  ("Only you"). The owner and workspace admins rename, share, reorder and delete it. Deleting it leaves the files
  alone.
- In the media UI, **Add to playlist / Add to collection** sits on an album (its tracks), a film, a show, an episode
  or a clip page, and on each song of an album; right-clicking a tile does the same. The drawer only shows playlists
  from that gallery and ticks collections that already hold the items.
- Each library's home has its own row of playlists or collections, and a **Playlists / Collections** category tile
  scoped to that gallery with "New". A collection
  opens full page: a cover mosaic of its first four covers, Play, Shuffle, Shared/Only you, Delete. A playlist is a
  list that reorders by dragging or Alt+↑/↓ (saved as one statement); a collection is a poster wall, sorted as added,
  A–Z or by year. A playlist's items stay in its gallery, with their own progress and lyrics.
- Covered by the playlist step in `web/e2e/media.mjs`: gallery scoped music and clip playlists, rejected cross-gallery
  items, playback, reorder and shuffle.

## Built (M4.5, first stage): Photos, the database index, favourites

- **Photos** is a fifth kind (`kind = "photos"`; the folder menu offers it). The scanner (`scan_photos`) takes every
  picture and video under the folder. A picture's EXIF (`photos.rs`, kamadak-exif: JPEG, TIFF-based RAW, HEIF, PNG,
  WebP) gives when it was taken, where (GPS), the camera and lens, exposure, aperture, ISO, focal length, size and
  orientation, cached with the probe so rescans only read new or changed files. Pictures without a date use the
  file's time. A RAW next to a JPEG or HEIC of the same name shows once, as the JPEG.
- **Previews**: browsers show JPEG, PNG, WebP and GIF themselves (tiles through `/api/fs/thumb`, the lightbox the
  original). HEIC, HEIF and AVIF are turned into JPEG by ffmpeg (`embedded:`, the whole picture, not a phone's first
  tile); camera RAW files show the biggest JPEG they carry inside (`raw:`, every RAW format has one), scaled for
  tiles. `&full=1` asks for a large one (2560 px) for the lightbox.
- **Timeline**: newest first, grouped by day, month or year, in rows that keep each picture's shape. A scrubber on the
  right marks the years; dragging it jumps to the month under the pointer. Sections render lazily
  (`content-visibility`), so a big camera roll stays quick.
- **Selection**: a tick on hover, Ctrl/⌘-click, Shift-click for a range, a whole day from its heading; then Add to
  album, Favourite, or (in an album) Take out. Esc clears it.
- **Lightbox**: ←/→ and swipes, zoom by wheel, pinch, double-click or +/−, drag to pan; `i` shows the details (taken,
  camera, lens and exposure, file and megapixels, place with a link to OpenStreetMap, download the original); `f`
  favourites; Space or the button starts a slideshow (5 s a picture, the next one preloaded). Videos play in our own
  player.
- **Albums**: each folder is an album, and hand-made albums are media collections of kind `album` (fourth stage), made
  from a selection or the lightbox.
- **Places**: pictures with a GPS position on a map (Leaflet), nearby ones gathered into one pin with a count; a pin
  opens them in the lightbox. Map pictures come from OpenStreetMap's tile server unless the person sets another
  (`map_tiles` in their player choices, "Map tiles"); the page says which server sees the areas looked at.
- **Favourites** are per person (`p_media_favourites`), for any item of any kind, and have their own page in Photos.
- **The database index** (`index.rs`, `p_media_items`): after each scan the library's items, with what was matched
  online applied, are written to the database (the JSON index stays what one library's page reads). `GET /search?q=`
  finds items across every library the person may read, by title, artist, genre, camera or date (`2024-07`).
  Turning a folder back into a plain folder removes its rows.
- Covered by the Photos step in `web/e2e/media.mjs`: pictures with EXIF written by the test (`web/e2e/exif.mjs`), a
  HEIC and a RAW, a clip; the timeline, the lightbox's details and zoom, a favourite, an album from a selection, a
  folder album, the map, the years view and a search by camera.

## Built (M4.5, second stage): people, and what a photo shows

- **People** groups pictures by the face in them. After a photos scan the server runs `python/faces.py` (embedded in
  the plugin) with InsightFace's `buffalo_l` ArcFace model: every face gets an embedding, faces are clustered by cosine
  similarity, and each cluster is a person (`p_media_people`) with one row per face (`p_media_faces`, plus the box of
  the face as fractions of the picture). A cluster's centroid is stored, so a rescan recognises the people it already
  had and keeps their names; a rescan that finds nothing leaves the last grouping alone. The model is optional: with no
  `insightface` the scan still works, it just groups nothing.
- **People** (the Photos category) is two screens. **People** browses the groups as round portraits with a count; opening
  one shows its photos, rename, merge into another person, take a photo out, delete the person. A person's picture is one
  of their detected faces: the biggest one is picked automatically the first time the group is shown, and **Change
  avatar** opens a grid of every face found for them to pick another. **Tag & fix** walks the
  unnamed groups one at a time: the photo is shown with the face in question outlined (the rest dimmed) and the question
  "Who is this?"; pick a name that already exists (that merges the group), type a new one, skip, or forget the group.
  Photos that still have no named face are listed under **Photos without a face tag** with a picker per photo.
- **In the lightbox**, the details panel lists who is in the picture (each one opens their group) and the tags the model
  saw, each of which searches the library for that word.
- **AI tags**: a local vision model (Florence-2, Microsoft) runs on the server and, per photo, writes 8–15 lowercase
  tags and one sentence; they go to `p_media_photo_tags` with a `tsvector` filled on write and a GIN index, and
  `GET /tags/search?path=&q=` answers with `websearch_to_tsquery`, best match first. The Photos toolbar searches them
  ("Search what's in the photos…", plus a tag cloud of the most used words). Nothing is tagged until the model is
  available: it is downloaded on first use from HuggingFace and cached (base ~0.5 GB, large ~1.5 GB). The large model
  is used when a GPU is present, the base (small) one otherwise; the choice (and enabling) is per workspace under
  People → **Photo tagging**, which also shows GPU status and a download button with progress. Tagging runs in the
  background after a scan, up to 250 photos a run, and "Retag everything" clears and starts again. No cloud account
  or API key is needed.

## Manual metadata and artwork

Use **Edit metadata** on a media item or collection to override detected fields and replace its artwork. The editor accepts image uploads, drag and drop, and pasted images.

- A file such as `Film.mkv` stores overrides in `Film.mkv.metadata.json` and uploaded artwork in `Film.mkv.icon.webp` beside the original. The original extension is part of the sidecar name, so files with the same stem have independent overrides.
- TV shows use `.show-<id>.metadata.json` and `.show-<id>.icon.webp` in the show folder. For a show with loose episode files, these files live at the TV library root.
- Music albums use `.album-<id>.metadata.json` and `.album-<id>.icon.webp` in the album directory. A photo folder uses `.album.metadata.json` and `.album.icon.webp` inside the folder.
- Workspace collections can reference multiple directories. Their presentation lives under `media-collections/<workspace ID>/<collection ID>/` in the server data directory, in `metadata.json` and `cover.icon.webp`. The collection's visibility rules also apply to its artwork.

Item JSON files contain only manual overrides. They take precedence over file tags and online matches. You can place a PNG, JPEG, GIF, or WebP icon alongside an item using the corresponding `.icon.<ext>` suffix. A WebP icon takes precedence when several formats exist. In Photos, the icon is used for the gallery thumbnail, and the viewer opens the original photo.

Use **Reorder tracks** in a music album to set its playback order. The album sidecar stores the track IDs in `track_order`. Newly added tracks follow the saved order in their detected order. **Use detected order** removes the override when saved.
