// Players (doc 06, doc 19 "Own player UI"): a full-window video player and
// a music mini-player, both with our own controls — never the browser's.
//
// Video: direct play when the browser can, HLS (hls.js) when not or when
// another audio stream is chosen; subtitles drawn by us from sidecar files
// or streams inside the file, with a delay and size; an audio menu with
// every stream; subtitles found and downloaded from the player. Choices are
// remembered per person and per show. Music: synced lyrics scroll with the
// song. Both resume, report progress, and go on to the next item.

import { For, Show, createMemo, createSignal, onCleanup } from "solid-js";
import Hls from "hls.js";
import type { Sdk } from "@stilla/sdk";
import { Icon, type IconName } from "./Icon";
import { DownloadLink } from "./Download";
import {
  artUrl,
  channelsLabel,
  clearPlayerState,
  embeddedSubsUrl,
  fetchSub,
  formatDuration,
  getLyrics,
  getPrefs,
  getTracks,
  hlsAudioUrl,
  languageName,
  parseLrc,
  parseVtt,
  playsDirectly,
  readMusicRepeat,
  savePrefs,
  saveProgress,
  searchSubs,
  subsUrl,
  techLabel,
  writeMusicRepeat,
  writePlayerState,
  type Cue,
  type Item,
  type LyricLine,
  type MusicRepeatMode,
  type Prefs,
  type SubCandidate,
  type SubContext,
  type Tracks,
} from "./api";

// --- sources -----------------------------------------------------------------

interface Source {
  /** Audio stream index inside the file. */
  audio: number;
  /** Force HLS (another audio stream, or direct play failed). */
  hls: boolean;
}

/** Attach a file to a media element; returns a cleanup. Direct play falls
 * back to HLS by itself when the browser cannot decode the file. `at` is
 * where playback resumes, so HLS buffers from that segment rather than
 * making the server transcode the start first. */
function attach(el: HTMLMediaElement, sdk: Sdk, item: Item, at: number, src: Source, onError: (msg: string) => void, onFallback: () => void): () => void {
  const direct = !src.hls && (item.tech ? playsDirectly(item) : true);
  if (direct) {
    const fail = () => {
      if (el.error && el.error.code !== MediaError.MEDIA_ERR_ABORTED) onFallback();
    };
    el.addEventListener("error", fail);
    el.src = sdk.client.rawUrl(item.file!);
    return () => {
      el.removeEventListener("error", fail);
      el.removeAttribute("src");
      el.load();
    };
  }
  const url = hlsAudioUrl(sdk, item.file!, src.audio);
  if (Hls.isSupported()) {
    const hls = new Hls({ maxBufferLength: 30, startPosition: at > 0 ? at : -1 });
    hls.on(Hls.Events.ERROR, (_e, data) => {
      if (data.fatal) onError(`Playback failed (${data.details})`);
    });
    hls.loadSource(url);
    hls.attachMedia(el);
    return () => hls.destroy();
  }
  // Safari plays HLS itself.
  el.src = url;
  return () => {
    el.removeAttribute("src");
    el.load();
  };
}

/** Whether the element plays the file itself (not through HLS). */
const isDirect = (el: HTMLMediaElement) => !!el.currentSrc && !el.currentSrc.startsWith("blob:") && !el.currentSrc.includes("/hls/");

// --- shared controls ------------------------------------------------------

/** The seek bar: played, buffered, hover time; drag or click. */
export function Seek(p: { time: number; duration: number; buffered: number; onSeek: (t: number) => void; compact?: boolean }) {
  const [hover, setHover] = createSignal<{ x: number; t: number }>();
  const [drag, setDrag] = createSignal<number>();
  let bar!: HTMLDivElement;
  const at = (e: PointerEvent) => {
    const r = bar.getBoundingClientRect();
    const f = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
    return { x: f * r.width, t: f * (p.duration || 0) };
  };
  const pct = (t: number) => (p.duration ? `${Math.min(100, (t / p.duration) * 100)}%` : "0%");
  const shown = () => drag() ?? p.time;
  return (
    <div
      class={["mp-seek", { compact: p.compact }]}
      ref={(e) => (bar = e)}
      role="slider"
      aria-label="Position"
      aria-valuemin={0}
      aria-valuemax={Math.round(p.duration || 0)}
      aria-valuenow={Math.round(shown())}
      aria-valuetext={`${formatDuration(shown()) || "0:00"} of ${formatDuration(p.duration)}`}
      tabindex="-1"
      onPointerMove={(e) => {
        const a = at(e);
        setHover(a);
        if (drag() !== undefined) setDrag(a.t);
      }}
      onPointerLeave={() => setHover(undefined)}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        setDrag(at(e).t);
      }}
      onPointerUp={(e) => {
        const t = at(e).t;
        setDrag(undefined);
        p.onSeek(t);
      }}
    >
      <div class="mp-seek-track">
        <div class="mp-seek-buffered" style={{ width: pct(p.buffered) }} />
        <div class="mp-seek-played" style={{ width: pct(shown()) }} />
        <div class="mp-seek-thumb" style={{ left: pct(shown()) }} />
      </div>
      <Show when={hover()}>
        {(h) => (
          <div class="mp-seek-tip" style={{ left: `${h().x}px` }}>
            {formatDuration(h().t) || "0:00"}
          </div>
        )}
      </Show>
    </div>
  );
}

function IconButton(p: { icon: IconName; label: string; onClick: () => void; on?: boolean; size?: number; disabled?: boolean; class?: string }) {
  return (
    <button type="button" class={["mp-btn", p.class, { on: p.on }]} title={p.label} aria-label={p.label} aria-pressed={p.on === undefined ? undefined : p.on ? "true" : "false"} disabled={p.disabled} onClick={p.onClick}>
      <Icon name={p.icon} size={p.size ?? 22} />
    </button>
  );
}

function bufferedEnd(el: HTMLMediaElement): number {
  const b = el.buffered;
  for (let i = 0; i < b.length; i++) if (b.start(i) <= el.currentTime + 0.5 && b.end(i) >= el.currentTime) return b.end(i);
  return el.currentTime;
}

const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2];

/** A line of subtitles, with italics kept (everything else is plain text). */
function CueText(p: { text: string }) {
  const parts = () => p.text.split(/(<\/?i>)/);
  return (
    <span class="mp-cue">
      {(() => {
        let italic = false;
        return parts().map((s) => {
          if (s === "<i>") return ((italic = true), null);
          if (s === "</i>") return ((italic = false), null);
          return italic ? <i>{s}</i> : s;
        });
      })()}
    </span>
  );
}

// --- the video player ---------------------------------------------------------

type SubChoice = { kind: "off" } | { kind: "file"; path: string; lang?: string | null } | { kind: "embedded"; index: number; lang?: string | null };

