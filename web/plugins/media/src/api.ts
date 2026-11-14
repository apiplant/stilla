// Mirrors crates/plugins/media/src/scan.rs, and the URLs the media UI uses.

import type { Sdk } from "@stilla/sdk";

export interface Tech {
  container: string;
  vcodec?: string;
  acodec?: string;
  width?: number;
  height?: number;
  hdr: boolean;
  channels?: number;
  size: number;
}

export interface Photo {
  description?: string;
  tags?: string[];
  taken?: string;
  gps?: [number, number];
  width?: number;
  height?: number;
  camera?: string;
  lens?: string;
  exposure?: string;
  aperture?: string;
  iso?: number;
  focal?: string;
  orientation?: number;
  software?: string;
  artist?: string;
  copyright?: string;
  program?: string;
  metering?: string;
  white_balance?: string;
  flash?: string;
}

export interface Item {
  id: string;
  kind: "movie" | "show" | "season" | "episode" | "artist" | "album" | "track" | "video" | "photo" | "game" | "system" | "ebook";
  title: string;
  sort: string;
  year?: number;
  parent?: string;
  number?: number;
  disc?: number;
  file?: string;
  poster?: string;
  source_art?: string;
  backdrop?: string;
  overview?: string;
  genres?: string[];
  artist?: string;
  duration?: number;
  added: number;
  date?: string;
  tech?: Tech;
  subtitles?: string[];
  count?: number;
  track_order?: string[];
  people?: string[];
  rating?: number;
  /** `provider:id` of the database entry it is matched to. */
  ids?: Record<string, string>;
  matched?: string;
  link?: string;
  /** In a collection: the library it comes from, its title, and a track's album. */
  library?: string;
  library_title?: string;
  album?: string;
  photo?: Photo;
}

export interface Library {
  kind: "movies" | "tv" | "music" | "videos" | "photos" | "games" | "ebooks";
  title: string;
  path: string;
  scanned_at: number;
  items: Item[];
  folder_albums?: Record<string, Item>;
}

export interface Progress {
  item: string;
  position: number;
  duration: number | null;
  watched: boolean;
  play_count: number;
  updated: number;
}

/** The last active playback session for one media directory. */
export interface PlayerState {
  kind: "video" | "music";
  library: string;
  ids: string[];
  current: string;
  time: number;
  playing: boolean;
  /** Queue snapshot lets the player reopen before the library index loads. */
  queue?: Item[];
}

const PLAYER_STATE_KEY = "stilla.media.player";
const queueSignatures = new Map<string, string>();

function playerStateKey(library: string) {
  // File viewers have no library path; keep their state apart from galleries.
  return library ? `${PLAYER_STATE_KEY}:${encodeURIComponent(library)}` : `${PLAYER_STATE_KEY}:file`;
}

function playerQueueKey(library: string) {
  return `${playerStateKey(library)}:queue`;
}

export type MusicRepeatMode = "off" | "all" | "one";

export function readMusicRepeat(library: string): MusicRepeatMode {
  try {
    const saved = localStorage.getItem(`${playerStateKey(library)}:repeat`);
    // Older player versions stored a boolean: true meant repeat the queue.
    if (saved === "true") return "all";
    if (saved === "all" || saved === "one") return saved;
    return "off";
  } catch {
    return "off";
  }
}

export function writeMusicRepeat(library: string, repeat: MusicRepeatMode) {
  try {
    localStorage.setItem(`${playerStateKey(library)}:repeat`, repeat);
  } catch {
    // Repeat still works in this player when storage is unavailable.
  }
}

/** Read a validated playback session, migrating the old single-key value. */
export function readPlayerState(library: string): PlayerState | undefined {
  try {
    const key = playerStateKey(library);
    let raw = localStorage.getItem(key);
    let legacy = false;
    if (!raw && library) {
      raw = localStorage.getItem(PLAYER_STATE_KEY);
      legacy = !!raw;
    }
    if (!raw) return undefined;
    const value = JSON.parse(raw) as Partial<PlayerState>;
    if (
      (value.kind !== "video" && value.kind !== "music") ||
      value.library !== library ||
      !Array.isArray(value.ids) ||
      !value.ids.length ||
      value.ids.some((id) => typeof id !== "string") ||
      typeof value.current !== "string" ||
      !value.ids.includes(value.current) ||
      typeof value.time !== "number" ||
      !Number.isFinite(value.time) ||
      value.time < 0
    ) return undefined;
    const state: PlayerState = {
      kind: value.kind,
      library,
      ids: value.ids,
      current: value.current,
      time: value.time,
      // Older saved sessions were always resumed automatically.
      playing: typeof value.playing === "boolean" ? value.playing : true,
    };
    try {
      const savedQueue = localStorage.getItem(playerQueueKey(library));
      if (savedQueue) {
        const q = JSON.parse(savedQueue) as { kind?: string; library?: string; ids?: unknown; items?: unknown };
        if (
          q.kind === state.kind &&
          q.library === library &&
          Array.isArray(q.ids) &&
          JSON.stringify(q.ids) === JSON.stringify(state.ids) &&
          Array.isArray(q.items) &&
          q.items.every((it) => !!it && typeof it === "object" && typeof (it as Item).id === "string" && state.ids.includes((it as Item).id))
        ) state.queue = q.items as Item[];
      }
    } catch {
      // A bad queue snapshot should not prevent restoring the session itself.
    }
    if (legacy) {
      writePlayerState(state);
      localStorage.removeItem(PLAYER_STATE_KEY);
    }
    return state;
  } catch {
    return undefined;
  }
}

