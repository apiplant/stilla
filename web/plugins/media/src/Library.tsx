import { MediaSelect } from "./MediaSelect";
// A media directory (doc 19): a 10-foot UI over the library index. Home has
// shelves (continue watching, next up, recently added, genres…) and a full
// wall; items open detail pages; arrow keys move between tiles, Enter
// opens, Backspace goes back.

import { For, Match, Show, Switch, createEffect, createMemo, createSignal, onCleanup } from "solid-js";
import type { AppProps } from "@stilla/sdk";
import { GalleryBrowser } from "./GalleryBrowser";
import { artUrl, clearPlayerState, formatDuration, readPlayerState, runtime, saveProgress, techLabel, writePlayerState, type Item, type LibraryResponse, type Progress, type SubContext } from "./api";
import { Drawer, FixMatch, GetMore, Settings, Sources, json } from "./Panels";
import { Icon, type IconName } from "./Icon";
import { MiniPlayer, VideoPlayer } from "./Player";
import { PhotosView, type PhotoMode } from "./Photos";
import { DownloadLink } from "./Download";
import { AddTo, CollectionPage, CollectionsShelf, NewCollection, kindFor, kindOfLibrary, listCollections, type Collection, type CollectionKind, type Ref } from "./Collections";

import { hasMetadataEditor, MetadataEditor } from "./Metadata";
import { useGalleryLocation } from "./location";
import { GamePlayer } from "./GamePlayer";
import { BookReader, ebookFormat } from "./BookReader";
import { CropSelection, CroppedArtwork, type CropRect } from "./CropSelection";

/** One line of a tile's context menu. */
type MenuEntry = { label: string; icon: IconName; danger?: boolean; onSelect: () => void } | "separator";
type ArtworkCrop = CropRect;

/** Actions for a tile, at the point the pointer asked for them. */
function ContextMenu(p: { x: number; y: number; items: MenuEntry[]; onClose: () => void }) {
  let el!: HTMLDivElement;
  const away = (e: MouseEvent) => {
    if (el && !el.contains(e.target as Node)) p.onClose();
  };
  const key = (e: KeyboardEvent) => {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    p.onClose();
  };
  document.addEventListener("mousedown", away);
  document.addEventListener("keydown", key, true);
  window.addEventListener("blur", p.onClose);
  onCleanup(() => {
    document.removeEventListener("mousedown", away);
    document.removeEventListener("keydown", key, true);
    window.removeEventListener("blur", p.onClose);
  });
  // Keep it on screen, then hand it the keyboard.
  requestAnimationFrame(() => {
    if (!el) return;
    const r = el.getBoundingClientRect();
    el.style.left = `${Math.max(8, Math.min(p.x, window.innerWidth - r.width - 8))}px`;
    el.style.top = `${Math.max(8, Math.min(p.y, window.innerHeight - r.height - 8))}px`;
    el.querySelector<HTMLButtonElement>("button")?.focus();
  });
  return (
    <div ref={(e) => (el = e)} class="mc-menu" role="menu" style={{ left: `${p.x}px`, top: `${p.y}px` }} onContextMenu={(e) => e.preventDefault()}>
      <For each={p.items}>
        {(item) =>
          item === "separator" ? (
            <div class="mc-menu-sep" />
          ) : (
            <button
              type="button"
              class={["mc-menu-item", { danger: item.danger }]}
              role="menuitem"
              onClick={() => {
                p.onClose();
                item.onSelect();
              }}
            >
              <Icon name={item.icon} size={18} /> {item.label}
            </button>
          )
        }
      </For>
    </div>
  );
}