export function VideoPlayer(p: {
  sdk: Sdk;
  library: string;
  queue: Item[];
  start: number;
  resume?: (item: Item) => number;
  resumePlaying?: (item: Item) => boolean;
  autoPlay?: boolean;
  /** What an item is, to find subtitles for it and remember choices per show. */
  context?: (item: Item) => SubContext;
  onClose: () => void;
  onItemChange?: (item: Item) => void;
  onProgress?: (item: Item, position: number, watched: boolean) => void;
  /** Inside a page (the file viewer) rather than over the library. */
  inline?: boolean;
}) {
  const [index, setIndex] = createSignal(p.start);
  const [error, setError] = createSignal("");
  const [upNext, setUpNext] = createSignal<number>();
  const [loopClip, setLoopClip] = createSignal(false);
  const [playing, setPlaying] = createSignal(false);
  const [time, setTime] = createSignal(0);
  const [duration, setDuration] = createSignal(0);
  const [buffered, setBuffered] = createSignal(0);
  const [volume, setVolume] = createSignal(1);
  const [muted, setMuted] = createSignal(false);
  const [rate, setRate] = createSignal(1);
  const [waiting, setWaiting] = createSignal(false);
  const [idle, setIdle] = createSignal(false);
  const [full, setFull] = createSignal(false);
  const [menu, setMenu] = createSignal<"subs" | "audio" | "speed" | "find">();
  const [tracks, setTracks] = createSignal<Tracks>({ audio: [], subtitles: [], sidecars: [] });
  const [audioIdx, setAudioIdx] = createSignal(0);
  const [sub, setSub] = createSignal<SubChoice>({ kind: "off" });
  const [cues, setCues] = createSignal<Cue[]>([]);
  const [subDelay, setSubDelay] = createSignal(0);
  const [subSize, setSubSize] = createSignal(1);
  const [transcoded, setTranscoded] = createSignal(false);
  const [toast, setToast] = createSignal("");
  const item = () => p.queue[index()]!;
  let video!: HTMLVideoElement;
  let host!: HTMLDivElement;
  let detach = () => {};
  let timer: ReturnType<typeof setInterval> | undefined;
  let countdown: ReturnType<typeof setTimeout> | undefined;
  let idleTimer: ReturnType<typeof setTimeout> | undefined;
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let source: Source = { audio: 0, hls: false };
  let current = p.start;
  let lastSaved = 0;
  let carriedVolume: number | undefined;
  let mediaReady = false;
  let intendedPlaying = p.autoPlay ?? true;
  let lastSubtitle: SubChoice | undefined;
  let disposed = false;
  let leavingPage = false;
  let mediaToken = 0;
  let loadToken = 0;

  const saveSession = (isPlaying = intendedPlaying) => {
    if (!mediaReady || !video || !Number.isFinite(video.currentTime)) return;
    const it = p.queue[current];
    if (!it) return;
    writePlayerState({
      kind: "video",
      library: p.library,
      ids: p.queue.map((item) => item.id),
      current: it.id,
      time: video.currentTime,
      playing: isPlaying,
    }, p.queue);
  };

  const ctx = (it: Item): SubContext =>
    p.context?.(it) ?? { kind: it.kind === "episode" ? "episode" : it.kind === "movie" ? "movie" : "video", title: it.title, year: it.year, scope: `${it.library ?? p.library}#${it.id}` };
  let prefs: Prefs = {};
  let preferenceWrites = Promise.resolve();
  const persistPrefs = (scopes: string[], patch: Partial<Record<keyof Prefs, unknown>>) => {
    const sdk = p.sdk;
    preferenceWrites = preferenceWrites.then(async () => {
      await Promise.all(scopes.map((scope) => savePrefs(sdk, scope, patch)));
    });
  };
  const remember = (patch: Partial<Record<keyof Prefs, unknown>>) => {
    Object.assign(prefs, patch);
    const scope = ctx(item()).scope;
    persistPrefs(scope ? [scope, ""] : [""], patch);
  };
  const say = (msg: string) => {
    setToast(msg);
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => setToast(""), 1800);
  };

  const report = (watched?: boolean) => {
    if (disposed || !mediaReady) return;
    const it = p.queue[current]!;
    const library = it.library ?? p.library;
    if (!video || !isFinite(video.duration) || !library) return;
    void saveProgress(p.sdk, library, it.id, video.currentTime, video.duration, watched).then((r) => r && p.onProgress?.(it, r.position, r.watched));
  };

  /** (Re)attach the current item with `source`, at `at` seconds. */
  const play = (at: number, autoplay = true) => {
    const token = ++mediaToken;
    mediaReady = false;
    detach();
    setError("");
    const it = p.queue[current]!;
    detach = attach(video, p.sdk, it, at, source, setError, () => {
      if (token !== mediaToken) return;
      // The browser cannot play the file as it is: transcode.
      source = { ...source, hls: true };
      play(video.currentTime || at, autoplay);
    });
    setTranscoded(source.hls || (it.tech ? !playsDirectly(it) : false));
    const go = () => {
      if (token !== mediaToken) return;
      const ready = () => {
        if (token !== mediaToken) return;
        mediaReady = true;
        intendedPlaying = autoplay;
        lastSaved = video.currentTime;
        setTime(video.currentTime);
        saveSession(autoplay);
        if (autoplay) void video.play().catch(() => {});
      };
      if (at > 0 && at < (video.duration || Infinity) && Math.abs(video.currentTime - at) > 0.25) {
        const seeked = () => ready();
        video.addEventListener("seeked", seeked, { once: true });
        try {
          video.currentTime = at;
        } catch {
          video.removeEventListener("seeked", seeked);
          ready();
          return;
        }
        if (!video.seeking && Math.abs(video.currentTime - at) <= 0.25) {
          video.removeEventListener("seeked", seeked);
          ready();
        }
        return;
      }
      ready();
    };
    video.addEventListener("loadedmetadata", go, { once: true });
  };

  const loadSubs = async (choice: SubChoice) => {
    setSub(choice);
    setCues([]);
    if (choice.kind === "off") return;
    lastSubtitle = choice;
    const url = choice.kind === "file" ? subsUrl(p.sdk, choice.path) : embeddedSubsUrl(p.sdk, item().file!, choice.index);
    const token = loadToken;
    try {
      const res = await p.sdk.fetch(url);
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const list = parseVtt(await res.text());
      if (token === loadToken && sub() === choice) setCues(list);
    } catch {
      if (token === loadToken && sub() === choice) say("These subtitles could not be read");
    }
  };

  /** Pick audio and subtitles for an item from the person's choices. */
  const choose = (t: Tracks, pr: Prefs) => {
    const want = pr.audioLang;
    const a = (want && t.audio.find((s) => s.lang === want)) || t.audio.find((s) => s.default) || t.audio[0];
    const sl = pr.subLang;
    let s: SubChoice = { kind: "off" };
    if (sl && sl !== "off") {
      const file = t.sidecars.find((f) => f.lang === sl);
      const emb = t.subtitles.find((e) => e.text && e.lang === sl && !e.forced) ?? t.subtitles.find((e) => e.text && e.lang === sl);
      if (file) s = { kind: "file", path: file.path, lang: file.lang };
      else if (emb) s = { kind: "embedded", index: emb.index, lang: emb.lang };
    } else if (!sl) {
      // Nothing chosen yet: forced subtitles (foreign dialogue) when the
      // file has them in the audio language.
      const forced = t.subtitles.find((e) => e.text && e.forced && (!a?.lang || e.lang === a.lang));
      if (forced) s = { kind: "embedded", index: forced.index, lang: forced.lang };
    }
    return { audio: a?.index ?? 0, sub: s };
  };

  const load = async (i: number, notify = true) => {
    if (disposed) return;
    mediaToken++;
    mediaReady = false;
    detach();
    clearTimeout(countdown);
    setUpNext(undefined);
    setLoopClip(false);
    lastSubtitle = undefined;
    setSub({ kind: "off" });
    setCues([]);
    setTracks({ audio: [], subtitles: [], sidecars: [] });
    setError("");
    setMenu(undefined);
    setIndex(i);
    current = i;
    const token = ++loadToken;
    const it = p.queue[i]!;
    if (notify) p.onItemChange?.(it);
    const c = ctx(it);
    const sdk = p.sdk;
    const [t, pr] = await Promise.all([
      getTracks(sdk, it.file!),
      preferenceWrites.then(() => getPrefs(sdk, c.scope)).catch(() => ({ default: {} as Prefs, scope: {} as Prefs })),
    ]);
    if (token !== loadToken) return;
    prefs = { ...pr.default, ...pr.scope };
    setTracks(t);
    setSubDelay(pr.scope.subDelay ?? 0);
    setSubSize(prefs.subSize ?? 1);
    const savedVolume = carriedVolume ?? pr.default.volume ?? prefs.volume;
    if (savedVolume != null) video.volume = Math.min(1, Math.max(0, savedVolume));
    carriedVolume = video.volume;
    const pick = choose(t, prefs);
    setAudioIdx(pick.audio);
    const defaultAudio = (t.audio.find((s) => s.default) ?? t.audio[0])?.index ?? 0;
    source = { audio: pick.audio, hls: pick.audio !== defaultAudio };
    play(p.resume?.(it) ?? 0, p.resumePlaying?.(it) ?? p.autoPlay ?? true);
    void loadSubs(pick.sub);
  };

  const switchAudio = (n: number) => {
    setMenu(undefined);
    if (n === audioIdx()) return;
    const s = tracks().audio.find((track) => track.index === n);
    setAudioIdx(n);
    remember({ audioLang: s?.lang ?? null });
    say(`Audio: ${audioLabel(n)}`);
    // The browser switches streams itself where it can (Safari).
    const native = (video as HTMLVideoElement & { audioTracks?: { length: number; [i: number]: { enabled: boolean } } }).audioTracks;
    if (isDirect(video) && native && native.length > n) {
      for (let i = 0; i < native.length; i++) native[i]!.enabled = i === n;
      return;
    }
    const defaultAudio = (tracks().audio.find((x) => x.default) ?? tracks().audio[0])?.index ?? 0;
    source = { audio: n, hls: source.hls || n !== defaultAudio || !isDirect(video) };
    play(video.currentTime, !video.paused);
  };

  const pickSub = (c: SubChoice) => {
    setMenu(undefined);
    void loadSubs(c);
    remember({ subLang: c.kind === "off" ? "off" : (c.lang ?? null) });
    say(c.kind === "off" ? "Subtitles off" : `Subtitles: ${subLabel(c)}`);
  };

  const subtitleChoices = (): SubChoice[] => [
    ...tracks().sidecars.map((f) => ({ kind: "file" as const, path: f.path, lang: f.lang })),
    ...tracks().subtitles.filter((s) => s.text).map((s) => ({ kind: "embedded" as const, index: s.index, lang: s.lang })),
  ];

  const audioLabel = (n: number) => {
    const s = tracks().audio.find((track) => track.index === n);
    if (!s) return "Default";
    return [s.title || languageName(s.lang), s.lang && s.title ? languageName(s.lang) : "", s.codec.toUpperCase(), channelsLabel(s.channels)].filter(Boolean).join(" · ");
  };
  const subLabel = (c: SubChoice) => {
    if (c.kind === "off") return "Off";
    if (c.kind === "file") return `${languageName(c.lang)}${c.lang ? "" : ` (${c.path.split("/").pop()})`}`;
    const s = tracks().subtitles.find((track) => track.index === c.index);
    return `${s?.title || languageName(s?.lang)}${s?.forced ? " (forced)" : ""}`;
  };

  const activeCues = createMemo(() => {
    const t = time() - subDelay();
    return cues().filter((c) => c.start <= t && c.end > t);
  });

  const next = () => {
    if (current < p.queue.length - 1) {
      if (item().kind === "episode" && !video.ended) report();
      void load(current + 1);
    }
    else close();
  };
  const prev = () => {
    if (item().kind !== "episode" && (video.currentTime > 10 || current === 0)) video.currentTime = 0;
    else if (current > 0) {
      report();
      void load(current - 1);
    }
  };
  const toggle = () => (video.paused ? void video.play().catch(() => {}) : video.pause());
  const toggleLoop = () => {
    const enabled = setLoopClip(!loopClip());
    if (enabled && video.ended) {
      clearTimeout(countdown);
      setUpNext(undefined);
      video.currentTime = 0;
      void video.play().catch(() => {});
    }
  };
  const seekBy = (d: number) => {
    video.currentTime = Math.min(video.duration || 0, Math.max(0, video.currentTime + d));
    wake();
  };
  const setVol = (v: number) => {
    video.volume = Math.min(1, Math.max(0, v));
    carriedVolume = video.volume;
    video.muted = false;
    remember({ volume: Math.round(video.volume * 100) / 100 });
  };
  const toggleFull = () => {
    if (document.fullscreenElement) void document.exitFullscreen().catch(() => {});
    else void host.requestFullscreen().catch(() => {});
  };
  const pip = () => {
    if (document.pictureInPictureElement) void document.exitPictureInPicture().catch(() => {});
    else void video.requestPictureInPicture?.().catch(() => say("Picture in picture is not available"));
  };

  const close = () => {
    report();
    detach();
    clearInterval(timer);
    clearTimeout(countdown);
    if (document.fullscreenElement) void document.exitFullscreen().catch(() => {});
    p.onClose();
  };

  /** Controls show on any activity and hide after a few idle seconds while playing. */
  const wake = () => {
    setIdle(false);
    clearTimeout(idleTimer);
    idleTimer = setTimeout(() => {
      if (!video.paused && !menu() && !host.querySelector(".mp-bar:focus-within")) setIdle(true);
    }, 3000);
  };

  const onKey = (e: KeyboardEvent) => {
    if ((e.target instanceof HTMLInputElement && e.target.type !== "range") || e.target instanceof HTMLSelectElement || e.target instanceof HTMLTextAreaElement) return;
    if (p.inline && !host.contains(document.activeElement) && document.activeElement !== document.body) return;
    const inBar = (document.activeElement as HTMLElement | null)?.closest?.(".mp-bar, .mp-menu");
    wake();
    if (e.key === "Escape" || e.key === "Backspace") {
      e.preventDefault();
      e.stopPropagation();
      if (menu()) setMenu(undefined);
      else if (!p.inline) close();
      else if (document.fullscreenElement) void document.exitFullscreen();
      return;
    }
    if (inBar && (e.key === "ArrowUp" || e.key === "ArrowDown") && inBar.classList.contains("mp-menu")) {
      const all = [...inBar.querySelectorAll<HTMLElement>("button")];
      const i = all.indexOf(document.activeElement as HTMLElement);
      all[Math.min(all.length - 1, Math.max(0, i + (e.key === "ArrowDown" ? 1 : -1)))]?.focus();
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    if (menu() && ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(e.key)) {
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    if (inBar && (e.key === "Enter" || e.key === " ")) return;
    switch (e.key) {
      case " ":
      case "k":
        e.preventDefault();
        toggle();
        break;
      case "ArrowRight":
      case "l":
        e.preventDefault();
        if (e.key === "ArrowRight") e.stopPropagation();
        seekBy(e.key === "l" ? 10 : 10);
        break;
      case "ArrowLeft":
      case "j":
        e.preventDefault();
        if (e.key === "ArrowLeft") e.stopPropagation();
        seekBy(-10);
        break;
      case "ArrowUp":
        e.preventDefault();
        e.stopPropagation();
        setVol(video.volume + 0.05);
        say(`Volume ${Math.round(video.volume * 100)}%`);
        break;
      case "ArrowDown":
        e.preventDefault();
        e.stopPropagation();
        setVol(video.volume - 0.05);
        say(`Volume ${Math.round(video.volume * 100)}%`);
        break;
      case "m":
        video.muted = !video.muted;
        break;
      case "f":
        toggleFull();
        break;
      case "p":
        pip();
        break;
      case "c": {
        // Cycle subtitles: off → each track.
        const all: SubChoice[] = [{ kind: "off" }, ...subtitleChoices()];
        const cur = sub();
        const i = all.findIndex((c) => JSON.stringify(c) === JSON.stringify(cur));
        pickSub(all[(i + 1) % all.length]!);
        break;
      }
      case "s": {
        if (e.repeat || e.ctrlKey || e.metaKey || e.altKey) break;
        const choice = sub().kind === "off" ? lastSubtitle ?? subtitleChoices()[0] : { kind: "off" } as const;
        if (choice) pickSub(choice);
        break;
      }
      case "a": {
        if (e.repeat || e.ctrlKey || e.metaKey || e.altKey) break;
        const audio = tracks().audio;
        const current = audio.findIndex((track) => track.index === audioIdx());
        if (audio.length > 1) switchAudio(audio[(current + 1) % audio.length]!.index);
        break;
      }
      case "z":
        setSubDelay(Math.round((subDelay() - 0.1) * 10) / 10);
        say(`Subtitle delay ${subDelay().toFixed(1)} s`);
        break;
      case "x":
        setSubDelay(Math.round((subDelay() + 0.1) * 10) / 10);
        say(`Subtitle delay ${subDelay().toFixed(1)} s`);
        break;
      case "n":
        if (current < p.queue.length - 1) {
          if (item().kind !== "episode") report(true);
          next();
        }
        break;
      default:
        return;
    }
  };
  document.addEventListener("keydown", onKey, true);
  const onFs = () => setFull(document.fullscreenElement === host);
  document.addEventListener("fullscreenchange", onFs);
  const saveNow = () => { leavingPage = true; saveSession(); };
  const onVisibility = () => { if (document.visibilityState === "hidden") saveNow(); else leavingPage = false; };
  const onPageShow = () => { leavingPage = false; };
  window.addEventListener("beforeunload", saveNow);
  window.addEventListener("pagehide", saveNow);
  window.addEventListener("pageshow", onPageShow);
  document.addEventListener("visibilitychange", onVisibility);
  onCleanup(() => {
    disposed = true;
    document.removeEventListener("keydown", onKey, true);
    document.removeEventListener("fullscreenchange", onFs);
    window.removeEventListener("beforeunload", saveNow);
    window.removeEventListener("pagehide", saveNow);
    window.removeEventListener("pageshow", onPageShow);
    document.removeEventListener("visibilitychange", onVisibility);
    clearInterval(timer);
    clearTimeout(countdown);
    clearTimeout(idleTimer);
    clearTimeout(toastTimer);
    leavingPage = true;
    mediaToken++;
    loadToken++;
    mediaReady = false;
    detach();
  });

  const saveDelay = (d: number) => {
    setSubDelay(Math.round(d * 10) / 10);
    persistPrefs([ctx(item()).scope], { subDelay: subDelay() });
  };

  return (
    <div
      class={["md-player", "mp", { idle: idle(), inline: p.inline, "mp-clip": item().kind === "video" }]}
      ref={(e) => (host = e)}
      role="dialog"
      aria-label={`Playing ${item().title}`}
      onPointerMove={wake}
      onPointerDown={wake}
    >
      <video
        class="md-video"
        playsinline
        loop={loopClip()}
        ref={(el) => {
          video = el;
          requestAnimationFrame(() => void load(p.start, false));
          timer = setInterval(() => !video.paused && report(), 5000);
        }}
        onClick={() => (menu() ? setMenu(undefined) : toggle())}
        onDblClick={toggleFull}
        onPlay={() => (intendedPlaying = true, setPlaying(true), saveSession(true), wake())}
        onPause={() => {
          if (!leavingPage && document.visibilityState === "visible") intendedPlaying = false;
          setPlaying(false);
          setIdle(false);
          saveSession();
          report();
        }}
        onTimeUpdate={(e) => {
          const t = e.currentTarget.currentTime;
          setTime(t);
          setBuffered(bufferedEnd(e.currentTarget));
          if (mediaReady && t - lastSaved >= 1) {
            lastSaved = t;
            saveSession();
          }
        }}
        onSeeked={() => { lastSaved = video.currentTime; saveSession(); }}
        onProgress={(e) => setBuffered(bufferedEnd(e.currentTarget))}
        onDurationChange={(e) => {
          if (!disposed) setDuration(isFinite(e.currentTarget.duration) ? e.currentTarget.duration : item().duration ?? 0);
        }}
        onVolumeChange={(e) => (setVolume(e.currentTarget.volume), setMuted(e.currentTarget.muted))}
        onRateChange={(e) => setRate(e.currentTarget.playbackRate)}
        onWaiting={() => setWaiting(true)}
        onPlaying={() => setWaiting(false)}
        onCanPlay={() => setWaiting(false)}
        onEnded={() => {
          if (disposed || !mediaReady) return;
          try {
            clearPlayerState(p.library);
          } catch {}
          report(true);
          if (current < p.queue.length - 1) {
            // "Up next" for a few seconds, then on.
            setUpNext(5);
            const tick = () => {
              const n = (upNext() ?? 0) - 1;
              if (n <= 0) next();
              else {
                setUpNext(n);
                countdown = setTimeout(tick, 1000);
              }
            };
            countdown = setTimeout(tick, 1000);
          }
        }}
      />

      <div class="mp-subs" style={{ "--mp-sub-size": String(subSize()) }} aria-live="off">
        <For each={activeCues()}>{(c) => <CueText text={c.text} />}</For>
      </div>

      <Show when={waiting() && !error()}>
        <div class="mp-spinner" aria-label="Loading" />
      </Show>
      <Show when={!playing() && !waiting() && !error() && !upNext()}>
        <button type="button" class="mp-bigplay" aria-label="Play" onClick={toggle}>
          <Icon name="play" size={44} />
        </button>
      </Show>
      <Show when={toast()}>
        <div class="mp-toast">{toast()}</div>
      </Show>

      <div class="mp-top">
        <Show when={!p.inline}>
          <button type="button" class="md-player-close" onClick={close} title="Back (Esc)">
            <Icon name="back" size={18} /> Back
          </button>
        </Show>
        <div class="md-player-title">
          {item().title}
          <span class="md-muted">
            {" "}
            {techLabel(item().tech).join(" · ")}
            {transcoded() ? " · transcoded" : ""}
          </span>
        </div>
        <span class="mp-grow" />
        <DownloadLink sdk={p.sdk} item={item()} class="mc-icon-btn" compact />
      </div>

      <div class="mp-bar" onFocusIn={wake}>
        <Seek time={time()} duration={duration()} buffered={buffered()} onSeek={(t) => ((video.currentTime = t), wake())} />
        <div class="mp-row">
          <Show when={p.queue.length > 1 || item().kind === "episode"}>
            <IconButton icon="prev" label={item().kind === "episode" ? "Previous episode" : "Previous"} onClick={prev} disabled={item().kind === "episode" && index() === 0} />
          </Show>
          <IconButton icon={playing() ? "pause" : "play"} label={playing() ? "Pause (k)" : "Play (k)"} class="mp-play" size={26} onClick={toggle} />
          <Show when={p.queue.length > 1 || item().kind === "episode"}>
            <IconButton icon="next" label={item().kind === "episode" ? "Next episode" : "Next (n)"} onClick={next} disabled={index() >= p.queue.length - 1} />
          </Show>
          <IconButton icon="back10" label="Back 10 seconds (j)" onClick={() => seekBy(-10)} />
          <IconButton icon="fwd10" label="Forward 10 seconds (l)" onClick={() => seekBy(10)} />
          <div class="mp-volume">
            <IconButton icon={muted() || volume() === 0 ? "mute" : "volume"} label={muted() ? "Unmute (m)" : "Mute (m)"} onClick={() => (video.muted = !video.muted)} />
            <input type="range" min="0" max="1" step="0.05" value={muted() ? 0 : volume()} aria-label="Volume" onInput={(e) => setVol(Number(e.currentTarget.value))} />
          </div>
          <span class="mp-time">
            {formatDuration(time()) || "0:00"} / {formatDuration(duration()) || "0:00"}
          </span>
          <span class="mp-grow" />
          <Show when={item().kind === "video"}>
            <IconButton icon="repeat" label="Loop clip" on={loopClip()} onClick={toggleLoop} />
          </Show>
          <IconButton icon="cc" label="Subtitles (s to toggle)" on={sub().kind !== "off"} onClick={() => setMenu(menu() === "subs" ? undefined : "subs")} />
          <Show when={tracks().audio.length > 1}>
            <IconButton icon="audio" label="Audio (a)" on={menu() === "audio"} onClick={() => setMenu(menu() === "audio" ? undefined : "audio")} />
          </Show>
          <button type="button" class={["mp-btn", "mp-rate", { on: rate() !== 1 }]} title="Speed" aria-label={`Speed ${rate()}×`} onClick={() => setMenu(menu() === "speed" ? undefined : "speed")}>
            {rate()}×
          </button>
          <Show when={"pictureInPictureEnabled" in document && document.pictureInPictureEnabled}>
            <IconButton icon="pip" label="Picture in picture (p)" onClick={pip} />
          </Show>
          <IconButton icon={full() ? "windowed" : "fullscreen"} label={full() ? "Exit full screen (f)" : "Full screen (f)"} onClick={toggleFull} />
        </div>
      </div>

      <Show when={menu() === "subs"}>
        <div class="mp-menu" role="menu" aria-label="Subtitles">
          <h4>Subtitles</h4>
          <MenuItem label="Off" on={sub().kind === "off"} onClick={() => pickSub({ kind: "off" })} />
          <For each={tracks().sidecars}>
            {(f) => <MenuItem label={languageName(f.lang)} detail={f.name} on={sub().kind === "file" && (sub() as { path: string }).path === f.path} onClick={() => pickSub({ kind: "file", path: f.path, lang: f.lang })} />}
          </For>
          <For each={tracks().subtitles}>
            {(s) => (
              <MenuItem
                label={`${s.title || languageName(s.lang)}${s.forced ? " · forced" : ""}`}
                detail={s.text ? `in the file · ${s.codec}` : `picture subtitles (${s.codec}) cannot be shown`}
                disabled={!s.text}
                on={sub().kind === "embedded" && (sub() as { index: number }).index === s.index}
                onClick={() => pickSub({ kind: "embedded", index: s.index, lang: s.lang })}
              />
            )}
          </For>
          <button type="button" class="mp-menu-item mp-menu-action" role="menuitem" onClick={() => setMenu("find")}>
            <Icon name="download" size={18} /> Download subtitles…
          </button>
          <div class="mp-menu-sep" />
          <div class="mp-menu-row">
            <span>Delay</span>
            <IconButton icon="minus" label="Earlier (z)" size={16} onClick={() => saveDelay(subDelay() - 0.1)} />
            <b class="mp-num">{subDelay() > 0 ? "+" : ""}{subDelay().toFixed(1)} s</b>
            <IconButton icon="plus" label="Later (x)" size={16} onClick={() => saveDelay(subDelay() + 0.1)} />
          </div>
          <div class="mp-menu-row">
            <span>Size</span>
            <IconButton icon="minus" label="Smaller" size={16} onClick={() => (setSubSize(Math.max(0.6, +(subSize() - 0.1).toFixed(1))), remember({ subSize: subSize() }))} />
            <b class="mp-num">{Math.round(subSize() * 100)}%</b>
            <IconButton icon="plus" label="Larger" size={16} onClick={() => (setSubSize(Math.min(2.2, +(subSize() + 0.1).toFixed(1))), remember({ subSize: subSize() }))} />
          </div>
        </div>
      </Show>

      <Show when={menu() === "audio"}>
        <div class="mp-menu" role="menu" aria-label="Audio">
          <h4>Audio</h4>
          <For each={tracks().audio}>{(s) => <MenuItem label={s.title || languageName(s.lang)} detail={[s.title ? languageName(s.lang) : "", s.codec.toUpperCase(), channelsLabel(s.channels), s.default ? "default" : ""].filter(Boolean).join(" · ")} on={audioIdx() === s.index} onClick={() => switchAudio(s.index)} />}</For>
        </div>
      </Show>

      <Show when={menu() === "speed"}>
        <div class="mp-menu mp-menu-narrow" role="menu" aria-label="Speed">
          <h4>Speed</h4>
          <For each={SPEEDS}>{(s) => <MenuItem label={s === 1 ? "Normal" : `${s}×`} on={rate() === s} onClick={() => ((video.playbackRate = s), setMenu(undefined))} />}</For>
        </div>
      </Show>

      <Show when={menu() === "find"}>
        <FindSubtitles
          sdk={p.sdk}
          item={item()}
          context={ctx(item())}
          langs={prefs.subLangs ?? defaultLangs()}
          onLangs={(l) => remember({ subLangs: l })}
          onClose={() => setMenu(undefined)}
          onSaved={(f) => {
            setTracks({ ...tracks(), sidecars: [...tracks().sidecars.filter((x) => x.path !== f.path), f] });
            pickSub({ kind: "file", path: f.path, lang: f.lang });
          }}
        />
      </Show>

      <Show when={error()}>
        <div class="md-player-error">{error()}</div>
      </Show>
      <Show when={upNext() !== undefined && p.queue[index() + 1]}>
        {(n) => (
          <div class="md-upnext">
            <div class="md-muted">Up next in {upNext()}</div>
            <b>{n().title}</b>
            <div class="md-row">
              <button type="button" class="md-btn primary" onClick={next}>
                Play now
              </button>
              <button type="button" class="md-btn" onClick={() => (clearTimeout(countdown), setUpNext(undefined))}>
                Cancel
              </button>
            </div>
          </div>
        )}
      </Show>
    </div>
  );
}

function MenuItem(p: { label: string; detail?: string; on?: boolean; disabled?: boolean; onClick: () => void }) {
  return (
    <button type="button" class={["mp-menu-item", { on: p.on }]} role="menuitemradio" aria-checked={p.on ? "true" : "false"} disabled={p.disabled} onClick={p.onClick}>
      <span class="mp-check">{p.on ? <Icon name="check" size={16} /> : null}</span>
      <span class="mp-menu-label">
        {p.label}
        <Show when={p.detail}>
          <small>{p.detail}</small>
        </Show>
      </span>
    </button>
  );
}

function defaultLangs(): string[] {
  const mine = (navigator.language || "en").slice(0, 2).toLowerCase();
  return mine === "en" ? ["en"] : [mine, "en"];
}

/** Search the subtitle services and save one next to the video. */
function FindSubtitles(p: {
  sdk: Sdk;
  item: Item;
  context: SubContext;
  langs: string[];
  onLangs: (l: string[]) => void;
  onClose: () => void;
  onSaved: (f: { path: string; name: string; lang?: string | null }) => void;
}) {
  const [langs, setLangs] = createSignal(p.langs.join(", "));
  const [title, setTitle] = createSignal(p.context.title);
  const [busy, setBusy] = createSignal(false);
  const [saving, setSaving] = createSignal<string>();
  const [found, setFound] = createSignal<Awaited<ReturnType<typeof searchSubs>>>();
  const [err, setErr] = createSignal("");
  const list = () =>
    langs()
      .split(/[,\s]+/)
      .map((l) => l.trim().toLowerCase())
      .filter(Boolean);
  const search = async () => {
    setBusy(true);
    setErr("");
    try {
      p.onLangs(list());
      setFound(await searchSubs(p.sdk, p.item.file!, { ...p.context, title: title() }, list()));
    } catch (e) {
      setErr(String((e as Error).message || e));
    } finally {
      setBusy(false);
    }
  };
  const save = async (c: SubCandidate) => {
    setSaving(`${c.provider}:${c.id}`);
    setErr("");
    try {
      p.onSaved(await fetchSub(p.sdk, p.item.file!, c));
    } catch (e) {
      setErr(String((e as Error).message || e));
    } finally {
      setSaving(undefined);
    }
  };
  queueMicrotask(() => void search());
  return (
    <div class="mp-menu mp-find" role="dialog" aria-label="Download subtitles">
      <div class="mp-find-head">
        <h4>Download subtitles</h4>
        <IconButton icon="close" label="Close" size={18} onClick={p.onClose} />
      </div>
      <form
        class="mp-find-form"
        onSubmit={(e) => {
          e.preventDefault();
          void search();
        }}
      >
        <input value={title()} onInput={(e) => setTitle(e.currentTarget.value)} aria-label="Title" placeholder="Title" />
        <input class="mp-find-langs" value={langs()} onInput={(e) => setLangs(e.currentTarget.value)} aria-label="Languages" title="Languages, most wanted first (en, it, fr…)" />
        <button type="submit" class="md-btn" disabled={busy()}>
          {busy() ? "Searching…" : "Search"}
        </button>
      </form>
      <Show when={p.context.kind === "episode" && p.context.season != null}>
        <div class="md-muted mp-find-note">
          Season {p.context.season}, episode {p.context.episode}
        </div>
      </Show>
      <Show when={err()}>
        <div class="md-error">{err()}</div>
      </Show>
      <Show when={found()}>
        {(f) => (
          <>
            <For each={f().errors}>{(e) => <div class="md-error mp-find-note">{e.provider}: {e.error}</div>}</For>
            <div class="mp-find-list">
              <For each={f().candidates} fallback={<div class="md-muted mp-find-note">{busy() ? "" : "No subtitles found."}</div>}>
                {(c) => (
                  <button type="button" class="mp-menu-item" disabled={!!saving()} onClick={() => void save(c)}>
                    <span class="mp-lang">{c.language.toUpperCase()}</span>
                    <span class="mp-menu-label">
                      {c.name || "(no name)"}
                      <small>
                        {[c.provider, c.hash_match ? "made for this file" : "", c.hearing_impaired ? "hearing impaired" : "", c.downloads ? `${c.downloads.toLocaleString()} downloads` : ""].filter(Boolean).join(" · ")}
                        {saving() === `${c.provider}:${c.id}` ? " · saving…" : ""}
                      </small>
                    </span>
                  </button>
                )}
              </For>
            </div>
            <Show when={f().unconfigured.length}>
              <div class="md-muted mp-find-note">
                Not searched (needs a free API key in Sources): {f().unconfigured.map((u) => u.name).join(", ")}.
              </div>
            </Show>
          </>
        )}
      </Show>
    </div>
  );
}

// --- music -------------------------------------------------------------------

/** Lyrics for the playing song: synced lines follow the song and can be
 * clicked to jump; plain lyrics just scroll. */
function LyricsPanel(p: { sdk: Sdk; item: Item; album?: string; time: number; onSeek: (t: number) => void }) {
  const [state, setState] = createSignal<{ loading: boolean; lines?: LyricLine[]; plain?: string; note?: string }>({ loading: true });
  let box!: HTMLDivElement;
  let lastActive = -1;
  let token = 0;
  const fetchFor = async (it: Item) => {
    const mine = ++token;
    setState({ loading: true });
    try {
      const r = await getLyrics(p.sdk, it, p.album, true);
      if (mine !== token) return;
      if (r.instrumental) setState({ loading: false, note: "Instrumental" });
      else if (!r.text) setState({ loading: false, note: r.errors?.length ? `No lyrics (${r.errors.map((e) => e.error).join("; ")})` : "No lyrics found for this song." });
      else if (r.synced) setState({ loading: false, lines: parseLrc(r.text) });
      else setState({ loading: false, plain: r.text.replace(/^\[[a-z]+:[^\]]*\]\s*$/gim, "").trim() });
    } catch (e) {
      if (mine === token) setState({ loading: false, note: String((e as Error).message || e) });
    }
  };
  queueMicrotask(() => void fetchFor(p.item));
  const active = createMemo(() => {
    const lines = state().lines;
    if (!lines) return -1;
    let i = -1;
    for (let n = 0; n < lines.length && lines[n]!.at <= p.time + 0.15; n++) i = n;
    if (i !== lastActive) {
      lastActive = i;
      queueMicrotask(() => box?.querySelector(`[data-line="${i}"]`)?.scrollIntoView({ block: "center", behavior: "smooth" }));
    }
    return i;
  });
  return (
    <div class="mp-lyrics" ref={(e) => (box = e)} aria-label="Lyrics">
      <Show when={!state().loading} fallback={<div class="md-muted">Looking for lyrics…</div>}>
        <Show when={state().lines}>
          {(lines) => (
            <For each={lines()}>
              {(l, i) => (
                <button type="button" class={["mp-lyric", { on: i() === active(), past: i() < active() }]} data-line={i()} onClick={() => p.onSeek(l.at)}>
                  {l.text || "♪"}
                </button>
              )}
            </For>
          )}
        </Show>
        <Show when={state().plain}>{(t) => <div class="mp-lyrics-plain">{t()}</div>}</Show>
        <Show when={state().note}>{(n) => <div class="md-muted">{n()}</div>}</Show>
      </Show>
    </div>
  );
}