export function writePlayerState(state: PlayerState, queue?: Item[]) {
  try {
    const { queue: _queue, ...session } = state;
    localStorage.setItem(playerStateKey(state.library), JSON.stringify({ ...session, time: Math.max(0, state.time) }));
  } catch {
    // Storage can be disabled or full; playback still works without it.
  }
  const items = queue ?? state.queue;
  if (!items) return;
  const key = playerQueueKey(state.library);
  const signature = JSON.stringify(items.map((it) => it.id));
  if (queueSignatures.get(key) === signature) return;
  try {
    const snapshot = items.map((it) => ({
      id: it.id,
      kind: it.kind,
      title: it.title,
      sort: it.sort,
      year: it.year,
      parent: it.parent,
      number: it.number,
      disc: it.disc,
      file: it.file,
      poster: it.poster,
      artist: it.artist,
      duration: it.duration,
      added: it.added,
      date: it.date,
      tech: it.tech,
      library: it.library,
      library_title: it.library_title,
      album: it.album,
    }));
    localStorage.setItem(key, JSON.stringify({ kind: state.kind, library: state.library, ids: items.map((it) => it.id), items: snapshot }));
    queueSignatures.set(key, signature);
  } catch {
    // The compact session record remains useful if the queue exceeds storage quota.
  }
}

export function clearPlayerState(library: string) {
  try {
    localStorage.removeItem(playerStateKey(library));
    localStorage.removeItem(playerQueueKey(library));
    queueSignatures.delete(playerQueueKey(library));
    // Remove legacy state only when it belongs to this library.
    const raw = localStorage.getItem(PLAYER_STATE_KEY);
    if (raw && (JSON.parse(raw) as Partial<PlayerState>).library === library) localStorage.removeItem(PLAYER_STATE_KEY);
  } catch {
    // Ignore unavailable storage or malformed older state.
  }
}

export interface LibraryResponse {
  status: "none" | "scanning" | "ready";
  kind?: string;
  library?: Library | null;
  progress: Record<string, Progress>;
}

const q = (o: Record<string, string>) => new URLSearchParams(o).toString();

/** An image URL for `poster`/`backdrop`: a workspace image (thumbnailed),
 * an embedded cover, or a frame of a video. */
export function artUrl(sdk: Sdk, src: string | undefined, size = 480): string | undefined {
  if (!src) return undefined;
  const ws = sdk.client.workspace ?? "";
  if (src.startsWith("embedded:") || src.startsWith("frame:") || src.startsWith("remote:") || src.startsWith("raw:") || src.startsWith("icon:") || src.startsWith("collection:")) return `/p/media/art?${q({ src, ws, ...(size >= 1000 ? { full: "1" } : {}) })}`;
  if (size >= 1000) return sdk.client.rawUrl(src);
  return `/api/fs/thumb?${q({ path: src, size: String(size), ws })}`;
}

export const hlsUrl = (sdk: Sdk, path: string) => `/p/media/hls/index.m3u8?${q({ path, ws: sdk.client.workspace ?? "" })}`;
export const subsUrl = (sdk: Sdk, path: string) => `/p/media/subs?${q({ path, ws: sdk.client.workspace ?? "" })}`;

/** Whether the browser plays a file as it is (else it is transcoded). */
export function playsDirectly(item: Pick<Item, "file" | "tech">): boolean {
  const ext = (item.file ?? "").split(".").pop()?.toLowerCase() ?? "";
  const t = item.tech;
  const v = t?.vcodec;
  const a = t?.acodec;
  const audioOk = !a || ["aac", "mp3", "opus", "vorbis", "flac"].includes(a);
  if (!v || item.file?.match(/\.(mp3|flac|m4a|aac|ogg|oga|opus|wav)$/i)) {
    // Audio: by what the browser says about the container.
    const probe = document.createElement("audio");
    const mime = { mp3: "audio/mpeg", flac: "audio/flac", m4a: "audio/mp4", aac: "audio/aac", ogg: "audio/ogg", oga: "audio/ogg", opus: "audio/ogg", wav: "audio/wav" }[ext];
    return !!mime && probe.canPlayType(mime) !== "" && audioOk;
  }
  const video = document.createElement("video");
  if (["mp4", "m4v", "mov"].includes(ext)) return (v === "h264" || v === "av1" || (v === "hevc" && video.canPlayType('video/mp4; codecs="hvc1"') !== "")) && audioOk;
  if (ext === "webm") return ["vp8", "vp9", "av1"].includes(v) && audioOk;
  if (ext === "ogv") return v === "theora";
  return false;
}