export function LibraryApp(props: AppProps) {
  const sdk = props.sdk;
  const [data, setData] = createSignal<LibraryResponse>();
  const [error, setError] = createSignal("");
  const { location: route, go, back: backLocation } = useGalleryLocation();
  createEffect(
    () => props.path,
    (path) => {
      if (path) document.title = `Stilla: ${path}`;
    },
  );
  const [video, setVideo] = createSignal<{ queue: Item[]; start: number; autoplay?: boolean }>();
  const [music, setMusic] = createSignal<{ queue: Item[]; start: number; key: number; autoplay?: boolean }>();
  const [playingGame, setPlayingGame] = createSignal<string>();
  const [refreshingGame, setRefreshingGame] = createSignal(false);
  const [artworkFit, setArtworkFit] = createSignal<"center" | "crop">("center");
  const [artworkCrops, setArtworkCrops] = createSignal<Record<string, ArtworkCrop>>({});
  const [cropping, setCropping] = createSignal<Item>();
  const cropFor = (item: Item) => artworkCrops()[item.id];
  const [query, setQuery] = createSignal("");
  const [sort, setSort] = createSignal<"title" | "year" | "added">("title");
  // Kodi-style: a category ("node") picked at the top changes what the
  // page shows; Home is shelves.
  const mode = () => route().mode ?? "home";
  const loadArtworkFit = async () => {
    try {
      const r = await json<{ scope?: { artwork_fit?: string } }>(sdk, "/p/media/prefs?scope=gallery");
      setArtworkFit(r.scope?.artwork_fit === "crop" ? "crop" : "center");
    } catch { /* use the centered default */ }
  };
  createEffect(() => props.path, (path) => {
    void loadArtworkFit();
    if (path) void json<{ items?: Record<string, ArtworkCrop & { zoom?: number }> }>(sdk, `/p/media/artwork-crops?path=${encodeURIComponent(path)}`).then(r => setArtworkCrops(Object.fromEntries(Object.entries(r.items ?? {}).map(([id, c]) => [id, "zoom" in c && c.zoom ? (() => { const w = 1 / c.zoom!; return { x: Math.max(0, Math.min(1-w, ((c.x ?? 50) / 100) - w/2)), y: Math.max(0, Math.min(1-w, ((c.y ?? 50) / 100) - w/2)), w, h: w }; })() : c])))).catch(() => setArtworkCrops({}));
  });
  const saveArtworkCrop = async (item: Item, crop: ArtworkCrop | null, path = props.path) => {
    const old = artworkCrops();
    setArtworkCrops(crop ? { ...old, [item.id]: crop } : Object.fromEntries(Object.entries(old).filter(([id]) => id !== item.id)));
    try { await json(sdk, "/p/media/artwork-crop", { path, item: item.id, crop }); }
    catch (e) { setArtworkCrops(old); setError(e instanceof Error ? e.message : String(e)); throw e; }
  };
  const openCrop = (item: Item) => setCropping(item);
  const saveArtworkFit = async (fit: "center" | "crop") => {
    const previous = artworkFit();
    setArtworkFit(fit);
    try {
      await json(sdk, "/p/media/prefs", { scope: "gallery", prefs: { artwork_fit: fit } });
    } catch (e) {
      setArtworkFit(previous);
      throw e;
    }
  };
  const phoneLayout = window.matchMedia("(max-width: 600px)");
  const [phone, setPhone] = createSignal(phoneLayout.matches);
  const updateLayout = () => setPhone(phoneLayout.matches);
  phoneLayout.addEventListener("change", updateLayout);
  onCleanup(() => phoneLayout.removeEventListener("change", updateLayout));
  const [browseGroup, setBrowseGroup] = createSignal("");
  const [panel, setPanel] = createSignal<"get" | "sources" | "settings" | "ytdlp">();
  const [galleryPicker, setGalleryPicker] = createSignal(false);
  const [fixing, setFixing] = createSignal<Item>();
  const [editing, setEditing] = createSignal<Item>();
  const [metadataRevision, setMetadataRevision] = createSignal(0);
  const [restored, setRestored] = createSignal(false);
  const [savedVideo, setSavedVideo] = createSignal<{ current: string; time: number; playing: boolean } | null>(null);
  const [savedMusic, setSavedMusic] = createSignal<{ current: string; time: number } | null>(null);
  const [bg, setBg] = createSignal<Item>();
  const [clock, setClock] = createSignal(new Date());
  // Collections can span libraries; playlists stay with their gallery.
  const [cols, setCols] = createSignal<Collection[]>([]);
  const [adding, setAdding] = createSignal<{ kind: CollectionKind; refs: Ref[]; title: string }>();
  const [making, setMaking] = createSignal<CollectionKind>();
  const loadCols = async () => {
    try {
      setCols(await listCollections(sdk, props.path));
    } catch {
      // Collections are an extra; the library works without them.
    }
  };
  void loadCols();
  const tick = setInterval(() => setClock(new Date()), 15_000);
  onCleanup(() => clearInterval(tick));

  const [lockedFolder, setLockedFolder] = createSignal<string>();
  const [folderPassword, setFolderPassword] = createSignal("");
  const [unlockBusy, setUnlockBusy] = createSignal(false);
  const unlockGallery = async (event: SubmitEvent) => {
    event.preventDefault();
    setUnlockBusy(true);
    try {
      await sdk.client.post("/api/folder-password/unlock", { path: lockedFolder(), password: folderPassword() });
      setFolderPassword("");
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setUnlockBusy(false);
    }
  };
  const load = async (rescan = false) => {
    try {
      const res = await sdk.fetch(`/p/media/library?path=${encodeURIComponent(props.path)}${rescan ? "&rescan=1" : ""}`);
      const body = (await res.json()) as LibraryResponse & { error?: string; locked_path?: string };
      if (res.status === 423) {
        setLockedFolder(body.locked_path);
        setData(undefined);
        setError("");
        return;
      }
      if (!res.ok) throw new Error(body.error ?? res.statusText);
      setLockedFolder(undefined);
      setError("");
      setData(() => body);
      if (body.status === "scanning") setTimeout(() => void load(), 1200);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  // Restore an in-flight player after a refresh, from localStorage.
  const restorePlayer = () => {
    if (video() || music()) return;
    if (restored()) return;
    try {
      const s = readPlayerState(props.path);
      if (!s) return;
      const byId = new Map(items().map((i) => [i.id, i]));
      const snapshot = new Map((s.queue ?? []).map((i) => [i.id, i]));
      const queue = s.ids.map((id) => byId.get(id) ?? snapshot.get(id)).filter(Boolean) as Item[];
      if (!queue.length) return;
      const idx = queue.findIndex((i) => i.id === s.current);
      if (idx < 0) return;
      const selected = queue[idx]!;
      if (s.kind === "video" && queue.length === 1 && selected.kind === "episode"
          && (selected.library ?? props.path) === props.path && !lib()) return;
      setRestored(true);
      if (s.kind === "video") {
        setSavedVideo({ current: s.current, time: s.time, playing: s.playing });
        setVideo({ ...episodePlayback(queue, idx), autoplay: s.playing });
      } else if (s.kind === "music") {
        setSavedMusic({ current: s.current, time: s.time });
        setMusic({ queue, start: idx, key: Date.now(), autoplay: s.playing });
      }
    } catch {
      /* ignore corrupt state */
    }
  };

  const lib = () => data()?.library ?? undefined;
  const items = () => lib()?.items ?? [];
  const byId = createMemo(() => new Map(items().map((i) => [i.id, i])));
  const detectedOrder = (a: Item, b: Item) => a.sort.localeCompare(b.sort, undefined, { numeric: true });
  const children = createMemo(() => {
    const m = new Map<string, Item[]>();
    for (const i of items()) {
      if (!i.parent) continue;
      const list = m.get(i.parent) ?? [];
      list.push(i);
      m.set(i.parent, list);
    }
    for (const [parent, list] of m) {
      const order = byId().get(parent)?.track_order;
      if (!order?.length) {
        list.sort(detectedOrder);
        continue;
      }
      const ranks = new Map(order.map((id, i) => [id, i]));
      list.sort((a, b) => (ranks.get(a.id) ?? order.length) - (ranks.get(b.id) ?? order.length) || detectedOrder(a, b));
    }
    return m;
  });
  const episodesOf = (show: Item) =>
    (children().get(show.id) ?? []).filter((s) => s.number !== 0).flatMap((s) => children().get(s.id) ?? []);
  const episodePlayback = (queue: Item[], start: number) => {
    const selected = queue[start];
    if (selected?.kind !== "episode" || (selected.library ?? props.path) !== props.path) return { queue, start };
    const season = byId().get(selected.parent ?? "");
    const show = byId().get(season?.parent ?? "");
    if (!show) return { queue, start };
    const episodes = season?.number === 0 ? children().get(season.id) ?? [] : episodesOf(show);
    const index = episodes.findIndex((episode) => episode.id === selected.id);
    return index >= 0 ? { queue: episodes, start: index } : { queue, start };
  };
  const progress = () => data()?.progress ?? {};
  const prog = (id: string): Progress | undefined => progress()[id];
  const setProg = (it: Item, position: number, watched: boolean, duration = it.duration) =>
    setData((d) => (d ? { ...d, progress: { ...d.progress, [it.id]: { item: it.id, position, duration: duration ?? null, watched, play_count: 0, updated: Date.now() } } } : d));
  let bookSave = Promise.resolve();
  const saveBook = (it: Item, position: number, duration: number) => {
    const previous = prog(it.id);
    if (previous?.position === position && previous.duration === duration) return;
    const library = props.path;
    setProg(it, position, false, duration);
    bookSave = bookSave.then(async () => { await saveProgress(sdk, library, it.id, position, duration, false); }).catch(() => {});
  };

  // Reopen from the compact queue snapshot immediately. Older sessions that
  // only stored IDs are retried when the library index has loaded.
  restorePlayer();
  createEffect(data, (response) => {
    if (response?.status !== "ready") return;
    restorePlayer();
    const live = new Map(items().map((i) => [i.id, i]));
    setVideo((v) => {
      if (!v) return v;
      const queue = v.queue.map((i) => live.get(i.id) ?? i);
      return queue.some((i, n) => i !== v.queue[n]) ? { ...v, queue } : v;
    });
    setMusic((m) => {
      if (!m) return m;
      const queue = m.queue.map((i) => live.get(i.id) ?? i);
      return queue.some((i, n) => i !== m.queue[n]) ? { ...m, queue } : m;
    });
  });
  void load();

  const inDetail = () => !!(route().id || route().collection || route().folder !== undefined);
  const readingBook = () => lib()?.kind === "ebooks" && byId().get(route().id ?? "")?.kind === "ebook";
  const open = (id: string) => {
    const item = byId().get(id);
    if (item?.kind === "track") {
      selectSong(item);
      return;
    }
    go({ mode: mode(), id });
    requestAnimationFrame(() => document.querySelector<HTMLElement>(".md-app .md-focus-first")?.focus());
  };
  const back = () => backLocation({ mode: mode() });
  const openCollection = (collection: string) => go({ mode: mode(), collection });
  /** "Add to playlist/collection" for an item: an album adds its tracks. */
  const addTo = (it: Item) => {
    const kind = kindFor(it.kind);
    if (!kind) return;
    const list = it.kind === "album" ? (children().get(it.id) ?? []) : [it];
    setAdding({ kind, refs: list.map((i) => ({ library: props.path, item: i.id })), title: it.title });
  };
  const AddButton = (q: { item: Item }) => (
    <Show when={kindFor(q.item.kind)}>
      {(k) => (
        <button type="button" class="md-btn md-nav" onClick={() => addTo(q.item)}>
          <Icon name="addto" size={18} /> Add to {k() === "playlist" ? "playlist" : "collection"}
        </button>
      )}
    </Show>
  );
  /** The library's own row of collections (only once there are some). */
  const ColRow = () => (
    <Show when={cols().some((c) => c.kind === kindOfLibrary(lib()?.kind))}>
      <CollectionsShelf sdk={sdk} kind={kindOfLibrary(lib()?.kind)} list={cols()} onOpen={openCollection} onNew={() => setMaking(kindOfLibrary(lib()?.kind))} />
    </Show>
  );

  // --- keyboard / remote --------------------------------------------------
  let root!: HTMLDivElement;
  const onKey = (e: KeyboardEvent) => {
    if (e.defaultPrevented || video() || editing()) return;
    const t = e.target as HTMLElement;
    if (t instanceof HTMLInputElement || t instanceof HTMLSelectElement || t instanceof HTMLTextAreaElement) return;
    if (e.key === " ") {
      if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || !music()) return;
      if (panel() || adding() || making() || fixing() || menu() || trashing()) return;
      if (t.isContentEditable) return;
      const control = t.closest("button, a[href], summary, [role='button'], [role='slider']");
      if (control && !control.hasAttribute("data-play-music")) return;
      const toggle = root.querySelector<HTMLButtonElement>(".md-mini .mp-play");
      if (!toggle) return;
      e.preventDefault();
      if (!e.repeat) toggle.click();
      return;
    }
    if ((e.key === "Backspace" || e.key === "Escape") && inDetail()) {
      e.preventDefault();
      back();
      return;
    }
    const dirs: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    const d = dirs[e.key];
    if (!d) return;
    const tiles = [...root.querySelectorAll<HTMLElement>(".md-nav")];
    if (!tiles.length) return;
    e.preventDefault();
    const cur = tiles.includes(document.activeElement as HTMLElement) ? (document.activeElement as HTMLElement) : null;
    if (!cur) return tiles[0]!.focus();
    const a = cur.getBoundingClientRect();
    const ax = a.left + a.width / 2;
    const ay = a.top + a.height / 2;
    let best: HTMLElement | undefined;
    let bestScore = Infinity;
    for (const el of tiles) {
      if (el === cur) continue;
      const b = el.getBoundingClientRect();
      const dx = b.left + b.width / 2 - ax;
      const dy = b.top + b.height / 2 - ay;
      // In the direction pressed, nearest, preferring the same row/column.
      const along = dx * d[0] + dy * d[1];
      if (along <= 4) continue;
      const across = Math.abs(d[0] ? dy : dx);
      const score = along + across * 3;
      if (score < bestScore) {
        bestScore = score;
        best = el;
      }
    }
    if (best) {
      best.focus();
      best.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
    }
  };
  document.addEventListener("keydown", onKey);
  onCleanup(() => document.removeEventListener("keydown", onKey));

  // --- playing -------------------------------------------------------------
  const resumeAt = (it: Item) => {
    const p = prog(it.id);
    return p && !p.watched ? p.position : 0;
  };
  const videoResumeAt = (it: Item) => {
    const s = savedVideo();
    if (s && s.current === it.id) return s.time;
    return resumeAt(it);
  };
  const videoResumePlaying = (it: Item) => savedVideo()?.current === it.id ? savedVideo()!.playing : true;
  const musicResumeTime = () => {
    const s = savedMusic();
    if (!s) return 0;
    const v = music();
    if (!v) return 0;
    return v.queue[v.start]?.id === s.current ? s.time : 0;
  };
  const selectClip = (item: Item, replace = false) => {
    if (lib()?.kind === "videos" && item.kind === "video" && (item.library ?? props.path) === props.path && !route().collection) {
      go({ mode: mode(), id: item.id }, replace);
    }
  };
  const playVideo = (queue: Item[], start: number) => {
    ({ queue, start } = episodePlayback(queue, start));
    if (queue[start]) selectClip(queue[start]!);
    setSavedVideo(null);
    setVideo({ queue, start, autoplay: true });
    const current = queue[start]?.id;
    if (current) writePlayerState({ kind: "video", library: props.path, ids: queue.map((i) => i.id), current, time: 0, playing: true }, queue);
  };
  const selectSong = (item: Item, replace = false) => {
    const library = item.library ?? props.path;
    const current = route();
    const album = library === props.path ? item.parent : undefined;
    go({
      ...current,
      id: current.collection ? undefined : album ?? current.id,
      track: item.id,
      trackLibrary: library === props.path ? undefined : library,
    }, replace);
  };
  const selectedSong = (item: Item) => route().track === item.id && (route().trackLibrary ?? props.path) === (item.library ?? props.path);
  createEffect(() => [route().track, data()?.status] as const, ([track, status]) => {
    if (track && status === "ready") requestAnimationFrame(() => root.querySelector('.md-track[aria-current="true"]')?.scrollIntoView({ block: "nearest" }));
  });
  const playMusic = (queue: Item[], start: number, shuffle = false) => {
    setSavedMusic(null);
    const q = shuffle ? [...queue].sort(() => Math.random() - 0.5) : queue;
    const s = shuffle ? 0 : start;
    setMusic({ queue: q, start: s, key: Date.now(), autoplay: true });
    const current = q[s];
    if (current) {
      selectSong(current);
      writePlayerState({ kind: "music", library: props.path, ids: q.map((i) => i.id), current: current.id, time: 0, playing: true }, q);
    }
  };
  /** TV "next up": the episode after the last one watched (or the one
   * started), per show, newest activity first. */
  const nextUp = createMemo(() => {
    const out: { ep: Item; show: Item; at: number }[] = [];
    for (const show of items().filter((i) => i.kind === "show")) {
      const eps = episodesOf(show);
      let last = -1;
      let at = 0;
      eps.forEach((e, i) => {
        const p = prog(e.id);
        if (p && (p.watched || p.position > 0) && p.updated >= at) {
          at = p.updated;
          last = p.watched ? i : i - 1;
        }
      });
      const next = eps[last + 1];
      if (at && next) out.push({ ep: next, show, at });
    }
    return out.sort((a, b) => b.at - a.at);
  });

  const toggleWatched = async (it: Item) => {
    const targets = it.kind === "show" ? episodesOf(it) : it.kind === "season" ? (children().get(it.id) ?? []) : [it];
    const now = !(targets.length && targets.every((t) => prog(t.id)?.watched));
    for (const t of targets) {
      const r = await saveProgress(sdk, props.path, t.id, 0, t.duration, now);
      if (r) setProg(t, 0, r.watched);
    }
  };

  // --- tile context menu and trash -----------------------------------------
  const [menu, setMenu] = createSignal<{ x: number; y: number; item: Item; open?: () => void; actions?: MenuEntry[] }>();
  const [trashing, setTrashing] = createSignal<Item>();
  const [trashBusy, setTrashBusy] = createSignal(false);
  const openMenu = (e: MouseEvent | KeyboardEvent, item: Item, open?: () => void, actions?: MenuEntry[]) => {
    e.preventDefault();
    e.stopPropagation();
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const point = e instanceof MouseEvent && (e.clientX || e.clientY);
    setMenu({ x: point ? e.clientX : rect.left, y: point ? e.clientY : rect.bottom, item, open, actions });
  };
  /** Play an item with the list it belongs to. */
  const playItem = (it: Item) => {
    if (it.kind === "track") return playMusic([it], 0);
    if (it.kind === "album") {
      const tracks = children().get(it.id) ?? [];
      if (tracks.length) playMusic(tracks, 0);
    } else if (it.kind === "artist") {
      const tracks = (children().get(it.id) ?? []).flatMap((a) => children().get(a.id) ?? []);
      if (tracks.length) playMusic(tracks, 0);
    } else if (it.kind === "video") {
      const clips = items().filter((i) => i.kind === "video").sort((a, b) => (b.date ?? "").localeCompare(a.date ?? "") || b.added - a.added);
      playVideo(clips, Math.max(0, clips.findIndex((x) => x.id === it.id)));
    } else if (it.kind === "show") {
      const eps = episodesOf(it);
      if (eps.length) playVideo(eps, 0);
    } else if (it.kind === "season") {
      const eps = children().get(it.id) ?? [];
      if (eps.length) playVideo(eps, 0);
    } else if (it.kind === "episode") {
      const season = byId().get(it.parent ?? "");
      const show = byId().get(season?.parent ?? "");
      const episodes = show ? episodesOf(show) : [];
      const start = episodes.findIndex((episode) => episode.id === it.id);
      if (start >= 0) playVideo(episodes, start);
      else playVideo([it], 0);
    } else if (it.kind === "movie") {
      playVideo([it], 0);
    }
  };
  const menuFor = (it: Item, openItem?: () => void): MenuEntry[] => {
    const out: MenuEntry[] = [{ label: "Open", icon: "info", onSelect: openItem ?? (() => open(it.id)) }];
    if (it.poster) out.push({ label: "Adjust artwork crop…", icon: "edit", onSelect: () => openCrop(it) });
    const playable = ["movie", "show", "season", "episode", "video", "album", "artist", "track"].includes(it.kind);
    if (playable) out.push({ label: "Play", icon: "play", onSelect: () => playItem(it) });
    const watched = ["movie", "show", "season", "episode", "video"].includes(it.kind);
    if (watched) {
      out.push({
        label: prog(it.id)?.watched ? "Mark unwatched" : "Mark watched",
        icon: "check",
        onSelect: () => void toggleWatched(it),
      });
    }
    if (kindFor(it.kind)) {
      out.push({
        label: kindFor(it.kind) === "playlist" ? "Add to playlist" : "Add to collection",
        icon: "addto",
        onSelect: () => addTo(it),
      });
    }
    if (["movie", "show", "album", "artist", "track", "game"].includes(it.kind)) {
      out.push({ label: "Fix match", icon: "search", onSelect: () => setFixing(it) });
    }
    if (hasMetadataEditor(it)) out.push({ label: "Edit metadata", icon: "edit", onSelect: () => setEditing(it) });
    if (it.file) {
      out.push({
        label: "Download",
        icon: "download",
        onSelect: () => {
          window.location.href = sdk.client.rawUrl(it.file!, true);
        },
      });
      out.push("separator", {
        label: "Move to trash",
        icon: "trash",
        danger: true,
        onSelect: () => setTrashing(it),
      });
    }
    return out;
  };
  /** Put the clip's file in the workspace trash; the scan follows the change. */
  const moveToTrash = async () => {
    const it = trashing();
    if (!it?.file) return;
    setTrashBusy(true);
    try {
      // The clip and the sidecars the scan found for it; a shared poster or
      // folder image is not ours to remove.
      const paths = [it.file, ...(it.subtitles ?? []).filter((s) => s !== it.file)];
      const r = await json<{ results: { ok?: boolean; error?: string }[] }>(sdk, "/api/fs/delete", {
        paths,
        permanent: false,
      });
      const result = r.results?.[0];
      if (!result?.ok) throw new Error(result?.error ?? "the file could not be moved to the trash");
      setTrashing(undefined);
      setError("");
      // Drop it from the list at once; the background scan settles counts.
      setData((d) =>
        d?.library ? { ...d, library: { ...d.library, items: d.library.items.filter((x) => x.id !== it.id) } } : d,
      );
      if (route().id === it.id) back();
      void load(true);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setTrashing(undefined);
    } finally {
      setTrashBusy(false);
    }
  };

  // --- pieces ----------------------------------------------------------------
  const albumTrackPosters = (item: Item) => {
    if (item.kind !== "album") return [] as string[];
    const out: string[] = [];
    const seen = new Set<string>();
    for (const t of children().get(item.id) ?? []) {
      if (t.poster && !seen.has(t.poster)) { seen.add(t.poster); out.push(t.poster); }
    }
    return out;
  };
  const Art = (q: { item: Item; wide?: boolean; size?: number; hidePlaceholderText?: boolean }) => {
    const posters = () => albumTrackPosters(q.item);
    const [posterWidth, setPosterWidth] = createSignal(0);
    const [posterEl, setPosterEl] = createSignal<HTMLDivElement>();
    createEffect(
      () => posterEl(),
      (el) => {
        if (!el) return;
        const ro = new ResizeObserver((entries) => {
          const w = entries[0]?.contentRect.width ?? 0;
          if (w) setPosterWidth(w);
        });
        ro.observe(el);
        setPosterWidth(el.clientWidth);
        return () => ro.disconnect();
      },
    );
    const MIN_TILE = 32;
    const mosaicCols = () => {
      const n = posters().length;
      if (!n) return 0;
      const w = posterWidth() || (window.innerWidth <= 600 ? 80 : 160);
      const maxCols = Math.max(1, Math.floor(w / MIN_TILE));
      let cols = Math.ceil(Math.sqrt(n));
      if (cols > maxCols) cols = maxCols;
      if (cols < 1) cols = 1;
      return cols;
    };
    const mosaicItems = () => posters().slice(0, mosaicCols() * mosaicCols());
    const src = () => artUrl(sdk, q.item.poster, q.size ?? 360);
    return (
      <Show
        when={src()}
        fallback={
          <Show
            when={posters().length}
            fallback={
              <div class="md-art md-art-ph" style={{ "--h": String([...q.item.title].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7)) }}>
                {q.hidePlaceholderText ? <Icon name="play" size={42} /> : <span>{q.item.title}</span>}
              </div>
            }
          >
            <div
              ref={setPosterEl}
              class="md-art-mosaic"
              style={{ "grid-template-columns": `repeat(${mosaicCols()}, 1fr)` }}
            >
              <For each={mosaicItems()}>
                {(p) => {
                  const url = artUrl(sdk, p, 96);
                  return url ? <img class="md-art" src={url} alt="" loading="lazy" /> : null;
                }}
              </For>
            </div>
          </Show>
        }
      >
        {(url) => <CroppedArtwork class="md-art" src={url()} crop={cropFor(q.item)} />}
      </Show>
    );
  };

  const Bar = (q: { item: Item }) => {
    const p = () => prog(q.item.id);
    return (
      <Show when={p() && !p()!.watched && p()!.position > 0 && (q.item.duration ?? p()!.duration)}>
        <div class="md-bar">
          <div style={{ width: `${(100 * p()!.position) / (q.item.duration ?? p()!.duration ?? 1)}%` }} />
        </div>
      </Show>
    );
  };

  const Tile = (q: { item: Item; wide?: boolean; sub?: string; onClick?: () => void }) => (
    <button
      type="button"
      class={["md-tile md-nav", { wide: q.wide, watched: prog(q.item.id)?.watched }]}
      onClick={() => {
        if (phone()) setBg(q.item);
        if (q.onClick) q.onClick();
        else open(q.item.id);
      }}
      onContextMenu={(e) => openMenu(e, q.item)}
      onFocus={() => setBg(q.item)}
      onMouseEnter={() => setBg(q.item)}
      title={q.item.title}
    >
      <div class="md-tile-art">
        <Art item={q.item} wide={q.wide} />
        <Show when={prog(q.item.id)?.watched}>
          <span class="md-check" title="Watched"><Icon name="check" size={15} /></span>
        </Show>
        <Bar item={q.item} />
      </div>
      <div class="md-tile-title">{q.item.title}</div>
      <div class="md-tile-sub">{q.sub ?? q.item.year ?? ""}</div>
    </button>
  );

  const capWords = (s: string) => s.replace(/\b\w/g, (c) => c.toUpperCase());
  const Shelf = (q: { title: string; items: Item[]; wide?: boolean; sub?: (i: Item) => string; onClick?: (i: Item) => void; rowRef?: (el: HTMLDivElement) => void }) => (
    <Show when={q.items.length}>
      <section class="md-shelf">
        <h2>{q.title}</h2>
        <div class={['md-shelf-row', { wide: q.wide }]} ref={q.rowRef}>
          <For each={q.items}>{(it) => <Tile item={it} wide={q.wide} sub={q.sub?.(it)} onClick={q.onClick ? () => q.onClick!(it) : undefined} />}</For>
        </div>
      </section>
    </Show>
  );

  const [movieRecentCount, setMovieRecentCount] = createSignal(5);
  const [movieRecentRow, setMovieRecentRow] = createSignal<HTMLDivElement>();
  createEffect(() => movieRecentRow(), (el) => {
    if (!el) return;
    const measure = () => {
      const columns = getComputedStyle(el).gridTemplateColumns.split(/\s+/).filter(Boolean).length;
      if (columns) setMovieRecentCount(columns);
    };
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    measure();
    return () => observer.disconnect();
  });

  const filtered = (list: Item[]) => {
    const text = query().trim().toLowerCase();
    const l = text ? list.filter((i) => i.title.toLowerCase().includes(text) || (i.artist ?? "").toLowerCase().includes(text)) : [...list];
    if (sort() === "year") l.sort((a, b) => (b.year ?? 0) - (a.year ?? 0) || a.sort.localeCompare(b.sort));
    else if (sort() === "added") l.sort((a, b) => b.added - a.added);
    else l.sort((a, b) => a.sort.localeCompare(b.sort));
    return l;
  };

  const Wall = (q: { title: string; items: Item[]; wide?: boolean; sub?: (i: Item) => string }) => (
    <section class="md-shelf">
      <div class="md-wall-head">
        <h2>{q.title}</h2>
        <input type="search" aria-label="Filter titles" placeholder="Filter titles…" value={query()} onInput={(e) => setQuery(e.currentTarget.value)} />
        <MediaSelect label="Sort" value={sort()} onChange={(value) => setSort(value as never)} options={[{ value: "title", label: "A–Z" }, { value: "year", label: "Year" }, { value: "added", label: "Recently added" }]} />
      </div>
      <div class={["md-wall", { wide: q.wide }]}>
        <For each={filtered(q.items)} fallback={q.items.length ? <p class="md-muted">No matching titles.</p> : undefined}>{(it) => <Tile item={it} wide={q.wide} sub={q.sub?.(it)} />}</For>
      </div>
    </section>
  );

  const recent = (kind: Item["kind"], n = 14) => items().filter((i) => i.kind === kind).sort((a, b) => b.added - a.added).slice(0, n);
  const continueWatching = () =>
    items()
      .filter((i) => i.file && prog(i.id) && !prog(i.id)!.watched && prog(i.id)!.position > 0)
      .sort((a, b) => prog(b.id)!.updated - prog(a.id)!.updated);

  // --- pages -------------------------------------------------------------------
  const MoviesHome = () => {
    const movies = () => items().filter((i) => i.kind === "movie");
    const randomMovies = createMemo(() => [...movies()].sort(() => Math.random() - 0.5));
    return (
      <>
        <Shelf title="Continue watching" items={continueWatching()} onClick={(i) => playVideo([i], 0)} />
        <Shelf title="Recently added" items={recent("movie", movieRecentCount())} rowRef={setMovieRecentRow} />
        <ColRow />
        <Shelf title="All movies" items={randomMovies()} />
      </>
    );
  };

  const GamesHome = () => {
    const systems = () => items().filter((i) => i.kind === "system").sort((a, b) => a.title.localeCompare(b.title));
    return (
      <>
        <ColRow />
        <For each={systems()}>{(system) => <Shelf title={system.title} items={items().filter((i) => i.kind === "game" && i.parent === system.id)} />}</For>
        <Wall title={`Games · ${tops().length}`} items={tops()} sub={(g) => byId().get(g.parent ?? "")?.title ?? ""} />
      </>
    );
  };

  const TvHome = () => {
    const shows = () => items().filter((i) => i.kind === "show");
    return (
      <>
        <Shelf
          title="Next up"
          wide
          items={nextUp().map((n) => n.ep)}
          sub={(ep) => {
            const show = nextUp().find((n) => n.ep.id === ep.id)?.show;
            return `${show?.title ?? ""} · S${ep.disc ?? 1}E${ep.number ?? "?"}`;
          }}
          onClick={(ep) => {
            const show = nextUp().find((n) => n.ep.id === ep.id)!.show;
            const eps = episodesOf(show);
            playVideo(eps, eps.findIndex((e) => e.id === ep.id));
          }}
        />
        <Shelf
          title="Recently added"
          wide
          items={recent("episode")}
          sub={(ep) => {
            const season = byId().get(ep.parent ?? "");
            const show = byId().get(season?.parent ?? "");
            return `${show?.title ?? ""} · S${ep.disc ?? 1}E${ep.number ?? "?"}`;
          }}
        />
        <ColRow />
        <Wall title={`Shows · ${shows().length}`} items={shows()} sub={(s) => `${(children().get(s.id) ?? []).length} season${(children().get(s.id) ?? []).length === 1 ? "" : "s"}`} />
      </>
    );
  };

  const MusicHome = () => {
    const albums = () => items().filter((i) => i.kind === "album");
    return (
      <>
        <ColRow />
        <Shelf title="Recently added" items={recent("album")} sub={(a) => a.artist ?? ""} />
        <Shelf title="Artists" items={items().filter((i) => i.kind === "artist").sort((a, b) => a.sort.localeCompare(b.sort))} sub={(a) => `${a.count ?? 0} album${a.count === 1 ? "" : "s"}`} />
        <Wall title={`Albums · ${albums().length}`} items={albums()} sub={(a) => [a.artist, a.year].filter(Boolean).join(" · ")} />
      </>
    );
  };

  const VideosHome = () => {
    const clips = () => items().filter((i) => i.kind === "video").sort((a, b) => (b.date ?? "").localeCompare(a.date ?? "") || b.added - a.added);
    const months = () => {
      const m = new Map<string, Item[]>();
      for (const c of clips()) {
        const k = (c.date ?? "").slice(0, 7) || "Undated";
        m.set(k, [...(m.get(k) ?? []), c]);
      }
      return [...m.entries()];
    };
    return (
      <>
      <ColRow />
      <For each={months()}>
        {([month, list]) => (
          <section class="md-shelf">
            <h2>{month === "Undated" ? month : new Date(month + "-01T00:00:00").toLocaleDateString(undefined, { month: "long", year: "numeric" })}</h2>
            <div class="md-wall wide">
              <For each={list}>
                {(c) => (
                  <button
                    type="button"
                    class={["md-tile md-nav wide", { watched: prog(c.id)?.watched }]}
                    onClick={() => playVideo(clips(), clips().findIndex((x) => x.id === c.id))}
                    onContextMenu={(e) => openMenu(e, c)}
                    onMouseEnter={(e) => {
                      // A muted preview while hovering.
                      const box = e.currentTarget.querySelector(".md-tile-art")!;
                      if (box.querySelector("video") || !c.file) return;
                      const v = document.createElement("video");
                      v.className = "md-preview";
                      v.muted = true;
                      v.loop = true;
                      v.src = sdk.client.rawUrl(c.file);
                      box.append(v);
                      void v.play().catch(() => v.remove());
                    }}
                    onMouseLeave={(e) => e.currentTarget.querySelector(".md-preview")?.remove()}
                  >
                    <div class="md-tile-art">
                      <Art item={c} wide />
                      <span class="md-duration">{formatDuration(c.duration)}</span>
                    </div>
                    <div class="md-tile-title">{c.title}</div>
                    <div class="md-tile-sub">{c.date}</div>
                  </button>
                )}
              </For>
            </div>
          </section>
        )}
      </For>
      </>
    );
  };

  const MatchInfo = (q: { item: Item }) => (
    <Show when={["movie", "show", "album", "artist", "track", "game"].includes(q.item.kind)}>
      <Show when={q.item.rating || q.item.people?.length}>
        <div class="mc-facts">
          <Show when={q.item.rating}>
            <span class="mc-rating"><Icon name="star" size={16} /> {q.item.rating!.toFixed(1)}</span>
          </Show>
          <Show when={q.item.people?.length}>
            <span class="mc-people">{q.item.people!.slice(0, 8).join(" · ")}</span>
          </Show>
        </div>
      </Show>
      <div class="mc-match">
        <Show when={q.item.matched} fallback={<span class="md-muted">Not matched to an online database.</span>}>
          <span class="md-muted">
            Information from{" "}
            <Show when={q.item.link} fallback={q.item.matched!.split(":")[0]}>
              <a href={q.item.link!} target="_blank" rel="noopener noreferrer">
                {q.item.matched!.split(":")[0]}
              </a>
            </Show>
          </span>
        </Show>
        <button type="button" class="mc-link md-nav" onClick={() => setFixing(q.item)}>
          Fix match
        </button>
      </div>
    </Show>
  );

  const Hero = (q: { item: Item; children?: unknown; class?: string; poster?: unknown; hidePlaceholderText?: boolean }) => (
    <div class={["md-hero", q.class]}>
      <Show when={artUrl(sdk, q.item.backdrop ?? q.item.poster, 1280)}>{(src) => <div class="md-backdrop" style={{ "background-image": `url("${src()}")` }} />}</Show>
      <div class="md-hero-body">
        <div class="md-hero-poster">
          {q.poster ?? <Art item={q.item} size={600} hidePlaceholderText={q.hidePlaceholderText} />}
        </div>
        <div class="md-hero-text">
          {q.children as never}
          <MatchInfo item={q.item} />
        </div>
      </div>
    </div>
  );

  const MovieDetail = (q: { m: Item }) => {
    const p = () => prog(q.m.id);
    return (
      <Hero item={q.m}>
        <h1>{q.m.title}</h1>
        <div class="md-meta">
          {[q.m.year, q.m.date, runtime(q.m.duration), ...(q.m.genres ?? []).map(capWords)].filter(Boolean).join(" · ")}
        </div>
        <div class="md-badges">
          <For each={techLabel(q.m.tech)}>{(b) => <span class="md-badge">{b}</span>}</For>
        </div>
        <div class="md-row">
          <button type="button" class="md-btn primary md-nav md-focus-first" onClick={() => playVideo([q.m], 0)}>
            <Icon name="play" size={18} /> {p() && !p()!.watched && p()!.position > 0 ? `Resume from ${formatDuration(p()!.position)}` : "Play"}
          </button>
          <Show when={p() && !p()!.watched && p()!.position > 0}>
            <button
              type="button"
              class="md-btn md-nav"
              onClick={async () => {
                await saveProgress(sdk, props.path, q.m.id, 0, q.m.duration, false);
                setProg(q.m, 0, false);
                playVideo([q.m], 0);
              }}
            >
              From the start
            </button>
          </Show>
          <button type="button" class="md-btn md-nav" onClick={() => void toggleWatched(q.m)}>
            {p()?.watched ? <><Icon name="check" size={18} /> Watched</> : "Mark watched"}
          </button>
          <DownloadLink sdk={sdk} item={q.m} label="Download" />
          <button type="button" class="md-btn md-nav" onClick={() => setEditing(q.m)}><Icon name="edit" size={18} /> Edit metadata</button>
          <Show when={q.m.file}>
            <button type="button" class="md-btn md-nav mc-danger" title="Move this file to the trash" onClick={() => setTrashing(q.m)}>
              <Icon name="trash" size={18} /> Delete
            </button>
          </Show>
          <AddButton item={q.m} />
        </div>
        <Show when={q.m.overview}>
          <p class="md-overview">{q.m.overview}</p>
        </Show>
        <p class="md-muted md-file">{q.m.file}</p>
      </Hero>
    );
  };

  const GameDetail = (q: { game: Item }) => {
    const system = () => byId().get(q.game.parent ?? "")?.title ?? "Retro game";
    const refreshInfo = async () => {
      if (refreshingGame()) return;
      setRefreshingGame(true);
      setError("");
      try {
        // Clear a previous no-match result and run the automatic providers again.
        await json(sdk, "/p/media/match", { path: props.path, item: q.game.id, value: null });
        await load();
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
      } finally {
        setRefreshingGame(false);
      }
    };
    return (
      <Hero item={q.game} class="md-game-detail" hidePlaceholderText>
        <h1>{q.game.title}</h1>
        <div class="md-meta">{[system(), q.game.year, ...(q.game.genres ?? [])].filter(Boolean).join(" · ")}</div>
        <Show when={q.game.overview}><p class="md-overview">{q.game.overview}</p></Show>
        <div class="md-row">
          <button type="button" class="md-btn primary md-nav md-focus-first" onClick={() => setPlayingGame(q.game.id)}>
            <Icon name="play" size={18} /> Play
          </button>
          <button type="button" class="md-btn md-nav" disabled={refreshingGame()} onClick={() => void refreshInfo()}>
            <Icon name="rescan" size={18} /> {refreshingGame() ? "Scanning info…" : "Scan game info"}
          </button>
          <button type="button" class="md-btn md-nav" onClick={() => setEditing(q.game)}><Icon name="edit" size={18} /> Edit info</button>
          <AddButton item={q.game} />
        </div>
        <Show when={playingGame() === q.game.id}>
          <GamePlayer
            sdk={sdk}
            title={q.game.title}
            file={q.game.file!}
            system={system()}
            onClose={() => { setPlayingGame(undefined); go({ mode: "home" }, true); }}
          />
        </Show>
      </Hero>
    );
  };

  const ShowDetail = (q: { s: Item }) => {
    const seasons = () => children().get(q.s.id) ?? [];
    const [season, setSeason] = createSignal(seasons().find((x) => x.number === 1)?.id ?? seasons()[0]?.id);
    const eps = () => children().get(season() ?? "") ?? [];
    const all = () => episodesOf(q.s);
    const next = () => nextUp().find((n) => n.show.id === q.s.id)?.ep ?? all().find((e) => !prog(e.id)?.watched);
    return (
      <Hero item={q.s}>
        <h1>{q.s.title}</h1>
        <div class="md-meta">
          {[q.s.year, `${seasons().length} season${seasons().length === 1 ? "" : "s"}`, `${q.s.count ?? 0} episodes`, ...(q.s.genres ?? []).map(capWords)].filter(Boolean).join(" · ")}
        </div>
        <div class="md-row">
          <Show when={next()}>
            {(n) => (
              <button type="button" class="md-btn primary md-nav md-focus-first" onClick={() => playVideo(all(), all().findIndex((e) => e.id === n().id))}>
                <Icon name="play" size={18} /> {prog(n().id)?.position ? "Resume" : "Play"} S{n().disc ?? 1}E{n().number ?? "?"}
              </button>
            )}
          </Show>
          <button type="button" class="md-btn md-nav" onClick={() => void toggleWatched(q.s)}>
            {all().length && all().every((e) => prog(e.id)?.watched) ? <><Icon name="check" size={18} /> All watched</> : "Mark all watched"}
          </button>
          <AddButton item={q.s} />
          <button type="button" class="md-btn md-nav" onClick={() => setEditing(q.s)}><Icon name="edit" size={18} /> Edit metadata</button>
        </div>
        <Show when={q.s.overview}>
          <p class="md-overview">{q.s.overview}</p>
        </Show>
        <div class="md-seasons" role="tablist">
          <For each={seasons()}>
            {(s) => (
              <button type="button" role="tab" class={["md-season md-nav", { on: season() === s.id }]} onClick={() => setSeason(s.id)}>
                {s.title}
                <span class="md-muted"> {(children().get(s.id) ?? []).filter((e) => prog(e.id)?.watched).length}/{s.count}</span>
              </button>
            )}
          </For>
        </div>
        <div class="md-episodes">
          <For each={eps()}>
            {(e) => (
              <div class={["md-episode", { watched: prog(e.id)?.watched }]} onContextMenu={(event) => openMenu(event, e)}>
                <button type="button" class="md-ep-play md-nav" onClick={() => playVideo([e], 0)} aria-label={`Play ${e.title}`}
                  onKeyDown={(event) => {
                    if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) openMenu(event, e);
                  }}>
                  <span class="md-tile-art wide">
                    <Art item={e} wide size={320} />
                    <Bar item={e} />
                    <Show when={prog(e.id)?.watched}><span class="md-check" title="Watched"><Icon name="check" size={15} /></span></Show>
                  </span>
                  <span class="md-ep-text">
                    <b>{e.number ?? "?"}. {e.title}</b>
                    <span class="md-muted">{runtime(e.duration)}</span>
                  </span>
                </button>
                <button type="button" class="mc-icon-btn md-nav md-ep-menu" aria-label={`Actions for ${e.title}`} aria-haspopup="menu" onClick={(event) => openMenu(event, e)}>
                  <Icon name="more" size={20} />
                </button>
              </div>
            )}
          </For>
        </div>
      </Hero>
    );
  };

  const AlbumDetail = (q: { a: Item }) => {
    const tracks = () => children().get(q.a.id) ?? [];
    const alignTrackArtwork = createMemo(() => phone() && tracks().some((track) => !!track.poster));
    const [order, setOrder] = createSignal<Item[]>();
    const [useDetected, setUseDetected] = createSignal(false);
    const [dragging, setDragging] = createSignal<string>();
    const [savingOrder, setSavingOrder] = createSignal(false);
    const [orderError, setOrderError] = createSignal("");
    const openOrder = () => {
      setUseDetected(false);
      setOrderError("");
      setOrder([...tracks()]);
    };
    const move = (id: string, to: number) => {
      const draft = [...(order() ?? [])];
      const from = draft.findIndex((track) => track.id === id);
      if (from < 0 || from === to || to < 0 || to >= draft.length) return;
      draft.splice(to, 0, draft.splice(from, 1)[0]!);
      setUseDetected(false);
      setOrder(draft);
    };
    const saveOrder = async () => {
      const draft = order();
      if (!draft || savingOrder()) return;
      setSavingOrder(true);
      setOrderError("");
      try {
        await json(sdk, `/p/media/item/metadata?${new URLSearchParams({ path: props.path, id: q.a.id })}`, {
          track_order: useDetected() ? null : draft.map((track) => track.id),
        });
        await load();
        setOrder(undefined);
      } catch (e) {
        setOrderError(e instanceof Error ? e.message : String(e));
      } finally {
        setSavingOrder(false);
      }
    };
    const openAlbumMenu = (event: MouseEvent) => {
      const actions: MenuEntry[] = [
        { label: "Add to playlist", icon: "addto", onSelect: () => addTo(q.a) },
        { label: "Edit metadata", icon: "edit", onSelect: () => setEditing(q.a) },
      ];
      if (tracks().length > 1) actions.push({ label: "Reorder tracks", icon: "grip", onSelect: openOrder });
      openMenu(event, q.a, undefined, actions);
    };
    const total = () => tracks().reduce((s, t) => s + (t.duration ?? 0), 0);
    const trackPosters = () => {
      const out: string[] = [];
      const seen = new Set<string>();
      for (const t of tracks()) {
        const p = t.poster;
        if (p && !seen.has(p)) { seen.add(p); out.push(p); }
      }
      return out;
    };
    const [posterWidth, setPosterWidth] = createSignal(0);
    const [posterEl, setPosterEl] = createSignal<HTMLDivElement>();
    createEffect(
      () => posterEl(),
      (el) => {
        if (!el) return;
        const ro = new ResizeObserver((entries) => {
          const w = entries[0]?.contentRect.width ?? 0;
          if (w) setPosterWidth(w);
        });
        ro.observe(el);
        return () => ro.disconnect();
      },
    );
    const MIN_TILE = 32;
    const mosaicCols = () => {
      const n = trackPosters().length;
      if (!n) return 0;
      const w = posterWidth() || (window.innerWidth <= 600 ? 76 : 300);
      const maxCols = Math.max(1, Math.floor(w / MIN_TILE));
      let cols = Math.ceil(Math.sqrt(n));
      if (cols > maxCols) cols = maxCols;
      if (cols < 1) cols = 1;
      return cols;
    };
    const mosaicItems = () => {
      const n = trackPosters();
      const cols = mosaicCols();
      const cap = cols * cols;
      return n.slice(0, cap);
    };
    const albumPoster = () => {
      if (q.a.poster) return undefined;
      const items = mosaicItems();
      if (!items.length) return undefined;
      const cols = mosaicCols();
      return (
        <div
          ref={setPosterEl}
          class="md-art-mosaic"
          style={{ "grid-template-columns": `repeat(${cols}, 1fr)` }}
        >
          <For each={items}>
            {(src) => {
              const url = artUrl(sdk, src, 160);
              return url ? <img class="md-art" src={url} alt="" loading="lazy" /> : null;
            }}
          </For>
        </div>
      );
    };
    return (
      <Hero item={q.a} class="mc-album-hero" poster={albumPoster()}>
        <div class="mc-album-heading">
          <div class="md-kicker">Album</div>
          <h1>{q.a.title}</h1>
          <div class="md-meta">
            <Show when={q.a.parent}>
              <button type="button" class="md-link" onClick={() => open(q.a.parent!)}>
                {q.a.artist}
              </button>
            </Show>
            {[q.a.year ? ` · ${q.a.year}` : "", ` · ${tracks().length} tracks · ${runtime(total())}`].join("")}
          </div>
        </div>
        <div class="md-row mc-album-actions">
          <button type="button" class="md-btn primary md-nav md-focus-first" data-play-music onClick={() => playMusic(tracks(), 0)}>
            <Icon name="play" size={18} /> Play
          </button>
          <button type="button" class="md-btn md-nav" data-play-music onClick={() => playMusic(tracks(), 0, true)}>
            <Icon name="shuffle" size={18} /> Shuffle
          </button>
          <Show when={phone()} fallback={<>
            <AddButton item={q.a} />
            <button type="button" class="md-btn md-nav" onClick={() => setEditing(q.a)}><Icon name="edit" size={18} /> Edit metadata</button>
            <Show when={tracks().length > 1}>
              <button type="button" class="md-btn md-nav" onClick={openOrder}><Icon name="grip" size={18} /> Reorder tracks</button>
            </Show>
          </>}>
            <button type="button" class="md-btn md-nav mc-album-menu" aria-label="Album actions" aria-haspopup="menu" onClick={openAlbumMenu}>
              <Icon name="more" size={20} />
            </button>
          </Show>
        </div>
        <Show when={q.a.overview}>{(description) => <p class="md-overview">{description()}</p>}</Show>
        <ol class="md-tracks mc-album-tracks">
          <For each={tracks()}>
            {(t, i) => (
              <li onContextMenu={(e) => openMenu(e, t)}>
                <button type="button" class="md-track md-nav" data-play-music aria-current={selectedSong(t) ? "true" : undefined} onClick={() => playMusic(tracks(), i())}>
                  <span class="md-track-n">{q.a.track_order?.length ? i() + 1 : t.number ?? i() + 1}</span>
                  <Show when={artUrl(sdk, t.poster ?? (alignTrackArtwork() ? q.a.poster : undefined), 96)}
                    fallback={<Show when={alignTrackArtwork()}><span class="mc-track-art mc-track-art-placeholder" aria-hidden="true"><Icon name="note" size={16} /></span></Show>}>
                    {(src) => <img class="mc-track-art" src={src()} alt="" loading="lazy" />}
                  </Show>
                  <span class="md-track-title">
                    <span class="mc-album-track-name">{t.title}</span>
                    <Show when={(t.artist && t.artist !== q.a.artist) || t.matched || t.year}>
                      <span class="md-muted mc-album-track-meta">
                        {[t.artist !== q.a.artist ? t.artist : null, t.matched?.split(":")[0], t.year].filter(Boolean).join(" · ")}
                      </span>
                    </Show>
                  </span>
                  <span class="md-muted mc-album-track-duration">{formatDuration(t.duration)}</span>
                </button>
                <button type="button" class="mc-icon-btn md-nav mc-edit-item" aria-label={`Edit ${t.title}`} onClick={() => setEditing(t)}>
                  <Icon name="edit" size={17} />
                </button>
              </li>
            )}
          </For>
        </ol>
        <Show when={order()}>
          {(draft) => (
            <div class="mc-metadata-overlay">
              <Drawer title="Reorder tracks" onClose={() => { if (!savingOrder()) setOrder(undefined); }}>
                <form class="mc-form" onSubmit={(e) => { e.preventDefault(); void saveOrder(); }}>
                  <ol class="md-tracks mc-album-order">
                    <For each={draft()}>
                      {(track, index) => (
                        <li draggable={savingOrder() ? "false" : "true"} class={{ dragging: dragging() === track.id }}
                          onDragStart={(e) => {
                            setDragging(track.id);
                            if (e.dataTransfer) {
                              e.dataTransfer.effectAllowed = "move";
                              e.dataTransfer.setData("text/plain", track.id);
                            }
                          }}
                          onDragOver={(e) => { if (dragging()) e.preventDefault(); }}
                          onDragEnd={() => setDragging(undefined)}
                          onDrop={(e) => {
                            e.preventDefault();
                            const id = dragging();
                            if (id) move(id, index());
                            setDragging(undefined);
                          }}>
                          <span class="mc-grip" aria-hidden="true"><Icon name="grip" size={18} /></span>
                          <span class="md-track-title">{track.title}</span>
                          <button type="button" class="mc-icon-btn" title="Move up" aria-label={`Move ${track.title} up`} disabled={savingOrder() || index() === 0}
                            onClick={() => move(track.id, index() - 1)}><Icon name="up" size={18} /></button>
                          <button type="button" class="mc-icon-btn" title="Move down" aria-label={`Move ${track.title} down`} disabled={savingOrder() || index() === draft().length - 1}
                            onClick={() => move(track.id, index() + 1)}><Icon name="down" size={18} /></button>
                        </li>
                      )}
                    </For>
                  </ol>
                  <Show when={orderError()}>{(error) => <p class="mc-error" role="alert">{error()}</p>}</Show>
                  <div class="mc-form-actions mc-album-order-actions">
                    <button type="button" class="mc-btn" disabled={savingOrder()} onClick={() => {
                      setOrder([...tracks()].sort(detectedOrder));
                      setUseDetected(true);
                    }}>Use detected order</button>
                    <button type="submit" class="mc-btn primary" disabled={savingOrder()}>{savingOrder() ? "Saving…" : "Save order"}</button>
                  </div>
                </form>
              </Drawer>
            </div>
          )}
        </Show>
      </Hero>
    );
  };

  const ArtistDetail = (q: { a: Item }) => {
    const albums = () => (children().get(q.a.id) ?? []).sort((a, b) => (a.year ?? 0) - (b.year ?? 0));
    return (
      <Hero item={q.a}>
        <div class="md-kicker">Artist</div>
        <h1>{q.a.title}</h1>
        <div class="md-row">
          <button
            type="button"
            class="md-btn primary md-nav md-focus-first"
            data-play-music
            onClick={() => playMusic(albums().flatMap((al) => children().get(al.id) ?? []), 0)}
          >
            <Icon name="play" size={18} /> Play all
          </button>
        </div>
        <div class="md-wall">
          <For each={albums()}>{(al) => <Tile item={al} sub={String(al.year ?? "")} />}</For>
        </div>
      </Hero>
    );
  };

  const albumOf = (t: Item) => byId().get(t.parent ?? "");
  /** What a video is, for subtitle searches and per-show player choices. */
  const subContext = (it: Item): SubContext => {
    if (it.kind === "episode") {
      const season = byId().get(it.parent ?? "");
      const show = byId().get(season?.parent ?? "");
      return { kind: "episode", title: show?.title ?? it.title, year: show?.year, season: season?.number, episode: it.number, scope: `${props.path}#${show?.id ?? it.id}` };
    }
    return { kind: it.kind === "movie" ? "movie" : "video", title: it.title, year: it.year, imdb: it.ids?.imdb, scope: `${props.path}#${it.id}` };
  };

  /** The kind of item a library's walls are made of. */
  const collectionLibraryKind = () => {
    const kind = lib()?.kind;
    return kind === "ebooks" ? "movies" : kind ?? "movies";
  };
  const top = (): Item["kind"] => ({ movies: "movie", tv: "show", music: "album", videos: "video", photos: "photo", games: "game", ebooks: "ebook" } as const)[lib()?.kind ?? "movies"];
  const tops = () => items().filter((i) => i.kind === top());
  const phoneBackdrop = createMemo(() => {
    if (!phone()) return undefined;
    const entries = tops();
    const featured = entries.find((it) => it.backdrop) ?? entries.find((it) => it.poster);
    return featured?.backdrop ?? featured?.poster;
  });
  const background = () => {
    const selected = bg();
    return artUrl(sdk, selected?.backdrop ?? selected?.poster ?? phoneBackdrop(), phone() ? 640 : 1280);
  };
  const watchedAll = (i: Item) => (i.kind === "show" ? episodesOf(i).every((e) => prog(e.id)?.watched) : !!prog(i.id)?.watched);
  const NODES: Record<string, [string, IconName, string][]> = {
    movies: [["home", "home", "Home"], ["genres", "genres", "Genres"], ["az", "az", "Title"], ["year", "year", "Year"], ["unwatched", "unwatched", "Unwatched"], ["recent", "recent", "Recently added"], ["lists", "stack", "Collections"]],
    tv: [["home", "home", "Home"], ["nextup", "nextup", "Next up"], ["az", "shows", "Shows"], ["genres", "genres", "Genres"], ["unwatched", "unwatched", "Unwatched"], ["recent", "recent", "Recently added"], ["lists", "stack", "Collections"]],
    music: [["home", "home", "Home"], ["az", "albums", "Albums"], ["artists", "artists", "Artists"], ["genres", "genres", "Genres"], ["year", "year", "Years"], ["recent", "recent", "Recently added"], ["lists", "queue", "Playlists"]],
    photos: [["home", "image", "Photos"], ["albums", "stack", "Albums"], ["places", "pin", "Places"], ["favourites", "star", "Favourites"], ["people", "people", "People"], ["videos", "clips", "Videos"]],
    videos: [["home", "home", "Timeline"], ["recent", "recent", "Recently added"], ["unwatched", "unwatched", "Unwatched"], ["lists", "queue", "Playlists"]],
    games: [["home", "home", "Home"], ["az", "play", "Games"], ["systems", "tv", "Systems"], ["recent", "recent", "Recently added"], ["lists", "stack", "Collections"]],
    ebooks: [["home", "book", "eBooks"], ["recent", "recent", "Recently added"]],
  };
  const sub = (i: Item) => i.kind === "ebook" ? ebookFormat(i.file ?? "") : (i.kind === "album" ? [i.artist, i.year].filter(Boolean).join(" · ") : String(i.year ?? i.date ?? ""));
  const selectMode = (value: string) => {
    go({ mode: value });
    setBrowseGroup("");
    root.querySelector(".md-body")?.scrollTo(0, 0);
  };
  const searchLibrary = () => {
    const photos = lib()?.kind === "photos";
    selectMode(photos || phone() || lib()?.kind === "ebooks" ? "home" : "az");
    requestAnimationFrame(() => root.querySelector<HTMLInputElement>(photos ? ".ph-find input" : ".md-wall-head input")?.focus());
  };
  const browseTitles: Record<string, string> = { movies: "Movies", tv: "Shows", music: "Albums", videos: "Videos", games: "Games", ebooks: "eBooks" };
  const browseTitle = () => browseTitles[lib()?.kind ?? ""] ?? "Library";
  const PhoneHome = () => (
    <>
      <Show when={top() === "movie"}>
        <Shelf title="Continue watching" items={continueWatching().slice(0, 4)} onClick={(i) => playVideo([i], 0)} />
      </Show>
      <Wall title={browseTitle()} items={tops()} wide={top() === "video"} sub={sub} />
    </>
  );
  const PhoneGroups = () => {
    const byYear = () => mode() === "year";
    const decade = (i: Item) => String(i.year ? Math.floor(i.year / 10) * 10 : 0);
    const groups = () => byYear()
      ? [...new Set(tops().map(decade))].sort((a, b) => Number(b) - Number(a))
      : [...new Set(tops().flatMap((i) => i.genres ?? []))].sort();
    const ungrouped = "__no_genre__";
    const groupTitle = (group: string) => byYear()
      ? (group === "0" ? "Unknown year" : `${group}s`)
      : (group === ungrouped ? "No genre" : capWords(group));
    const matches = () => {
      const group = browseGroup();
      if (!group) return tops();
      return tops().filter((i) => byYear() ? decade(i) === group : group === ungrouped ? !i.genres?.length : i.genres?.includes(group));
    };
    return (
      <>
        <MediaSelect class="mc-mobile-select" label={byYear() ? "Decade" : "Genre"} value={browseGroup()} onChange={setBrowseGroup} options={[{ value: "", label: byYear() ? "All decades" : "All genres" }, ...groups().map((value) => ({ value, label: groupTitle(value) })), ...(!byYear() && tops().some((item) => !item.genres?.length) ? [{ value: ungrouped, label: "No genre" }] : [])]} />
        <Wall title={browseGroup() ? groupTitle(browseGroup()) : browseTitle()} items={matches()} sub={sub} />
      </>
    );
  };
  const ModeView = () => (
    <Switch>
      <Match when={phone() && (mode() === "genres" || mode() === "year")}>
        <PhoneGroups />
      </Match>
      <Match when={mode() === "lists"}>
        <CollectionsShelf sdk={sdk} kind={kindOfLibrary(lib()?.kind)} list={cols()} onOpen={openCollection} onNew={() => setMaking(kindOfLibrary(lib()?.kind))} all />
      </Match>
      <Match when={mode() === "az"}>
        <Wall title={`${NODES[lib()!.kind]!.find((n) => n[0] === "az")?.[2] ?? "All"} · ${tops().length}`} items={tops()} wide={top() === "video"} sub={sub} />
      </Match>
      <Match when={mode() === "recent"}>
        <section class="md-shelf">
          <h2>Recently added</h2>
          <div class={["md-wall", { wide: top() === "video" }]}>
            <For each={[...tops()].sort((a, b) => b.added - a.added)}>{(i) => <Tile item={i} wide={top() === "video"} sub={sub(i)} />}</For>
          </div>
        </section>
      </Match>
      <Match when={mode() === "unwatched"}>
        <section class="md-shelf">
          <h2>Unwatched</h2>
          <div class={["md-wall", { wide: top() === "video" }]}>
            <For each={tops().filter((i) => !watchedAll(i)).sort((a, b) => a.sort.localeCompare(b.sort))}>{(i) => <Tile item={i} wide={top() === "video"} sub={sub(i)} />}</For>
          </div>
        </section>
      </Match>
      <Match when={mode() === "genres"}>
        <For each={[...new Set(tops().flatMap((i) => i.genres ?? []))].sort()}>
          {(g) => <Shelf title={capWords(g)} items={tops().filter((i) => i.genres?.includes(g))} sub={sub} />}
        </For>
        <Shelf title="No genre" items={tops().filter((i) => !i.genres?.length)} sub={sub} />
      </Match>
      <Match when={mode() === "year"}>
        <For each={[...new Set(tops().map((i) => (i.year ? Math.floor(i.year / 10) * 10 : 0)))].sort((a, b) => b - a)}>
          {(d) => <Shelf title={d ? `${d}s` : "Unknown year"} items={tops().filter((i) => (i.year ? Math.floor(i.year / 10) * 10 : 0) === d).sort((a, b) => (a.year ?? 0) - (b.year ?? 0))} sub={sub} />}
        </For>
      </Match>
      <Match when={mode() === "artists"}>
        <Wall title="Artists" items={items().filter((i) => i.kind === "artist")} sub={(a) => `${a.count ?? 0} album${a.count === 1 ? "" : "s"}`} />
      </Match>
      <Match when={mode() === "systems"}>
        <For each={items().filter((i) => i.kind === "system").sort((a, b) => a.title.localeCompare(b.title))}>
          {(system) => <Wall title={`${system.title} · ${system.count ?? 0}`} items={items().filter((i) => i.kind === "game" && i.parent === system.id)} />}
        </For>
      </Match>
      <Match when={mode() === "nextup"}>
        <section class="md-shelf">
          <h2>Next up</h2>
          <Show when={nextUp().length} fallback={<p class="md-muted">Start a show and the next episode waits here.</p>}>
            <div class="md-wall wide">
              <For each={nextUp()}>
                {(n) => (
                  <Tile
                    item={n.ep}
                    wide
                    sub={`${n.show.title} · S${n.ep.disc ?? 1}E${n.ep.number ?? "?"}`}
                    onClick={() => {
                      const eps = episodesOf(n.show);
                      playVideo(eps, eps.findIndex((e) => e.id === n.ep.id));
                    }}
                  />
                )}
              </For>
            </div>
          </Show>
        </section>
      </Match>
    </Switch>
  );

  const LibraryActions = () => (
    <nav class="mc-actions" aria-label="Library actions" onClick={(e) => {
      const menu = e.currentTarget.closest("details");
      if (menu) menu.open = false;
    }}>
      <button type="button" class="mc-action mc-action-search md-nav" title="Search this library" onClick={searchLibrary}>
        <span><Icon name="search" size={24} /></span>Search
      </button>
      <Show when={lib()?.kind !== "photos" && lib()?.kind !== "ebooks"}>
        <button type="button" class="mc-action md-nav" title="Find and download more" onClick={() => setPanel("get")}>
          <span><Icon name="download" size={24} /></span>Get more
        </button>
      </Show>
      <button type="button" class="mc-action md-nav" title="Library settings" onClick={() => setPanel("settings")}>
        <span><Icon name="sources" size={24} /></span>Settings
      </button>
      <button type="button" class="mc-action md-nav" title="Look for new and changed files" onClick={() => void load(true)}>
        <span><Icon name="rescan" size={24} /></span>Rescan
      </button>
      <button
        type="button"
        class="mc-action md-nav"
        title="Full screen, for a TV"
        onClick={() => (document.fullscreenElement ? void document.exitFullscreen() : void root.requestFullscreen().catch(() => {}))}
      >
        <span><Icon name="tvmode" size={24} /></span>TV
      </button>
      <Show when={props.leave}>
        <button type="button" class="mc-action md-nav" title="Back to the files of this folder" onClick={() => props.leave!()}>
          <span><Icon name="files" size={24} /></span>Files
        </button>
      </Show>
    </nav>
  );

  return (
    <div class={`md-app${playingGame() ? " md-game-playing" : ""}`} data-kind={lib()?.kind} data-art-fit={artworkFit()} ref={(e) => (root = e)}>
      <Show when={background()}>
        {(src) => <div class="mc-bg" aria-hidden="true" style={{ "background-image": `url("${src()}")` }} />}
      </Show>
      <Show when={!readingBook()}>
      <header class="mc-top">
        <Show when={inDetail()}>
          <button type="button" class="mc-icon-btn md-nav" onClick={back} title="Back (Backspace)">
            <Icon name="back" size={20} />
          </button>
        </Show>
        <button type="button" class="mc-brand" onClick={() => selectMode("home")} title="Home">
          <span class="mc-kind"><Icon name={({ movies: "film", tv: "tv", music: "music", videos: "clips", photos: "image", games: "play", ebooks: "book" } as Record<string, IconName>)[lib()?.kind ?? ""] ?? "film"} size={32} /></span>
          <span class="mc-brand-title">{lib()?.title ?? props.meta.name}</span>
          <span class="mc-status">
            {data()?.status === "scanning" ? "Scanning…" : lib() ? (lib()!.kind === "photos" ? `${items().filter((i) => i.kind === "photo").length} photos` : `${tops().length} ${({ movies: "films", tv: "shows", music: "albums", videos: "videos", games: "games", ebooks: "eBooks" } as Record<string, string>)[lib()!.kind]}`) : ""}
          </span>
        </button>
        <button type="button" class="mc-icon-btn mc-more-media md-nav" aria-label="Browse media galleries" title="Browse media galleries" aria-expanded={galleryPicker() ? "true" : "false"} onClick={() => setGalleryPicker(true)}>
          <Icon name="galleries" size={23} />
        </button>
        <span class="md-grow" />
        <Show when={phone()} fallback={<LibraryActions />}>
          <Show when={lib()?.kind !== "photos" || mode() !== "home"}>
            <button type="button" class="mc-mobile-action mc-icon-btn md-nav" aria-label="Search library" onClick={searchLibrary}>
              <Icon name="search" size={21} />
            </button>
          </Show>
          <details class="mc-mobile-menu">
            <summary class="mc-mobile-action mc-icon-btn" aria-label="More library actions">
              <Icon name="more" size={21} />
            </summary>
            <LibraryActions />
          </details>
        </Show>
        <div class="mc-clock" aria-label="Time">
          {clock().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}
        </div>
      </header>
      </Show>
      <Show when={galleryPicker()}>
        <GalleryBrowser sdk={sdk} path={props.path} onClose={() => setGalleryPicker(false)} />
      </Show>
      <Show when={!inDetail() && lib()}>
        <Show when={phone()} fallback={
          <nav class="mc-nodes" aria-label="Categories">
            <For each={NODES[lib()!.kind] ?? []}>
              {([m, icon, label]) => (
                <button type="button" class={["mc-node md-nav", { on: mode() === m }]} aria-current={mode() === m ? "page" : undefined} onClick={() => selectMode(m)}>
                  <span class="mc-node-icon"><Icon name={icon} size={38} /></span>
                  <span>{label}</span>
                </button>
              )}
            </For>
          </nav>
        }>
          <div class="mc-mobile-browse">
            <MediaSelect class="mc-mobile-select" label="Browse library" value={mode() === "az" ? "home" : mode()} onChange={selectMode} options={(NODES[lib()!.kind] ?? []).filter(([value]) => value !== "az").map(([value, , label]) => ({ value, label: value === "home" && lib()!.kind !== "photos" ? (lib()!.kind === "videos" ? "All videos" : "Library") : label }))} />
          </div>
        </Show>
      </Show>
      <Show when={lockedFolder()}>
        {(path) => <form class="mc-unlock" onSubmit={unlockGallery}>
          <label>Unlock {path()}
            <input type="password" autocomplete="off" required value={folderPassword()} onInput={(event) => setFolderPassword(event.currentTarget.value)} />
          </label>
          <button class="md-btn primary" type="submit" disabled={unlockBusy()}>Unlock</button>
        </form>}
      </Show>
      <Show when={error()}>
        <p class="md-error">{error()}</p>
      </Show>
      <div class="md-body">
        <Show when={lib()} fallback={<div class="md-empty">{data()?.status === "none" ? "This folder is not a media directory." : "Scanning the folder…"}</div>}>
          <Switch>
            <Match when={lib()!.kind === "photos"}>
              <For each={[`${mode()}|${route().collection ?? ""}|${route().folder ?? "-"}`]}>
                {() => (
                  <PhotosView
                    sdk={sdk}
                    library={lib()!}
                    mode={mode() as PhotoMode}
                    phone={phone()}
                    editing={!!editing()}
                    metadataRevision={metadataRevision()}
                    onEdit={setEditing}
                    onContextMenu={openMenu}
                    cropFor={cropFor}
                    album={route().collection ? { collection: route().collection } : route().folder !== undefined ? { folder: route().folder } : undefined}
                    cols={cols().filter((c) => c.kind === "album")}
                    onCollectionsChanged={() => void loadCols()}
                    onOpenAlbum={(a) => go({ mode: mode(), ...a })}
                    location={route()}
                    onLocation={(fields, replace) => go({ ...route(), ...fields }, replace)}
                    onLocationBack={(fields) => backLocation({ ...route(), ...fields })}
                    onNewAlbum={() => setMaking("album")}
                    onPlayVideo={playVideo}
                  />
                )}
              </For>
            </Match>
            <Match when={lib()?.kind !== "ebooks" && route().collection}>
              {(id) => (
                <For each={[id()]}>
                  {(cid) => (
                    <CollectionPage
                      sdk={sdk}
                      id={cid}
                      library={props.path}
                      libraryTitle={lib()?.title ?? props.meta.name}
                      mediaKind={({ movies: "movie", tv: "show", music: "track", videos: "video", photos: "photo", games: "game" } as const)[collectionLibraryKind()]}
                      libraryItems={items}
                      onPlayMusic={playMusic}
                      selectedSong={selectedSong}
                      metadataRevision={metadataRevision()}
                      onEditItem={setEditing}
                      onPlayVideo={playVideo}
                      onOpenItem={(it) => (it.library === props.path && byId().has(it.id) ? open(it.id) : playVideo([it], 0))}
                      onGone={back}
                      onChanged={() => void loadCols()}
                    />
                  )}
                </For>
              )}
            </Match>
            <Match when={byId().get(route().id ?? "")}>
              {(it) => (
                <Switch>
                  <Match when={it().kind === "movie"}>
                    <MovieDetail m={it()} />
                  </Match>
                  <Match when={it().kind === "show"}>
                    <ShowDetail s={it()} />
                  </Match>
                  <Match when={it().kind === "season"}>
                    <ShowDetail s={byId().get(it().parent!)!} />
                  </Match>
                  <Match when={it().kind === "album"}>
                    <AlbumDetail a={it()} />
                  </Match>
                  <Match when={it().kind === "artist"}>
                    <ArtistDetail a={it()} />
                  </Match>
                  <Match when={it().kind === "episode" || it().kind === "video"}>
                    <MovieDetail m={it()} />
                  </Match>
                  <Match when={it().kind === "game"}>
                    <GameDetail game={it()} />
                  </Match>
                  <Match when={it().kind === "ebook" && it().file} keyed>
                    {(path) => <BookReader sdk={sdk} path={path} title={it().title} onBack={back} position={prog(it().id)?.position} lastPosition={prog(it().id)?.duration} onPage={(position, duration) => saveBook(it(), position, duration)} />}
                  </Match>
                </Switch>
              )}
            </Match>
            <Match when={route().id}>
              <div class="md-empty">This item is no longer in the library. <button type="button" class="md-btn" onClick={back}>Back to library</button></div>
            </Match>
            <Match when={mode() !== "home"}>
              <ModeView />
            </Match>
            <Match when={lib()!.kind === "ebooks"}>
              <Shelf title="Continue reading" items={continueWatching()} sub={sub} />
              <Show when={tops().length}>
                <Wall title="eBooks" items={tops()} sub={sub} />
              </Show>
            </Match>
            <Match when={phone()}>
              <PhoneHome />
            </Match>
            <Match when={lib()!.kind === "movies"}>
              <MoviesHome />
            </Match>
            <Match when={lib()!.kind === "tv"}>
              <TvHome />
            </Match>
            <Match when={lib()!.kind === "music"}>
              <MusicHome />
            </Match>
            <Match when={lib()!.kind === "videos"}>
              <VideosHome />
            </Match>
            <Match when={lib()!.kind === "games"}>
              <GamesHome />
            </Match>
          </Switch>
          <Show when={!items().length && data()?.status === "ready"}>
            <div class="md-empty">{lib()!.kind === "ebooks" ? "No eBooks yet. Add books such as PDF, EPUB or MOBI files to this folder, then Rescan." : "Nothing playable here yet. Add files to this folder, then Rescan."}</div>
          </Show>
        </Show>
      </div>
      <Show when={panel() === "get" && lib()}>
        <GetMore sdk={sdk} library={lib()!} onClose={() => setPanel(undefined)} onDone={() => void load(true)} />
      </Show>
      <Show when={panel() === "sources"}>
        <Sources sdk={sdk} onClose={() => setPanel(undefined)} onChanged={() => {}} />
      </Show>
      <Show when={panel() === "ytdlp"}>
        <Sources sdk={sdk} onlyYtDlp onClose={() => setPanel("settings")} onChanged={() => {}} />
      </Show>
      <Show when={panel() === "settings" && lib()}>
        <Settings sdk={sdk} library={lib()!} artworkFit={artworkFit()} onArtworkFit={saveArtworkFit} onClose={() => setPanel(undefined)} onSources={() => setPanel("sources")} onYtDlp={() => setPanel("ytdlp")} />
      </Show>
      <Show when={adding()}>
        {(a) => <AddTo sdk={sdk} kind={a().kind} library={props.path} refs={a().refs} title={a().title} onClose={() => setAdding(undefined)} onChanged={() => void loadCols()} />}
      </Show>
      <Show when={making()}>
        {(k) => <NewCollection sdk={sdk} kind={k()} gallery={props.path} onClose={() => setMaking(undefined)} onDone={(id) => (void loadCols(), openCollection(id))} />}
      </Show>
      <Show when={editing()}>
        {(item) => <MetadataEditor sdk={sdk} target={{ library: item().library ?? props.path, item: item() }} crop={cropFor(item())} onCrop={(crop) => saveArtworkCrop(item(), crop, item().library ?? props.path)} onClose={() => setEditing(undefined)} onSaved={async () => {
          await load();
          setMetadataRevision((revision) => revision + 1);
          void loadCols();
        }} />}
      </Show>
      <Show when={fixing() && lib()}>
        <FixMatch sdk={sdk} library={lib()!} item={fixing()!} onClose={() => setFixing(undefined)} onDone={() => void load()} />
      </Show>
      <Show when={music()}>
        {(m) => (
          <For each={[m().key]}>
            {() => <MiniPlayer sdk={sdk} library={props.path} queue={m().queue} start={m().start} resumeTime={musicResumeTime()} autoPlay={m().autoplay} onTrackChange={(item) => { if (route().track) selectSong(item, true); }} album={(t) => (t.library && t.library !== props.path ? { ...t, title: t.album ?? "" } : albumOf(t))} onClose={() => {
              clearPlayerState(props.path);
              setMusic(undefined);
            }} />}
          </For>
        )}
      </Show>
      <Show when={video()}>
        {(v) => (
          <VideoPlayer
            sdk={sdk}
            library={props.path}
            queue={v().queue}
            start={v().start}
            autoPlay={v().autoplay}
            resume={videoResumeAt}
            resumePlaying={videoResumePlaying}
            context={subContext}
            onItemChange={(item) => selectClip(item, true)}
            onProgress={setProg}
            onClose={() => {
              clearPlayerState(props.path);
              setVideo(undefined);
            }}
          />
        )}
      </Show>
      <Show when={menu()}>
        {(m) => <ContextMenu x={m().x} y={m().y} items={m().actions ?? menuFor(m().item, m().open)} onClose={() => setMenu(undefined)} />}
      </Show>
      <Show when={cropping()}>
        {(it) => <CropSelection src={artUrl(sdk, it().poster, 1200) ?? ""} title={it().title} initial={cropFor(it())} onClose={() => setCropping(undefined)} onSave={(crop) => { void saveArtworkCrop(it(), crop).catch(() => {}); setCropping(undefined); }} />}
      </Show>
      <Show when={trashing()}>
        {(it) => (
          <div class="mc-scrim" onClick={() => !trashBusy() && setTrashing(undefined)}>
            <div
              class="mc-confirm"
              role="alertdialog"
              aria-modal="true"
              aria-label="Move to the trash"
              tabindex="-1"
              ref={(e) => requestAnimationFrame(() => e.focus())}
              onKeyDown={(e) => {
                if (e.key !== "Escape") return;
                e.preventDefault();
                e.stopPropagation();
                if (!trashBusy()) setTrashing(undefined);
              }}
              onClick={(e) => e.stopPropagation()}
            >
              <h3>Move to the trash?</h3>
              <p>
                “{it().title}” and its file will move to the trash. You can restore it from there until the trash is emptied.
              </p>
              <div class="mc-confirm-actions">
                <button type="button" class="md-btn md-nav" disabled={trashBusy()} onClick={() => setTrashing(undefined)}>
                  Keep
                </button>
                <button type="button" class="md-btn md-nav mc-danger" disabled={trashBusy()} onClick={() => void moveToTrash()}>
                  <Icon name="trash" size={18} /> {trashBusy() ? "Moving…" : "Move to trash"}
                </button>
              </div>
            </div>
          </div>
        )}
      </Show>
    </div>
  );
}