/** The music player docked at the bottom: a queue, shuffle, repeat, lyrics. */
export function MiniPlayer(p: {
  sdk: Sdk;
  library: string;
  queue: Item[];
  start: number;
  resumeTime?: number;
  autoPlay?: boolean;
  onTrackChange?: (item: Item) => void;
  album: (t: Item) => Item | undefined;
  onClose: () => void;
}) {
  const [index, setIndex] = createSignal(p.start);
  const [playing, setPlaying] = createSignal(false);
  const [time, setTime] = createSignal(0);
  const [dur, setDur] = createSignal(0);
  const [buffered, setBuffered] = createSignal(0);
  const [repeat, setRepeat] = createSignal<MusicRepeatMode>(readMusicRepeat(p.library));
  const [panel, setPanel] = createSignal<"queue" | "lyrics">();
  const [error, setError] = createSignal("");
  const [order, setOrder] = createSignal(p.queue.map((_, i) => i));
  const [volume, setVolume] = createSignal(1);
  let ord = order();
  let at = p.start;
  const item = () => p.queue[order()[index()]!]!;
  let audio!: HTMLAudioElement;
  let detach = () => {};
  let pendingSeek = p.resumeTime ?? 0;
  let lastSaved = 0;
  let mediaReady = false;
  let intendedPlaying = p.autoPlay ?? true;
  let leavingPage = false;
  let mediaToken = 0;
  let attachToken = 0;

  const saveSession = (isPlaying = intendedPlaying) => {
    const it = p.queue[ord[index()] ?? -1];
    if (!it || !mediaReady || !audio || !Number.isFinite(audio.currentTime)) return;
    writePlayerState({
      kind: "music",
      library: p.library,
      ids: ord.map((n) => p.queue[n]!.id),
      current: it.id,
      time: audio.currentTime,
      playing: isPlaying,
    }, ord.map((n) => p.queue[n]!));
  };

  const load = (i: number, autoplay = true, notify = true) => {
    const token = ++mediaToken;
    mediaReady = false;
    attachToken++;
    detach();
    setError("");
    setIndex(i);
    at = i;
    const it = p.queue[ord[i]!]!;
    if (notify) p.onTrackChange?.(it);
    let src: Source = { audio: 0, hls: false };
    const go = () => {
      if (token !== mediaToken) return;
      const attempt = ++attachToken;
      detach = attach(audio, p.sdk, it, pendingSeek, src, setError, () => {
        if (token !== mediaToken || attempt !== attachToken) return;
        pendingSeek = audio.currentTime || pendingSeek;
        mediaReady = false;
        detach();
        src = { audio: 0, hls: true };
        go();
      });
      const ready = () => {
        if (token !== mediaToken || attempt !== attachToken) return;
        const finish = () => {
          if (token !== mediaToken || attempt !== attachToken) return;
          mediaReady = true;
          intendedPlaying = autoplay;
          lastSaved = audio.currentTime;
          setTime(audio.currentTime);
          saveSession(autoplay);
          if (autoplay) void audio.play().catch(() => {});
        };
        const at = pendingSeek;
        if (at > 0 && at < (audio.duration || Infinity) && Math.abs(audio.currentTime - at) > 0.25) {
          const seeked = () => finish();
          audio.addEventListener("seeked", seeked, { once: true });
          try {
            audio.currentTime = at;
          } catch {
            audio.removeEventListener("seeked", seeked);
            pendingSeek = 0;
            finish();
            return;
          }
          pendingSeek = 0;
          if (!audio.seeking && Math.abs(audio.currentTime - at) <= 0.25) {
            audio.removeEventListener("seeked", seeked);
            finish();
          }
          return;
        }
        pendingSeek = 0;
        finish();
      };
      if (audio.readyState >= 1) ready();
      else audio.addEventListener("loadedmetadata", ready, { once: true });
    };
    go();
    const cover = artUrl(p.sdk, it.poster ?? p.album(it)?.poster, 512);
    if ("mediaSession" in navigator) {
      navigator.mediaSession.metadata = new MediaMetadata({
        title: it.title,
        artist: it.artist ?? "",
        album: p.album(it)?.title ?? "",
        artwork: cover ? [{ src: cover, sizes: "512x512" }] : [],
      });
      navigator.mediaSession.setActionHandler("nexttrack", () => step(1));
      navigator.mediaSession.setActionHandler("previoustrack", () => step(-1));
    }
  };
  const step = (d: number) => {
    if (d < 0 && audio.currentTime > 3) {
      audio.currentTime = 0;
      return;
    }
    const n = at + d;
    if (n >= 0 && n < p.queue.length) load(n);
    else if (repeat() === "all") load(0);
    else audio.pause();
  };
  const onKey = (e: KeyboardEvent) => {
    if (document.querySelector(".md-player")) return;
    if ((e.target instanceof HTMLInputElement && e.target.type !== "range") || e.target instanceof HTMLSelectElement || e.target instanceof HTMLTextAreaElement) return;
    if (e.altKey || e.ctrlKey || e.metaKey || !["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(e.key)) return;
    if (!audio) return;
    e.preventDefault();
    e.stopPropagation();
    switch (e.key) {
      case "ArrowUp":
        audio.volume = Math.min(1, audio.volume + 0.05);
        audio.muted = false;
        break;
      case "ArrowDown":
        audio.volume = Math.max(0, audio.volume - 0.05);
        audio.muted = false;
        break;
      case "ArrowLeft":
        audio.currentTime = Math.max(0, audio.currentTime - 10);
        break;
      case "ArrowRight":
        audio.currentTime = Math.min(audio.duration || Infinity, audio.currentTime + 10);
        break;
    }
  };
  const cycleRepeat = () => {
    const value: MusicRepeatMode = repeat() === "off" ? "all" : repeat() === "all" ? "one" : "off";
    setRepeat(value);
    writeMusicRepeat(p.library, value);
  };
  const shuffle = () => {
    const cur = ord[at]!;
    const rest = ord.filter((x) => x !== cur);
    for (let i = rest.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [rest[i], rest[j]] = [rest[j]!, rest[i]!];
    }
    ord = [cur, ...rest];
    setOrder(ord);
    setIndex(0);
    at = 0;
  };
  const saveNow = () => { leavingPage = true; saveSession(); };
  const onVisibility = () => { if (document.visibilityState === "hidden") saveNow(); else leavingPage = false; };
  const onPageShow = () => { leavingPage = false; };
  window.addEventListener("beforeunload", saveNow);
  window.addEventListener("pagehide", saveNow);
  window.addEventListener("pageshow", onPageShow);
  document.addEventListener("visibilitychange", onVisibility);
  document.addEventListener("keydown", onKey, true);
  onCleanup(() => {
    window.removeEventListener("beforeunload", saveNow);
    window.removeEventListener("pagehide", saveNow);
    window.removeEventListener("pageshow", onPageShow);
    document.removeEventListener("visibilitychange", onVisibility);
    document.removeEventListener("keydown", onKey, true);
    leavingPage = true;
    mediaToken++;
    attachToken++;
    mediaReady = false;
    detach();
  });

  return (
    <div class="md-mini" role="region" aria-label="Music player">
      <audio
        ref={(el) => {
          audio = el;
          requestAnimationFrame(() => load(p.start, p.autoPlay ?? true, false));
        }}
        onPlay={() => (intendedPlaying = true, setPlaying(true), saveSession(true))}
        onPause={() => {
          if (!leavingPage && document.visibilityState === "visible") intendedPlaying = false;
          setPlaying(false);
          saveSession();
        }}
        onTimeUpdate={(e) => {
          const t = e.currentTarget.currentTime;
          setTime(t);
          setBuffered(bufferedEnd(e.currentTarget));
          if (mediaReady && t - lastSaved >= 1) {
            lastSaved = t;
            saveSession();
          }
        }}
        onSeeked={() => { lastSaved = audio.currentTime; saveSession(); }}
        onLoadedMetadata={(e) => setDur(isFinite(e.currentTarget.duration) ? e.currentTarget.duration : item().duration ?? 0)}
        onVolumeChange={(e) => setVolume(e.currentTarget.muted ? 0 : e.currentTarget.volume)}
        onEnded={() => {
          if (item().library ?? p.library) void saveProgress(p.sdk, item().library ?? p.library, item().id, 0, dur(), true);
          const mode = repeat();
          if (at + 1 >= p.queue.length && mode === "off") {
            clearPlayerState(p.library);
          }
          if (mode === "one") load(at);
          else step(1);
        }}
      />
      <Show when={artUrl(p.sdk, item().poster ?? p.album(item())?.poster, 160)} fallback={<div class="md-mini-art md-art-ph"><Icon name="note" size={26} /></div>}>
        {(src) => <img class="md-mini-art" src={src()} alt="" />}
      </Show>
      <div class="md-mini-info">
        <b class="md-mini-title">{item().title}</b>
        <span class="md-muted">
          {item().artist ?? ""}
          {p.album(item()) ? ` — ${p.album(item())!.title}` : ""}
        </span>
        <Show when={error()}>
          <span class="md-error">{error()}</span>
        </Show>
      </div>
      <div class="md-mini-controls">
        <IconButton icon="prev" label="Previous" onClick={() => step(-1)} />
        <IconButton icon={playing() ? "pause" : "play"} label={playing() ? "Pause" : "Play"} class="md-play" size={26} onClick={() => {
          intendedPlaying = !playing();
          if (intendedPlaying) void audio.play().catch(() => {});
          else audio.pause();
          saveSession();
        }} />
        <IconButton icon="next" label="Next" onClick={() => step(1)} />
      </div>
      <div class="md-mini-seek">
        <span class="md-muted mp-num">{formatDuration(time()) || "0:00"}</span>
        <Seek compact time={time()} duration={dur()} buffered={buffered()} onSeek={(t) => (audio.currentTime = t)} />
        <span class="md-muted mp-num">{formatDuration(dur())}</span>
      </div>
      <div class="md-mini-extra">
        <div class="mp-volume compact">
          <IconButton icon={volume() === 0 ? "mute" : "volume"} label="Mute" size={20} onClick={() => (audio.muted = !audio.muted)} />
          <input type="range" min="0" max="1" step="0.05" value={volume()} aria-label="Volume" onInput={(e) => ((audio.volume = Number(e.currentTarget.value)), (audio.muted = false))} />
        </div>
        <IconButton icon="lyrics" label="Lyrics" size={20} on={panel() === "lyrics"} onClick={() => setPanel(panel() === "lyrics" ? undefined : "lyrics")} />
        <IconButton icon="shuffle" label="Shuffle" size={20} onClick={shuffle} />
        <button
          type="button"
          class={["mp-btn", { on: repeat() !== "off", "repeat-one": repeat() === "one" }]}
          title={`Repeat ${repeat() === "one" ? "1" : repeat()}`}
          aria-label={`Repeat ${repeat() === "one" ? "1" : repeat()}`}
          aria-pressed={repeat() === "off" ? "false" : "true"}
          onClick={cycleRepeat}
        >
          <Icon name="repeat" size={20} />
        </button>
        <IconButton icon="queue" label="Queue" size={20} on={panel() === "queue"} onClick={() => setPanel(panel() === "queue" ? undefined : "queue")} />
        <DownloadLink sdk={p.sdk} item={item()} class="md-icon" compact />
        <IconButton icon="close" label="Stop" size={20} onClick={() => (audio.pause(), p.onClose())} />
      </div>
      <Show when={panel() === "queue"}>
        <section class="md-queue-panel" aria-label="Playback queue">
          <header class="md-queue-head">
            <div>
              <h2>Playback queue</h2>
              <span class="md-muted">{order().length} {order().length === 1 ? "track" : "tracks"}</span>
            </div>
            <IconButton icon="close" label="Close queue" size={18} onClick={() => setPanel(undefined)} />
          </header>
          <ol class="md-queue">
            <For each={order()}>
              {(qi, i) => {
                const track = () => p.queue[qi]!;
                const current = () => i() === index();
                return (
                  <li>
                    <button type="button" class="md-nav" aria-current={current() ? "true" : undefined} onClick={() => load(i())}>
                      <span class="md-queue-index" aria-hidden="true">
                        <Show when={current()} fallback={i() + 1}><Icon name="note" size={16} /></Show>
                      </span>
                      <span class="md-queue-track">
                        <span>{track().title}</span>
                        <Show when={track().artist}>
                          <span class="md-muted">{track().artist}</span>
                        </Show>
                      </span>
                      <span class="md-muted mp-num">{formatDuration(track().duration)}</span>
                    </button>
                  </li>
                );
              }}
            </For>
          </ol>
        </section>
      </Show>
      <Show when={panel() === "lyrics"}>
        <For each={[item()]}>
          {(it) => <LyricsPanel sdk={p.sdk} item={it} album={p.album(it)?.title} time={time()} onSeek={(t) => ((audio.currentTime = t), void audio.play())} />}
        </For>
      </Show>
    </div>
  );
}