export function formatDuration(s?: number | null): string {
  if (!s || !isFinite(s)) return "";
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = Math.floor(s % 60);
  if (h) return `${h}:${String(m).padStart(2, "0")}:${String(sec).padStart(2, "0")}`;
  return `${m}:${String(sec).padStart(2, "0")}`;
}

export function runtime(s?: number | null): string {
  if (!s) return "";
  const m = Math.round(s / 60);
  if (m < 1) return `${Math.round(s)} s`;
  return m >= 60 ? `${Math.floor(m / 60)} h ${m % 60} min` : `${m} min`;
}

export function techLabel(t?: Tech): string[] {
  if (!t) return [];
  const out: string[] = [];
  if (t.height) out.push(t.height >= 2000 ? "4K" : t.height >= 1000 ? "1080p" : t.height >= 700 ? "720p" : `${t.height}p`);
  if (t.hdr) out.push("HDR");
  if (t.vcodec) out.push(t.vcodec.toUpperCase());
  if (t.acodec) out.push(`${t.acodec.toUpperCase()}${t.channels ? ` ${t.channels === 6 ? "5.1" : t.channels === 8 ? "7.1" : t.channels === 2 ? "2.0" : t.channels === 1 ? "mono" : t.channels}` : ""}`);
  return out;
}

export async function saveProgress(sdk: Sdk, library: string, item: string, position: number, duration?: number, watched?: boolean) {
  const res = await sdk.fetch("/p/media/progress", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ path: library, item, position, duration, watched }),
  });
  return res.ok ? ((await res.json()) as { watched: boolean; position: number }) : undefined;
}

// --- player: tracks, subtitles, lyrics, choices ------------------------------

export interface AudioStream {
  index: number;
  lang?: string | null;
  title?: string | null;
  codec: string;
  channels?: number | null;
  default: boolean;
}
export interface SubStream {
  index: number;
  lang?: string | null;
  title?: string | null;
  codec: string;
  text: boolean;
  forced: boolean;
  default: boolean;
}
export interface Sidecar {
  path: string;
  name: string;
  lang?: string | null;
}
export interface Tracks {
  audio: AudioStream[];
  subtitles: SubStream[];
  sidecars: Sidecar[];
}

const ws = (sdk: Sdk) => sdk.client.workspace ?? "";

export async function getTracks(sdk: Sdk, path: string): Promise<Tracks> {
  const res = await sdk.fetch(`/p/media/tracks?${q({ path, ws: ws(sdk) })}`);
  return res.ok ? ((await res.json()) as Tracks) : { audio: [], subtitles: [], sidecars: [] };
}

export const hlsAudioUrl = (sdk: Sdk, path: string, audio: number) =>
  `/p/media/hls/index.m3u8?${q({ path, ws: ws(sdk), a: String(audio) })}`;
export const embeddedSubsUrl = (sdk: Sdk, path: string, stream: number) =>
  `/p/media/subs?${q({ path, ws: ws(sdk), stream: String(stream) })}`;

export interface SubCandidate {
  provider: string;
  id: string;
  language: string;
  name: string;
  downloads?: number | null;
  hash_match: boolean;
  hearing_impaired: boolean;
  score: number;
}
export interface SubSearch {
  candidates: SubCandidate[];
  errors: { provider: string; error: string }[];
  unconfigured: { id: string; name: string }[];
}

/** What subtitles are for: a film, an episode of a show, or a clip. */
export interface SubContext {
  kind: "movie" | "episode" | "video";
  title: string;
  year?: number;
  season?: number;
  episode?: number;
  imdb?: string;
  /** `<library>#<item>` the choices are remembered under (the show, or the film). */
  scope: string;
}

export async function searchSubs(sdk: Sdk, path: string, c: SubContext, langs: string[]): Promise<SubSearch> {
  const o: Record<string, string> = { path, ws: ws(sdk), kind: c.kind, title: c.title, lang: langs.join(",") };
  if (c.year) o.year = String(c.year);
  if (c.season != null) o.season = String(c.season);
  if (c.episode != null) o.episode = String(c.episode);
  if (c.imdb) o.imdb = c.imdb;
  const res = await sdk.fetch(`/p/media/subs/search?${q(o)}`);
  if (!res.ok) throw new Error(await res.text());
  return (await res.json()) as SubSearch;
}

export async function fetchSub(sdk: Sdk, path: string, c: SubCandidate): Promise<Sidecar> {
  const res = await sdk.fetch("/p/media/subs/fetch", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ path, provider: c.provider, id: c.id, language: c.language }),
  });
  if (!res.ok) throw new Error((await res.text()) || `HTTP ${res.status}`);
  const r = (await res.json()) as { path: string; name: string };
  return { path: r.path, name: r.name, lang: c.language };
}

export interface LyricsResult {
  text: string | null;
  synced?: boolean;
  source?: string;
  instrumental?: boolean;
  errors?: { provider: string; error: string }[];
}

export async function getLyrics(sdk: Sdk, t: Item, album: string | undefined, fetchMissing: boolean): Promise<LyricsResult> {
  const o: Record<string, string> = { path: t.file!, ws: ws(sdk), artist: t.artist ?? "", title: t.title, album: album ?? "" };
  if (t.duration) o.duration = String(Math.round(t.duration));
  if (fetchMissing) o.fetch = "1";
  const res = await sdk.fetch(`/p/media/lyrics?${q(o)}`);
  if (!res.ok) throw new Error((await res.text()) || `HTTP ${res.status}`);
  return (await res.json()) as LyricsResult;
}

/** Player choices. Stored per person: their defaults, and per show. */
export interface Prefs {
  /** Subtitle language, or "off". */
  subLang?: string;
  audioLang?: string;
  subSize?: number;
  subDelay?: number;
  /** Languages to look for subtitles in, most wanted first. */
  subLangs?: string[];
  volume?: number;
}

export async function getPrefs(sdk: Sdk, scope: string): Promise<{ default: Prefs; scope: Prefs }> {
  const res = await sdk.fetch(`/p/media/prefs?${q({ scope, ws: ws(sdk) })}`);
  return res.ok ? await res.json() : { default: {}, scope: {} };
}

export function savePrefs(sdk: Sdk, scope: string, prefs: Partial<Record<keyof Prefs, unknown>>) {
  return sdk.fetch("/p/media/prefs", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ scope, prefs }),
  }).catch(() => undefined);
}

// --- cues -----------------------------------------------------------------

export interface Cue {
  start: number;
  end: number;
  text: string;
}

function stamp(s: string): number {
  const p = s.trim().replace(",", ".").split(":").map(Number);
  return p.reduce((acc, n) => acc * 60 + n, 0);
}

/** WebVTT (or SRT) to cues; markup other than italics is dropped. */
export function parseVtt(text: string): Cue[] {
  const out: Cue[] = [];
  for (const block of text.replace(/\r/g, "").split(/\n\n+/)) {
    const lines = block.split("\n");
    const i = lines.findIndex((l) => l.includes("-->"));
    if (i < 0) continue;
    const [a, b] = lines[i]!.split("-->");
    const start = stamp(a!);
    const end = stamp(b!.trim().split(/\s+/)[0]!);
    const body = lines
      .slice(i + 1)
      .join("\n")
      .replace(/\{\\[^}]*\}/g, "")
      .replace(/<(?!\/?i>)[^>]+>/g, "")
      .trim();
    if (body && isFinite(start) && isFinite(end)) out.push({ start, end, text: body });
  }
  return out.sort((x, y) => x.start - y.start);
}

export interface LyricLine {
  at: number;
  text: string;
}

/** LRC (`[mm:ss.xx] words`, several stamps per line allowed) to lines. */
export function parseLrc(text: string): LyricLine[] {
  const out: LyricLine[] = [];
  let offset = 0;
  for (const raw of text.split(/\r?\n/)) {
    const off = raw.match(/^\[offset:\s*([+-]?\d+)\]/i);
    if (off) offset = Number(off[1]) / 1000;
    const stamps = [...raw.matchAll(/\[(\d+):(\d+(?:[.:]\d+)?)\]/g)];
    if (!stamps.length) continue;
    const words = raw.replace(/\[[^\]]*\]/g, "").replace(/<\d+:\d+(?:\.\d+)?>/g, "").trim();
    for (const m of stamps) out.push({ at: Number(m[1]) * 60 + Number(m[2]!.replace(":", ".")) - offset, text: words });
  }
  return out.sort((a, b) => a.at - b.at);
}

export function languageName(code?: string | null): string {
  if (!code) return "Unknown";
  try {
    return new Intl.DisplayNames([navigator.language || "en"], { type: "language" }).of(code) ?? code;
  } catch {
    return code;
  }
}

export function channelsLabel(n?: number | null): string {
  if (!n) return "";
  return n === 6 ? "5.1" : n === 8 ? "7.1" : n === 2 ? "Stereo" : n === 1 ? "Mono" : `${n} ch`;
}
