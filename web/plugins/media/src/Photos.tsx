import { MediaSelect } from "./MediaSelect";
// Photos (doc 19, the fifth kind): a timeline by day, month or year with a
// scrubber, albums (each folder, and hand-made ones), places on a map,
// favourites, and a lightbox with zoom, EXIF and a slideshow. Pictures
// browsers cannot show (HEIC, camera RAW) come as JPEG previews from
// /p/media/art; videos play in our own player.

import { For, Show, createEffect, createMemo, createSignal, onCleanup } from "solid-js";
import type { Sdk } from "@stilla/sdk";
import L from "leaflet";
import leafletCss from "leaflet/dist/leaflet.css?inline";
import { useCss } from "../../shared/live";
import { Icon } from "./Icon";
import { json } from "./Panels";
import { artUrl, formatDuration, type Item, type Library } from "./api";
import { DownloadLink } from "./Download";
import { AddTo, CollectionsShelf, type Collection } from "./Collections";

import type { GalleryLocation } from "./location";
import { MetadataEditor, type CollectionMetadata } from "./Metadata";
import { CroppedArtwork, type CropRect } from "./CropSelection";

export type PhotoMode = "home" | "albums" | "places" | "favourites" | "videos" | "people";
type Zoom = "day" | "month" | "year";

const ROW: Record<Zoom, number> = { day: 220, month: 140, year: 84 };
const THUMB: Record<Zoom, number> = { day: 480, month: 320, year: 200 };

/** Width over height, as shown (EXIF orientations 5–8 turn it). */
export function ratio(it: Item): number {
  const p = it.photo;
  if (!p?.width || !p.height) return 1;
  const r = p.width / p.height;
  return p.orientation && p.orientation >= 5 ? 1 / r : r;
}

const fmtDay = (d: string) => new Date(`${d}T12:00:00`).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short", year: "numeric" });
const fmtMonth = (m: string) => new Date(`${m}-15T12:00:00`).toLocaleDateString(undefined, { month: "long", year: "numeric" });
const fmtTaken = (t: string) =>
  new Date(t.length > 10 ? t : `${t}T12:00:00`).toLocaleString(undefined, { weekday: "long", day: "numeric", month: "long", year: "numeric", hour: t.length > 10 ? "2-digit" : undefined, minute: t.length > 10 ? "2-digit" : undefined });

/** Items grouped by day, month or year, newest first. */
function groups(list: Item[], zoom: Zoom): { key: string; label: string; items: Item[] }[] {
  const len = zoom === "day" ? 10 : zoom === "month" ? 7 : 4;
  const m = new Map<string, Item[]>();
  for (const it of list) {
    const k = (it.date ?? "Undated").slice(0, len);
    const l = m.get(k);
    if (l) l.push(it);
    else m.set(k, [it]);
  }
  return [...m.entries()].map(([key, items]) => ({ key, items, label: key === "Undated" ? key : zoom === "day" ? fmtDay(key) : zoom === "month" ? fmtMonth(key) : key }));
}

/** Rows that fill the width, each picture at its own shape. */
function Justified(p: { sdk: Sdk; items: Item[]; height: number; thumb: number; fav: (it: Item) => boolean; selected: (it: Item) => boolean; selecting: boolean; onOpen: (it: Item) => void; onMenu: (e: MouseEvent | KeyboardEvent, it: Item) => void; onSelect: (it: Item, range: boolean) => void; cropFor: (item: Item) => CropRect | undefined }) {
  return (
    <div class="ph-rows" style={{ "--row": `${p.height}px` }}>
      <For each={p.items}>
        {(it) => (
          <div class={["ph-cell", { on: p.selected(it) }]} style={{ "flex-grow": ratio(it), "--ph-tile-width": `${ratio(it) * p.height}px` }}>
            <button
              type="button"
              class="ph-tile md-nav"
              data-item={it.id}
              title={it.title}
              onContextMenu={(e) => p.onMenu(e, it)}
              onKeyDown={(e) => {
                if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) p.onMenu(e, it);
              }}
              onClick={(e) => (p.selecting || e.ctrlKey || e.metaKey || e.shiftKey ? p.onSelect(it, e.shiftKey) : p.onOpen(it))}
            >
              <Show when={artUrl(p.sdk, it.poster, p.thumb)}>{(src) => <CroppedArtwork src={src()} crop={p.cropFor(it)} />}</Show>
              <Show when={it.kind === "video"}>
                <span class="ph-video">
                  <Icon name="play" size={14} /> {formatDuration(it.duration)}
                </span>
              </Show>
              <Show when={p.fav(it)}>
                <span class="ph-fav" title="Favourite">
                  <Icon name="star" size={16} />
                </span>
              </Show>
            </button>
            <button type="button" class="ph-check" title={p.selected(it) ? "Unselect" : "Select"} aria-pressed={p.selected(it) ? "true" : "false"} onClick={(e) => p.onSelect(it, e.shiftKey)}>
              <Icon name={p.selected(it) ? "check" : "select"} size={20} />
            </button>
          </div>
        )}
      </For>
      <span class="ph-fill" />
    </div>
  );
}

export function PhotosView(p: {
  sdk: Sdk;
  library: Library;
  mode: PhotoMode;
  phone: boolean;
  editing: boolean;
  metadataRevision: number;
  onEdit: (item: Item) => void;
  onContextMenu: (event: MouseEvent | KeyboardEvent, item: Item, open: () => void) => void;
  cropFor: (item: Item) => CropRect | undefined;
  location: GalleryLocation;
  onLocation: (fields: GalleryLocation, replace?: boolean) => void;
  onLocationBack: (fields: GalleryLocation) => void;
  /** A folder album or a hand-made one, when one is open. */
  album?: { folder?: string; collection?: string };
  cols: Collection[];
  onCollectionsChanged: () => void;
  onOpenAlbum: (a: { folder?: string; collection?: string }) => void;
  onNewAlbum: () => void;
  onPlayVideo: (queue: Item[], start: number) => void;
}) {
  const sdk = p.sdk;
  const all = () => p.library.items;
  const [zoom, setZoom] = createSignal<Zoom>("day");
  const [favs, setFavs] = createSignal<Set<string>>(new Set());
  const [sel, setSel] = createSignal<Set<string>>(new Set());
  const [lastSel, setLastSel] = createSignal<string>();
  const [boxSource, setBoxSource] = createSignal<{ list: Item[]; slideshow?: boolean }>();
  const [adding, setAdding] = createSignal<Item[]>();
  const [albumItems, setAlbumItems] = createSignal<{ id: string; collection?: CollectionMetadata & { can_change: boolean }; items: Item[] }>();
  const [editingAlbum, setEditingAlbum] = createSignal(false);

  // What the photos show (AI tags) and who is in them.
  const [tagQ, setTagQ] = createSignal("");
  const [tagHits, setTagHits] = createSignal<Item[]>();
  const [tagCloud, setTagCloud] = createSignal<{ tag: string; count: number }[]>([]);
  const personSheet = () => p.location.personSheet;
  const libPath = p.library.path;
  void json<{ tags: { tag: string; count: number }[] }>(sdk, `/p/media/tags?path=${encodeURIComponent(libPath)}`).then(
    (r) => setTagCloud(r.tags ?? []),
    () => {},
  );
  let tagTimer: ReturnType<typeof setTimeout> | undefined;
  /** Full-text search over the tags and sentences the vision model wrote. */
  const searchTags = (q: string) => {
    setTagQ(q);
    if (tagTimer) clearTimeout(tagTimer);
    if (!q.trim()) {
      setTagHits(undefined);
      return;
    }
    const applyHits = (matches: string[]) => {
      if (tagQ() !== q) return;
      const ids = new Set(matches);
      const term = q.trim().toLowerCase();
      setTagHits(all().filter((item) => {
        const keywords = item.photo?.tags ?? [];
        const description = item.photo?.description ?? "";
        return ids.has(item.id) || keywords.some((word) => word.toLowerCase().includes(term)) || description.toLowerCase().includes(term);
      }));
    };
    tagTimer = setTimeout(() => {
      void json<{ items: string[] }>(sdk, `/p/media/tags/search?path=${encodeURIComponent(libPath)}&q=${encodeURIComponent(q)}`).then(
        (response) => applyHits(response.items ?? []),
        () => applyHits([]),
      );
    }, 220);
  };
  onCleanup(() => tagTimer && clearTimeout(tagTimer));

  void json<{ items: string[] }>(sdk, `/p/media/favourites?path=${encodeURIComponent(p.library.path)}`).then((r) => setFavs(new Set(r.items)), () => {});
  const fav = (it: Item) => favs().has(it.id);
  const toggleFav = async (list: Item[], on?: boolean) => {
    const to = on ?? !list.every(fav);
    const next = new Set(favs());
    for (const it of list) {
      await json(sdk, "/p/media/favourite", { path: it.library ?? p.library.path, item: it.id, on: to });
      if (to) next.add(it.id);
      else next.delete(it.id);
    }
    setFavs(next);
  };

  // What the current page shows.
  const shown = createMemo((): Item[] => {
    if (p.album?.folder !== undefined) return all().filter((i) => i.parent === p.album!.folder || (p.album!.folder === "" && !i.parent));
    if (p.album?.collection) return albumItems()?.id === p.album.collection ? albumItems()!.items : [];
    if (p.mode === "favourites") return all().filter(fav);
    if (p.mode === "videos") return all().filter((i) => i.kind === "video");
    return all().filter((i) => i.kind === "photo");
  });
  const loadAlbum = async (id: string) => {
    try {
      const r = await json<{ collection: CollectionMetadata & { can_change: boolean }; items: Item[] }>(sdk, `/p/media/collection?id=${encodeURIComponent(id)}`);
      setAlbumItems({ id, collection: r.collection, items: r.items });
    } catch {
      setAlbumItems({ id, items: [] });
    }
  };
  createEffect(() => [p.album?.collection, p.metadataRevision] as const, ([id]) => {
    if (id) void loadAlbum(id);
  });

  // --- selection ---------------------------------------------------------
  const selected = (it: Item) => sel().has(it.id);
  const select = (it: Item, range: boolean) => {
    const next = new Set(sel());
    const list = shown();
    const from = range && lastSel() ? list.findIndex((i) => i.id === lastSel()) : -1;
    const to = list.findIndex((i) => i.id === it.id);
    if (from >= 0 && to >= 0) for (const i of list.slice(Math.min(from, to), Math.max(from, to) + 1)) next.add(i.id);
    else if (next.has(it.id)) next.delete(it.id);
    else next.add(it.id);
    setSel(next);
    setLastSel(it.id);
  };
  const selectedItems = () => shown().filter(selected);
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape" && sel().size && !box()) {
      e.preventDefault();
      e.stopPropagation();
      setSel(new Set<string>());
    }
  };
  document.addEventListener("keydown", onKey, true);
  onCleanup(() => document.removeEventListener("keydown", onKey, true));

  // --- timeline + scrubber -------------------------------------------------
  const sections = createMemo(() => groups(shown(), zoom()));
  let scroller: HTMLElement | undefined;
  const [scrub, setScrub] = createSignal<string>();
  /** Months of the timeline, with where they start (0–1) on the scrubber. */
  const marks = createMemo(() => {
    const total = shown().length || 1;
    let at = 0;
    const out: { key: string; year: string; top: number; first: boolean }[] = [];
    let year = "";
    for (const s of groups(shown(), "month")) {
      const y = s.key.slice(0, 4);
      out.push({ key: s.key, year: y, top: at / total, first: y !== year });
      year = y;
      at += s.items.length;
    }
    return out;
  });
  const jump = (e: PointerEvent, bar: HTMLElement) => {
    const r = bar.getBoundingClientRect();
    const f = Math.min(1, Math.max(0, (e.clientY - r.top) / r.height));
    const m = [...marks()].reverse().find((x) => x.top <= f) ?? marks()[0];
    if (!m) return;
    setScrub(m.key === "Undated" ? m.key : fmtMonth(m.key));
    const prefix = zoom() === "year" ? m.key.slice(0, 4) : m.key;
    const target = scroller?.querySelector<HTMLElement>(`[data-section^="${prefix}"]`);
    if (target && scroller) scroller.scrollTop = target.offsetTop - 8;
  };

  // --- lightbox --------------------------------------------------------------
  const libraryOf = (it: Item) => it.library ?? libPath;
  const photoFields = (it: Item): GalleryLocation => ({
    photo: it.id,
    photoLibrary: libraryOf(it) !== libPath ? libraryOf(it) : undefined,
  });
  const openPhoto = (list: Item[], index: number, slideshow = false, replace = false) => {
    const item = list[index];
    if (!item) return;
    setBoxSource({ list, slideshow });
    p.onLocation({ ...photoFields(item), personSheet: undefined }, replace);
  };
  const photoKey = (item: Item) => JSON.stringify([libraryOf(item), item.id]);
  const livePhotos = createMemo(() => new Map([...all(), ...shown()].map((item) => [photoKey(item), item])));
  const box = createMemo(() => {
    if (!p.location.photo) return undefined;
    const current = (it: Item) => it.id === p.location.photo && libraryOf(it) === (p.location.photoLibrary ?? libPath);
    const source = boxSource();
    for (const list of [source?.list, shown(), all()]) {
      if (!list) continue;
      const index = list.findIndex(current);
      if (index >= 0) {
        const snapshot = list === source?.list;
        const entries = snapshot ? list.map((item) => livePhotos().get(photoKey(item)) ?? item) : list;
        return { list: entries, index, slideshow: snapshot && source?.slideshow };
      }
    }
    return undefined;
  });
  const closePhoto = () => {
    setBoxSource(undefined);
    p.onLocationBack({ photo: undefined, photoLibrary: undefined, personSheet: undefined });
  };
  const openAt = (it: Item) => {
    const list = shown();
    if (it.kind === "video") {
      const vids = list.filter((i) => i.kind === "video");
      p.onPlayVideo(vids, vids.findIndex((v) => v.id === it.id));
      return;
    }
    openPhoto(list, list.findIndex((i) => i.id === it.id));
  };

  // --- folders as albums ---------------------------------------------------------
  const folders = createMemo(() => {
    const m = new Map<string, Item[]>();
    for (const it of all()) {
      const k = it.parent ?? "";
      const l = m.get(k);
      if (l) l.push(it);
      else m.set(k, [it]);
    }
    return [...m.entries()].filter(([k]) => k !== "").sort((a, b) => (b[1][0]?.sort ?? "").localeCompare(a[1][0]?.sort ?? ""));
  });

  const folderAlbum = () => p.album?.folder !== undefined ? p.library.folder_albums?.[p.album.folder] : undefined;
  const title = () =>
    p.album?.folder !== undefined
      ? (folderAlbum()?.title ?? p.album.folder.split("/").pop() ?? p.library.title)
      : p.album?.collection
        ? (albumItems()?.collection?.name ?? "Album")
        : p.mode === "favourites"
          ? "Favourites"
          : p.mode === "videos"
            ? "Videos"
            : "";

  const Timeline = () => (
    <div class="ph-timeline">
      <div class="ph-bar">
        <Show when={title()}>
          <h2 class="ph-title">
            {title()}
            <Show when={folderAlbum()}>
              {(album) => <button type="button" class="mc-icon-btn small" aria-label="Edit folder album metadata" onClick={() => p.onEdit(album())}><Icon name="edit" size={16} /></button>}
            </Show>
            <Show when={albumItems()?.collection?.can_change}>
              <button type="button" class="mc-icon-btn small" aria-label="Edit album metadata" onClick={() => setEditingAlbum(true)}><Icon name="edit" size={16} /></button>
            </Show>
          </h2>
        </Show>
        <Show when={folderAlbum()?.overview ?? albumItems()?.collection?.overview}>
          {(description) => <p class="ph-album-description md-muted">{description()}</p>}
        </Show>
        <span class="ph-count md-muted">
          {shown().length} item{shown().length === 1 ? "" : "s"}
        </span>
        <span class="md-grow" />
        <Show when={p.album || shown().length > 1}>
          <button type="button" class="ph-slideshow md-btn md-nav" aria-label="Slideshow" disabled={!shown().some((i) => i.kind === "photo")} onClick={() => openPhoto(shown().filter((i) => i.kind === "photo"), 0, true)}>
            <Icon name="slideshow" size={18} /> <span>Slideshow</span>
          </button>
        </Show>
        <div class="ph-find">
          <input
            type="search"
            placeholder="Search photos"
            value={tagQ()}
            onInput={(e) => searchTags(e.currentTarget.value)}
            aria-label="Search tags and descriptions of the photos"
          />
          <Show when={tagQ()}>
            <button type="button" class="ph-find-clear" title="Clear the search" onClick={() => searchTags("")}>
              ×
            </button>
          </Show>
        </div>
        <Show when={p.phone} fallback={
          <div class="mc-seg ph-zoom" role="radiogroup" aria-label="Group by">
            <For each={["day", "month", "year"] as Zoom[]}>
              {(z) => (
                <button type="button" role="radio" aria-checked={zoom() === z ? "true" : "false"} class={{ on: zoom() === z }} onClick={() => setZoom(z)}>
                  {z === "day" ? "Days" : z === "month" ? "Months" : "Years"}
                </button>
              )}
            </For>
          </div>
        }>
          <MediaSelect class="ph-group-picker" label="Group photos by" value={zoom()} onChange={(value) => setZoom(value as Zoom)} options={[{ value: "day", label: "Days" }, { value: "month", label: "Months" }, { value: "year", label: "Years" }]} />
        </Show>
      </div>
      <Show when={tagHits()}>
        {(hits) => (
          <section class="md-shelf ph-hits">
            <h2>
              What's in the photos <span class="md-muted">· “{tagQ()}” · {hits().length}</span>
            </h2>
            <Show
              when={hits().length}
              fallback={
                <p class="md-empty">
                  Nothing tagged with that yet. Tagging runs in the background after a scan; configure the model under Settings.
                </p>
              }
            >
              <div class="md-wall">
                <For each={hits()}>
                  {(x, n) => (
                    <button type="button" class="md-tile md-nav" onClick={() => openPhoto(hits(), n())}
                      onContextMenu={(event) => p.onContextMenu(event, x, () => openPhoto(hits(), n()))}>
                      <div class="md-tile-art">
                        <Show when={artUrl(sdk, x.poster, 320)}>{(src) => <img class="md-art" src={src()} alt="" loading="lazy" />}</Show>
                      </div>
                      <div class="md-tile-title">{x.title}</div>
                    </button>
                  )}
                </For>
              </div>
            </Show>
            <Show when={tagCloud().length}>
              <div class="ph-cloud">
                <For each={tagCloud().slice(0, 24)}>
                  {(t) => (
                    <button type="button" class="ph-tag" onClick={() => searchTags(t.tag)}>
                      {t.tag} <span class="md-muted">{t.count}</span>
                    </button>
                  )}
                </For>
              </div>
            </Show>
          </section>
        )}
      </Show>
      <Show when={shown().length} fallback={<p class="md-empty">{p.mode === "favourites" && !p.album ? "Star a photo to see it here." : "No photos here yet."}</p>}>
        <div class="ph-scroll" ref={(el) => (scroller = el)}>
          <For each={sections()}>
            {(s) => (
              <section class="ph-section" data-section={s.key} style={{
                "contain-intrinsic-size": p.phone
                  ? `auto calc(${s.items.length === 1 ? 63 : Math.ceil(s.items.length / 2) * 47}vw + 44px)`
                  : `auto ${Math.ceil(s.items.length / 5) * ROW[zoom()]}px`,
              }}>
                <h3>
                  <button type="button" class="ph-day-check" title="Select the whole day" onClick={() => setSel(new Set([...sel(), ...s.items.map((i) => i.id)]))}>
                    <Icon name="select" size={18} />
                  </button>
                  {s.label}
                  <Show when={zoom() !== "day"}>
                    <span class="md-muted"> · {s.items.length}</span>
                  </Show>
                </h3>
                <Justified sdk={sdk} items={s.items} height={ROW[zoom()]} thumb={p.phone ? (s.items.length === 1 ? 800 : 480) : THUMB[zoom()]} fav={fav} selected={selected} selecting={sel().size > 0} onOpen={openAt} onMenu={(event, item) => p.onContextMenu(event, item, () => openAt(item))} onSelect={select} cropFor={p.cropFor} />
              </section>
            )}
          </For>
        </div>
        <Show when={marks().length > 1}>
          <div
            class="ph-scrubber"
            role="slider"
            aria-label="Jump to a date"
            aria-valuetext={scrub()}
            onPointerDown={(e) => {
              const bar = e.currentTarget;
              bar.setPointerCapture(e.pointerId);
              jump(e, bar);
              const move = (ev: PointerEvent) => jump(ev, bar);
              const up = () => {
                bar.removeEventListener("pointermove", move);
                setTimeout(() => setScrub(undefined), 600);
              };
              bar.addEventListener("pointermove", move);
              bar.addEventListener("pointerup", up, { once: true });
            }}
          >
            <For each={marks().filter((m) => m.first)}>{(m) => <span class="ph-year" style={{ top: `${m.top * 100}%` }}>{m.year}</span>}</For>
            <Show when={scrub()}>
              <span class="ph-scrub-label">{scrub()}</span>
            </Show>
          </div>
        </Show>
      </Show>
    </div>
  );

  return (
    <div class="ph">
      <Show
        when={p.mode === "albums" && !p.album}
        fallback={
          <Show when={p.mode === "places" && !p.album} fallback={
            <Show when={p.mode === "people" && !p.album} fallback={<Timeline />}>
              <People sdk={sdk} library={p.library.path} items={all()} person={p.location.person}
                onPerson={(person) => p.onLocation({ person })} onOpen={openPhoto} />
            </Show>
          }>
            <Places sdk={sdk} items={all()} onOpen={openPhoto} />
          </Show>
        }
      >
        <CollectionsShelf sdk={sdk} kind="album" list={p.cols} onOpen={(id) => p.onOpenAlbum({ collection: id })} onNew={p.onNewAlbum} all />
        <section class="md-shelf">
          <h2>Folders</h2>
          <div class="md-wall">
            <For each={folders()} fallback={<p class="md-muted">Folders inside this one show here, each as an album.</p>}>
              {([f, list]) => (
                <button type="button" class="md-tile md-nav mc-coll-tile" onClick={() => p.onOpenAlbum({ folder: f })} title={f}>
                  <div class="md-tile-art">
                    <div class="mc-mosaic n1">
                      <Show when={artUrl(sdk, p.library.folder_albums?.[f]?.poster ?? (list.find((i) => i.kind === "photo") ?? list[0])?.poster, 360)} fallback={<span class="mc-mosaic-icon"><Icon name="folder" size={40} /></span>}>
                        {(src) => <img src={src()} alt="" loading="lazy" />}
                      </Show>
                    </div>
                  </div>
                  <div class="md-tile-title">{p.library.folder_albums?.[f]?.title ?? f.split("/").pop()}</div>
                  <div class="md-tile-sub">
                    {list.length} item{list.length === 1 ? "" : "s"}
                  </div>
                </button>
              )}
            </For>
          </div>
        </section>
      </Show>

      <Show when={sel().size}>
        <div class="ph-selbar" role="toolbar" aria-label="Selection">
          <button type="button" class="mc-icon-btn" title="Clear the selection (Esc)" onClick={() => setSel(new Set<string>())}>
            <Icon name="close" size={18} />
          </button>
          <b>{sel().size} selected</b>
          <span class="md-grow" />
          <button type="button" class="md-btn md-nav" onClick={() => setAdding(selectedItems())}>
            <Icon name="addto" size={18} /> Add to album
          </button>
          <button type="button" class="md-btn md-nav" onClick={() => void toggleFav(selectedItems())}>
            <Icon name="star" size={18} /> {selectedItems().every(fav) ? "Unfavourite" : "Favourite"}
          </button>
          <Show when={p.album?.collection}>
            <button
              type="button"
              class="md-btn md-nav"
              onClick={async () => {
                await json(sdk, "/p/media/collection/remove", { id: p.album!.collection, items: selectedItems().map((i) => ({ library: i.library ?? p.library.path, item: i.id })) });
                setSel(new Set<string>());
                await loadAlbum(p.album!.collection!);
                p.onCollectionsChanged();
              }}
            >
              <Icon name="close" size={18} /> Take out of album
            </button>
          </Show>
        </div>
      </Show>

      <Show when={box()}>
        {(b) => (
          <Lightbox
            sdk={sdk}
            list={b().list}
            library={libPath}
            index={b().index}
            onNavigate={(item) => p.onLocation(photoFields(item), true)}
            slideshow={b().slideshow}
            editing={p.editing}
            onEdit={p.onEdit}
            fav={fav}
            onFav={(it) => void toggleFav([it])}
            onAdd={(it) => setAdding([it])}
            onPlayVideo={(it) => p.onPlayVideo([it], 0)}
            onClose={closePhoto}
            onPerson={(id) => p.onLocation({ personSheet: id })}
            onTag={(t) => {
              closePhoto();
              searchTags(t);
            }}
          />
        )}
      </Show>
      <Show when={personSheet()}>
        {(id) => (
          <PersonSheet
            sdk={sdk}
            library={libPath}
            person={id()}
            items={all()}
            onClose={() => p.onLocationBack({ personSheet: undefined })}
            onOpen={(list, index) => openPhoto(list, index, false, true)}
          />
        )}
      </Show>
      <Show when={editingAlbum() && albumItems()?.collection}>
        {(collection) => <MetadataEditor sdk={sdk} target={{ collection: collection() }} onClose={() => setEditingAlbum(false)} onSaved={async () => {
          await loadAlbum(collection().id);
          p.onCollectionsChanged();
        }} />}
      </Show>
      <Show when={adding()}>
        {(list) => (
          <AddTo
            sdk={sdk}
            kind="album"
            library={p.library.path}
            refs={list().map((i) => ({ library: i.library ?? p.library.path, item: i.id }))}
            title={list().length === 1 ? list()[0]!.title : `${list().length} items`}
            onClose={() => setAdding(undefined)}
            onChanged={() => {
              setSel(new Set<string>());
              p.onCollectionsChanged();
              if (p.album?.collection) void loadAlbum(p.album.collection);
            }}
          />
        )}
      </Show>
    </div>
  );
}

/** One picture at a time: zoom (wheel, pinch, double-click, + / −), pan,
 * ←/→, EXIF (i), favourite (f), slideshow. */
function Lightbox(p: {
  sdk: Sdk;
  list: Item[];
  /** The library these photos come from, for people and tags lookups. */
  library: string;
  index: number;
  onNavigate: (item: Item) => void;
  slideshow?: boolean;
  editing: boolean;
  onEdit: (item: Item) => void;
  fav: (it: Item) => boolean;
  onFav: (it: Item) => void;
  onAdd: (it: Item) => void;
  onPlayVideo: (it: Item) => void;
  onClose: () => void;
  /** Open the group of photos of a person seen here. */
  onPerson?: (id: string) => void;
  /** Search the library for a word the model put on this photo. */
  onTag?: (tag: string) => void;
}) {
  const i = () => p.index;
  const [info, setInfo] = createSignal(false);
  const [scale, setScale] = createSignal(1);
  const [pan, setPan] = createSignal<[number, number]>([0, 0]);
  const [playing, setPlaying] = createSignal(!!p.slideshow);
  const [who, setWho] = createSignal<{ id: string; name?: string | null; bbox?: number[] }[]>([]);
  const [seen, setSeen] = createSignal<{ tags: string[]; description: string; model?: string }>();
  const it = () => p.list[i()]!;
  let disposed = false;
  onCleanup(() => { disposed = true; });
  const description = () => it().photo?.description ?? seen()?.description;
  const photoTags = () => it().photo?.tags ?? seen()?.tags ?? [];
  // The people in the picture and what the model saw in it, for the details
  // panel. Fetched again when the shown picture changes.
  createEffect(
    () => it(),
    (cur) => {
      setScale(1);
      setPan([0, 0]);
      const lib = cur.library ?? p.library;
      setWho([]);
      setSeen(undefined);
      if (!lib) return;
      const qs = `path=${encodeURIComponent(lib)}&item=${encodeURIComponent(cur.id)}`;
      void json<{ people: { id: string; name?: string | null; bbox?: number[] }[] }>(p.sdk, `/p/media/people/of?${qs}`).then(
        (r) => !disposed && it().id === cur.id && setWho(r.people ?? []),
        () => {},
      );
      void json<{ tags: string[]; description: string; model?: string }>(p.sdk, `/p/media/tags?${qs}`).then(
        (r) => !disposed && it().id === cur.id && setSeen(r),
        () => {},
      );
    },
  );

  const go = (d: number) => {
    const n = (i() + d + p.list.length) % p.list.length;
    p.onNavigate(p.list[n]!);
    // Warm the next picture.
    const next = p.list[(n + d + p.list.length) % p.list.length];
    if (next) new Image().src = full(next);
  };
  const full = (x: Item) => {
    const src = x.source_art ?? x.poster;
    return src && !src.includes(":") && x.file ? p.sdk.client.rawUrl(x.file) : artUrl(p.sdk, src, 2000) ?? "";
  };
  const zoomBy = (f: number, cx = 0, cy = 0) => {
    const s = Math.min(8, Math.max(1, scale() * f));
    const k = s / scale();
    const [x, y] = pan();
    setPan(s === 1 ? [0, 0] : [cx - (cx - x) * k, cy - (cy - y) * k]);
    setScale(s);
  };
  const timer = setInterval(() => playing() && go(1), 5000);
  onCleanup(() => clearInterval(timer));
  const onKey = (e: KeyboardEvent) => {
    if (p.editing) return;
    const k = e.key;
    if (k === "Escape" || k === "Backspace") p.onClose();
    else if (k === "ArrowRight") go(1);
    else if (k === "ArrowLeft") go(-1);
    else if (k === "i") setInfo(!info());
    else if (k === "f") p.onFav(it());
    else if (k === "+" || k === "=") zoomBy(1.5);
    else if (k === "-") zoomBy(1 / 1.5);
    else if (k === " ") setPlaying(!playing());
    else return;
    e.preventDefault();
    e.stopPropagation();
  };
  document.addEventListener("keydown", onKey, true);
  onCleanup(() => document.removeEventListener("keydown", onKey, true));
  // Pointers: drag pans when zoomed (else swipes), two fingers pinch.
  const pointers = new Map<number, [number, number]>();
  let pinch = 0;
  let swipe: number | undefined;
  let stage!: HTMLDivElement;
  const centre = (x: number, y: number): [number, number] => {
    const r = stage.getBoundingClientRect();
    return [x - r.left - r.width / 2, y - r.top - r.height / 2];
  };
  const p2 = () => [...pointers.values()];
  const dist = () => {
    const [a, b] = p2();
    return a && b ? Math.hypot(a[0] - b[0], a[1] - b[1]) : 0;
  };
  const photo = () => it().photo;
  const line = () => [photo()?.aperture, photo()?.exposure, photo()?.iso ? `ISO ${photo()!.iso}` : "", photo()?.focal].filter(Boolean).join(" · ");
  const mp = () => (photo()?.width && photo()?.height ? `${photo()!.width} × ${photo()!.height} · ${((photo()!.width! * photo()!.height!) / 1e6).toFixed(1)} MP` : "");
  return (
    <div class="ph-box" role="dialog" aria-label={it().title}>
      <div
        class="ph-stage"
        ref={(e) => (stage = e)}
        onWheel={(e) => {
          e.preventDefault();
          zoomBy(e.deltaY < 0 ? 1.15 : 1 / 1.15, ...centre(e.clientX, e.clientY));
        }}
        onDblClick={(e) => (scale() > 1 ? (setScale(1), setPan([0, 0])) : zoomBy(2.5, ...centre(e.clientX, e.clientY)))}
        onPointerDown={(e) => {
          (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
          pointers.set(e.pointerId, [e.clientX, e.clientY]);
          pinch = dist();
          swipe = pointers.size === 1 && scale() === 1 ? e.clientX : undefined;
        }}
        onPointerMove={(e) => {
          const prev = pointers.get(e.pointerId);
          if (!prev) return;
          pointers.set(e.pointerId, [e.clientX, e.clientY]);
          if (pointers.size === 2) {
            const d = dist();
            if (pinch) {
              const [a, b] = p2();
              zoomBy(d / pinch, ...centre((a![0] + b![0]) / 2, (a![1] + b![1]) / 2));
            }
            pinch = d;
          } else if (scale() > 1) {
            const [x, y] = pan();
            setPan([x + e.clientX - prev[0], y + e.clientY - prev[1]]);
          }
        }}
        onPointerUp={(e) => {
          pointers.delete(e.pointerId);
          if (swipe !== undefined && pointers.size === 0) {
            const dx = e.clientX - swipe;
            if (Math.abs(dx) > 60) go(dx < 0 ? 1 : -1);
          }
          swipe = undefined;
          pinch = 0;
        }}
      >
        <For each={[it()]}>
          {(x) => (
            <img
              class="ph-img"
              src={full(x)}
              alt={x.title}
              draggable={false}
              style={{ transform: `translate(${pan()[0]}px, ${pan()[1]}px) scale(${scale()})`, cursor: scale() > 1 ? "grab" : "zoom-in" }}
            />
          )}
        </For>
      </div>
      <header class="ph-box-top">
        <button type="button" class="mc-icon-btn" title="Close (Esc)" onClick={() => p.onClose()}>
          <Icon name="back" size={20} />
        </button>
        <span class="ph-box-title">
          {photo()?.taken || it().date ? fmtTaken(photo()?.taken ?? it().date!) : it().title}
          <span class="md-muted">
            {" "}
            · {i() + 1} / {p.list.length}
          </span>
        </span>
        <span class="md-grow" />
        <button type="button" class={["mc-icon-btn", { on: playing() }]} title={playing() ? "Stop the slideshow (Space)" : "Slideshow (Space)"} onClick={() => setPlaying(!playing())}>
          <Icon name={playing() ? "pause" : "slideshow"} size={20} />
        </button>
        <button type="button" class="mc-icon-btn" title="Zoom out (−)" disabled={scale() <= 1} onClick={() => zoomBy(1 / 1.5)}>
          <Icon name="zoomout" size={20} />
        </button>
        <button type="button" class="mc-icon-btn" title="Zoom in (+)" onClick={() => zoomBy(1.5)}>
          <Icon name="zoomin" size={20} />
        </button>
        <button type="button" class={["mc-icon-btn", { on: p.fav(it()) }]} title={p.fav(it()) ? "Unfavourite (f)" : "Favourite (f)"} aria-pressed={p.fav(it()) ? "true" : "false"} onClick={() => p.onFav(it())}>
          <Icon name="star" size={20} />
        </button>
        <button type="button" class="mc-icon-btn" title="Edit photo metadata" onClick={() => { setPlaying(false); p.onEdit(it()); }}>
          <Icon name="edit" size={20} />
        </button>
        <button type="button" class="mc-icon-btn" title="Add to album" onClick={() => p.onAdd(it())}>
          <Icon name="addto" size={20} />
        </button>
        <DownloadLink sdk={p.sdk} item={it()} class="mc-icon-btn" compact />
        <button type="button" class={["mc-icon-btn", { on: info() }]} title="Information (i)" aria-pressed={info() ? "true" : "false"} onClick={() => setInfo(!info())}>
          <Icon name="info" size={20} />
        </button>
      </header>
      <Show when={p.list.length > 1}>
        <button type="button" class="ph-nav prev" title="Previous (←)" onClick={() => go(-1)}>
          <Icon name="back" size={26} />
        </button>
        <button type="button" class="ph-nav next" title="Next (→)" onClick={() => go(1)}>
          <Icon name="back" size={26} />
        </button>
      </Show>
      <Show when={info()}>
        <aside class="ph-info" aria-label="Information">
          <h3>Details</h3>
          <Show when={it().overview}>{(description) => <p>{description()}</p>}</Show>
          <dl>
            <Show when={photo()?.taken ?? it().date}>
              <dt>Taken</dt>
              <dd>{fmtTaken(photo()?.taken ?? it().date!)}</dd>
            </Show>
            <Show when={photo()?.camera}>
              <dt>Camera</dt>
              <dd>
                {photo()!.camera}
                <Show when={photo()?.lens}>
                  <br />
                  <span class="md-muted">{photo()!.lens}</span>
                </Show>
                <Show when={line()}>
                  <br />
                  <span class="md-muted">{line()}</span>
                </Show>
              </dd>
            </Show>
            <Show when={photo()?.program}>
              <dt>Mode</dt>
              <dd>{photo()!.program}</dd>
            </Show>
            <Show when={photo()?.metering}>
              <dt>Metering</dt>
              <dd>{photo()!.metering}</dd>
            </Show>
            <Show when={photo()?.white_balance}>
              <dt>White balance</dt>
              <dd>{photo()!.white_balance}</dd>
            </Show>
            <Show when={photo()?.flash}>
              <dt>Flash</dt>
              <dd>{photo()!.flash}</dd>
            </Show>
            <dt>File</dt>
            <dd>
              {it().file?.split("/").pop()}
              <Show when={mp()}>
                <br />
                <span class="md-muted">{mp()}</span>
              </Show>
            </dd>
            <Show when={photo()?.artist}>
              <dt>Photographer</dt>
              <dd>{photo()!.artist}</dd>
            </Show>
            <Show when={photo()?.software}>
              <dt>Software</dt>
              <dd>{photo()!.software}</dd>
            </Show>
            <Show when={photo()?.copyright}>
              <dt>Copyright</dt>
              <dd>{photo()!.copyright}</dd>
            </Show>
            <Show when={photo()?.gps}>
              {(g) => (
                <>
                  <dt>Place</dt>
                  <dd>
                    {g()[0].toFixed(5)}, {g()[1].toFixed(5)}
                    <br />
                    <a class="md-link" href={`https://www.openstreetmap.org/?mlat=${g()[0]}&mlon=${g()[1]}#map=15/${g()[0]}/${g()[1]}`} target="_blank" rel="noopener noreferrer">
                      Open in OpenStreetMap
                    </a>
                  </dd>
                </>
              )}
            </Show>
          </dl>
          <Show when={who().length}>
            <h4 class="ph-info-head">In this photo</h4>
            <div class="ph-people">
              <For each={who()}>
                {(person) => (
                  <button
                    type="button"
                    class="ph-person"
                    title="See every photo of this person"
                    onClick={() => {
                      p.onPerson?.(person.id);
                      p.onClose();
                    }}
                  >
                    <Icon name="people" size={15} />
                    {person.name || "Unnamed person"}
                  </button>
                )}
              </For>
            </div>
            <p class="md-muted mc-small">Open a person to see their photos, or name them under People → Tag & fix.</p>
          </Show>
          <Show when={photoTags().length}>
            <h4 class="ph-info-head">Seen in this photo</h4>
            <div class="ph-tags">
              <For each={photoTags()}>
                {(tag) => (
                  <button type="button" class="ph-tag" title="Find every photo with this tag" onClick={() => p.onTag?.(tag)}>
                    #{tag}
                  </button>
                )}
              </For>
            </div>
          </Show>
          <Show when={description()}>{(text) => <p class="md-muted mc-small">{text()}</p>}</Show>
          <a class="md-btn" href={p.sdk.client.rawUrl(it().file!, true)}>
            <Icon name="download" size={18} /> Download original
          </a>
        </aside>
      </Show>
    </div>
  );
}

/** One person's photos, opened from the details panel of a photo. */
function PersonSheet(p: {
  sdk: Sdk;
  library: string;
  person: string;
  items: Item[];
  onClose: () => void;
  onOpen: (list: Item[], index: number) => void;
}) {
  const [person, setPerson] = createSignal<Person>();
  createEffect(
    () => p.person,
    (id) => {
      void json<{ people: Person[] }>(p.sdk, `/p/media/people?path=${encodeURIComponent(p.library)}`).then(
        (r) => setPerson((r.people ?? []).find((x) => x.id === id)),
        () => {},
      );
    },
  );
  const photos = () => (person()?.photos ?? []).map((id) => p.items.find((x) => x.id === id)).filter(Boolean) as Item[];
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      p.onClose();
    }
  };
  document.addEventListener("keydown", onKey, true);
  onCleanup(() => document.removeEventListener("keydown", onKey, true));
  return (
    <div class="ppl-sheet" role="dialog" aria-label="Photos of a person">
      <header class="ppl-sheet-top">
        <button type="button" class="mc-icon-btn" title="Close (Esc)" onClick={() => p.onClose()}>
          <Icon name="back" size={20} />
        </button>
        <span class="ppl-sheet-name">{person()?.name || "Unnamed person"}</span>
        <span class="md-muted">{photos().length} photos</span>
      </header>
      <div class="ppl-sheet-body">
        <Show when={photos().length} fallback={<p class="md-empty">This person has no photos any more.</p>}>
          <div class="md-wall">
            <For each={photos()}>
              {(it, n) => (
                <button type="button" class="md-tile md-nav" onClick={() => p.onOpen(photos(), n())}>
                  <div class="md-tile-art">
                    <Show when={artUrl(p.sdk, it.poster, 480)}>{(src) => <img class="md-art" src={src()} alt="" loading="lazy" />}</Show>
                  </div>
                  <div class="md-tile-title">{it.title}</div>
                </button>
              )}
            </For>
          </div>
        </Show>
      </div>
    </div>
  );
}

/** People: photos grouped by the face that appears in them (InsightFace /
 * ArcFace clusters). Two screens, the way a photo app does it:
 *
 * - "People" browses the groups, one card per person, the way they were.
 * - "Tag & fix" walks the unnamed groups one at a time, showing the photo
 *   with the face in question outlined and asking who it is. It is also
 *   where names and wrong tags get fixed: merge, rename, untag, forget.
 */
type Person = {
  id: string;
  name?: string | null;
  photos: string[];
  /** The face the user picked as this person's picture, if any. */
  avatar?: { item: string; bbox?: number[] } | null;
  /** Every face found for this person, for picking an avatar. */
  faces: { item: string; bbox?: number[] }[];
  /** Some photos with the box of this person's face, for avatars and for
   * pointing at exactly who the question is about. */
  covers: { item: string; bbox?: number[] }[];
};

const hasBox = (f?: { bbox?: number[] } | null) => !!f && Array.isArray(f.bbox) && f.bbox.length === 4;

const faceOf = (pe: Person) => (hasBox(pe.avatar) ? pe.avatar! : (pe.covers.find(hasBox) ?? pe.covers[0]));

/** Zoom a photo onto one face, centred in a square. Pinning
 * `object-position` to the face's centre puts that centre at the same
 * fraction of the box; scaling about it and shifting to the middle crops
 * exactly the face, and the shift is clamped so no empty edge shows. */
const faceStyle = (bbox?: number[]) => {
  if (!hasBox({ bbox })) return undefined;
  const [x, y, w, h] = bbox as [number, number, number, number];
  const cx = x + w / 2;
  const cy = y + h / 2;
  const k = Math.min(8, Math.max(1, 0.62 / Math.max(w, h, 0.02)));
  const tx = Math.min(0.5 - cx, (k - 1) * cx);
  const ty = Math.min(0.5 - cy, (k - 1) * cy);
  return {
    "object-position": `${cx * 100}% ${cy * 100}%`,
    "transform-origin": `${cx * 100}% ${cy * 100}%`,
    transform: `translate(${tx * 100}%, ${ty * 100}%) scale(${k})`,
  };
};

function People(p: {
  sdk: Sdk;
  library: string;
  items: Item[];
  person?: string;
  onPerson: (id: string) => void;
  onOpen: (list: Item[], index: number) => void;
}) {
  const byId = new Map(p.items.map((i) => [i.id, i]));
  const [people, setPeople] = createSignal<Person[]>([]);
  const [view, setView] = createSignal<"browse" | "tag">("browse");
  const [tagPerson, setTagPerson] = createSignal<string>();
  const selected = () => {
    const id = view() === "tag" ? tagPerson() ?? p.person : p.person;
    return people().find((person) => person.id === id)?.id ?? people()[0]?.id;
  };
  const setSelected = (id?: string) => {
    if (view() === "tag") setTagPerson(id);
    else if (id) p.onPerson(id);
  };
  const [names, setNames] = createSignal<Record<string, string>>({});
  const [filter, setFilter] = createSignal("");
  const [who, setWho] = createSignal("");
  const [mergeTo, setMergeTo] = createSignal("");
  const [coverAt, setCoverAt] = createSignal(0);
  const [avatarFor, setAvatarFor] = createSignal<string>();
  const [loaded, setLoaded] = createSignal(false);
  const [busy, setBusy] = createSignal(false);


  const apply = (r: { people?: Person[] }) => {
    const list = (r.people ?? []).map((pe) => ({ ...pe, covers: pe.covers ?? [] }));
    setPeople(list);
    const n: Record<string, string> = {};
    for (const pe of list) n[pe.id] = pe.name ?? "";
    setNames(n);
    setLoaded(true);
    if (!list.some((pe) => pe.id === tagPerson())) setTagPerson(undefined);
  };
  const load = async () => {
    try {
      apply(await json<{ people: Person[] }>(p.sdk, `/p/media/people?path=${encodeURIComponent(p.library)}`));
    } catch {
      setPeople([]);
      setLoaded(true);
    }
  };
  void load();

  const label = (pe: Person, i?: number) => pe.name || (i === undefined ? "Unnamed person" : `Unnamed person ${i + 1}`);
  const unnamed = () => people().filter((pe) => !pe.name);
  const named = () => people().filter((pe) => pe.name);
  const visible = () => {
    const q = filter().trim().toLowerCase();
    return q ? people().filter((pe) => (pe.name ?? "").toLowerCase().includes(q)) : people();
  };
  const assigned = () => new Set(people().flatMap((pe) => pe.photos));
  const untagged = () => p.items.filter((it) => it.kind === "photo" && !assigned().has(it.id));
  const selPerson = () => people().find((pe) => pe.id === selected());
  const selIndex = () => people().findIndex((pe) => pe.id === selected());
  const currentCover = (pe: Person) => pe.covers[coverAt() % Math.max(1, pe.covers.length)] ?? faceOf(pe);
  const art = (item: string | undefined, size = 320) => artUrl(p.sdk, (byId.get(item ?? "")?.source_art ?? byId.get(item ?? "")?.poster) ?? (item?.startsWith("embedded:") || item?.startsWith("raw:") ? item : undefined), size);
  const itemOf = (id: string) => byId.get(id);

  const run = async (fn: () => Promise<unknown>, after?: () => void) => {
    if (busy()) return;
    setBusy(true);
    try {
      await fn();
      after?.();
    } finally {
      setBusy(false);
    }
  };
  const saveName = (id: string, name?: string) =>
    run(async () => {
      const value = (name ?? names()[id] ?? "").trim();
      apply(await json<{ people: Person[] }>(p.sdk, "/p/media/people/name", { path: p.library, person: id, name: value }));
      if (value && view() === "tag") {
        // Naming someone advances to the next group still waiting.
        const left = unnamed().filter((pe) => pe.id !== id);
        const next = people().find((pe) => pe.id === id);
        void next;
        setWho("");
        if (left.length) setSelected(left[0]!.id);
        else if (selIndex() >= 0) setSelected(people()[selIndex()]?.id);
      } else {
        setWho("");
      }
    });
  const unassign = (item: string, person: string) =>
    run(async () => apply(await json<{ people: Person[] }>(p.sdk, "/p/media/people/unassign", { path: p.library, item, person })));
  const assign = (item: string, person: string, bbox?: number[]) =>
    run(async () => apply(await json<{ people: Person[] }>(p.sdk, "/p/media/people/assign", { path: p.library, person, item, bbox })));
  const setAvatar = (person: string, face: { item: string; bbox?: number[] }) =>
    run(async () => apply(await json<{ people: Person[] }>(p.sdk, "/p/media/people/avatar", { path: p.library, person, item: face.item, bbox: face.bbox })));
  const merge = (from: string, to: string) =>
    run(
      async () => {
        await json(p.sdk, "/p/media/people/merge", { from, to });
        setMergeTo("");
        await load();
      },
      () => setSelected(to),
    );
  const forget = (id: string) =>
    run(async () => {
      apply(await json<{ people: Person[] }>(p.sdk, "/p/media/people/forget", { path: p.library, person: id }));
      setSelected(people()[0]?.id);
    });
  const tagAs = (item: string, person: string, bbox?: number[]) => void assign(item, person, bbox);

  /** The face box drawn over a photo, with the rest dimmed. */
  const FaceBox = (q: { bbox?: number[]; label?: string }) => (
    <Show when={q.bbox?.length === 4 ? q.bbox : undefined}>
      {(b) => (
        <div
          class="ppl-box"
          style={{
            left: `${b()[0]! * 100}%`,
            top: `${b()[1]! * 100}%`,
            width: `${b()[2]! * 100}%`,
            height: `${b()[3]! * 100}%`,
          }}
        >
          <Show when={q.label}>
            <span class="ppl-box-tag">{q.label}</span>
          </Show>
        </div>
      )}
    </Show>
  );

  const Avatar = (q: { person: Person; size?: number }) => {
    const cover = () => faceOf(q.person);
    return (
      <span class="ppl-avatar">
        <Show when={art(cover()?.item, Math.max(480, (q.size ?? 160) * 3))} fallback={<span class="ppl-avatar-glyph"><Icon name="people" size={22} /></span>}>
          {(src) => <img src={src()} alt="" loading="lazy" style={faceStyle(cover()?.bbox)} />}
        </Show>
      </span>
    );
  };

  /** One detected face, cropped square, for the avatar picker. */
  const FaceCrop = (q: { face: { item: string; bbox?: number[] } }) => (
    <span class="ppl-face-crop">
      <Show when={art(q.face.item, 320)} fallback={<span class="ppl-avatar-glyph"><Icon name="people" size={18} /></span>}>
        {(src) => <img src={src()} alt="" loading="lazy" style={faceStyle(q.face.bbox)} />}
      </Show>
    </span>
  );

  // --- browse ---------------------------------------------------------------
  const PersonDetail = (q: { person: Person }) => (
    <div class="ppl-detail">
      <div class="ppl-detail-head">
        <Avatar person={q.person} size={220} />
        <div class="ppl-detail-id">
          <input
            class="mc-input ppl-name"
            placeholder="Name this person"
            value={names()[q.person.id] ?? ""}
            onInput={(e) => setNames({ ...names(), [q.person.id]: e.currentTarget.value })}
            onKeyDown={(e) => e.key === "Enter" && void saveName(q.person.id)}
          />
          <div class="ppl-meta">
            {q.person.photos.length} photo{q.person.photos.length === 1 ? "" : "s"}
            <Show when={!q.person.name}> · not named yet</Show>
          </div>
          <div class="ppl-actions">
            <button type="button" class="md-btn primary md-nav" disabled={busy() || !(names()[q.person.id] ?? "").trim()} onClick={() => void saveName(q.person.id)}>
              Save name
            </button>
            <label class="ppl-merge">
              Merge into
              <MediaSelect label="Merge this person into another" value={mergeTo()} onChange={setMergeTo} options={[{ value: "", label: "Choose a person…" }, ...people().filter((person) => person.id !== q.person.id).map((person) => ({ value: person.id, label: person.name || "Unnamed person" }))]} />
            </label>
            <button type="button" class="md-btn md-nav" disabled={!mergeTo() || busy()} onClick={() => void merge(q.person.id, mergeTo())}>
              Merge
            </button>
            <button type="button" class="md-btn md-nav" onClick={() => setAvatarFor(avatarFor() === q.person.id ? undefined : q.person.id)}>
              Change avatar
            </button>
            <button type="button" class="md-btn md-nav" onClick={() => { setView("tag"); setSelected(q.person.id); setCoverAt(0); }}>
              Tag the others
            </button>
            <button type="button" class="md-btn md-nav ppl-danger" onClick={() => void forget(q.person.id)}>
              Delete person
            </button>
          </div>
        </div>
      </div>
      <Show when={avatarFor() === q.person.id}>
        <div class="ppl-avatar-pick">
          <h4 class="ppl-subhead">Pick the face for the avatar</h4>
          <Show
            when={q.person.faces.length}
            fallback={<p class="md-muted mc-small">No detected faces to pick from yet. Rescan the folder and they will appear.</p>}
          >
            <div class="ppl-avatar-grid">
              <For each={q.person.faces}>
                {(face, i) => (
                  <button
                    type="button"
                    class={["ppl-face-btn", { on: hasBox(q.person.avatar) && q.person.avatar!.item === face.item && JSON.stringify(q.person.avatar!.bbox) === JSON.stringify(face.bbox) }]}
                    title={`Use the face from photo ${i() + 1}`}
                    onClick={() => {
                      setAvatarFor(undefined);
                      void setAvatar(q.person.id, face);
                    }}
                  >
                    <FaceCrop face={face} />
                  </button>
                )}
              </For>
            </div>
          </Show>
        </div>
      </Show>
      <h4 class="ppl-subhead">Photos of {label(q.person, selIndex())}</h4>
      <div class="md-wall ppl-shots">
        <For each={q.person.photos.map((id) => byId.get(id)).filter(Boolean) as Item[]}>
          {(it) => (
            <div class="ppl-shot">
              <button
                type="button"
                class="md-tile md-nav"
                onClick={() => p.onOpen(q.person.photos.map((id) => byId.get(id)!).filter(Boolean) as Item[], q.person.photos.indexOf(it.id))}
              >
                <div class="md-tile-art">
                  <Show when={artUrl(p.sdk, it.poster, 320)}>{(src) => <img class="md-art" src={src()} alt="" loading="lazy" />}</Show>
                </div>
                <div class="md-tile-title">{it.title}</div>
              </button>
              <button type="button" class="ppl-drop" title="Not this person" onClick={() => void unassign(it.id, q.person.id)}>×</button>
            </div>
          )}
        </For>
      </div>
    </div>
  );

  const Browse = () => (
    <div class="ppl-pane">
      <Show when={people().length} fallback={<p class="md-muted">{loaded() ? "No faces yet. Rescan the Photos folder — face grouping runs in the background and needs the InsightFace model." : "Looking for faces…"}</p>}>
        <div class="ppl-grid">
          <For each={visible()}>
            {(person, i) => (
              <button type="button" class={["ppl-card", { on: selected() === person.id && view() === "browse" }]} onClick={() => setSelected(person.id)}>
                <Avatar person={person} size={220} />
                <span class="ppl-card-name">{label(person, i())}</span>
                <span class="ppl-card-count">{person.photos.length}</span>
              </button>
            )}
          </For>
        </div>
        <Show when={selPerson()}>{(person) => <PersonDetail person={person()} />}</Show>
      </Show>
    </div>
  );

  // --- tag & fix ------------------------------------------------------------
  const Tag = () => {
    const queue = () => unnamed();
    const person = () => selPerson();
    const cover = () => {
      const pe = person();
      if (!pe) return undefined;
      const c = currentCover(pe);
      return c ? { photo: itemOf(c.item), bbox: c.bbox } : undefined;
    };
    const next = (dir: 1 | -1) => {
      const list = people();
      const at = list.findIndex((pe) => pe.id === selected());
      const to = list[(at + dir + list.length) % list.length];
      if (to) {
        setSelected(to.id);
        setCoverAt(0);
        setWho("");
      }
    };
    return (
      <div class="ppl-tag">
        <aside class="ppl-queue">
          <div class="ppl-queue-head">
            <span>{queue().length} to name</span>
            <span class="md-muted">{named().length} named</span>
          </div>
          <For each={queue()}>
            {(pe, i) => (
              <button type="button" class={["ppl-queue-item", { on: selected() === pe.id }]} onClick={() => { setSelected(pe.id); setCoverAt(0); setWho(""); }}>
                <Avatar person={pe} size={110} />
                <span class="ppl-queue-name">Unnamed person {i() + 1}</span>
                <span class="ppl-queue-count">{pe.photos.length}</span>
              </button>
            )}
          </For>
          <Show when={named().length}>
            <div class="ppl-queue-head ppl-queue-head-2"><span>Named</span></div>
            <For each={named()}>
              {(pe) => (
                <button type="button" class={["ppl-queue-item", { on: selected() === pe.id }]} onClick={() => { setSelected(pe.id); setCoverAt(0); setWho(""); }}>
                  <Avatar person={pe} size={110} />
                  <span class="ppl-queue-name">{pe.name}</span>
                  <span class="ppl-queue-count">{pe.photos.length}</span>
                </button>
              )}
            </For>
          </Show>
        </aside>

        <Show when={person()} fallback={<div class="ppl-ask-empty"><p class="md-muted">Everyone is named.</p></div>}>
          {(pe) => (
            <section class="ppl-ask">
              <header class="ppl-ask-head">
                <div>
                  <h3>{pe().name ? `Is this ${pe().name}?` : "Who is this?"}</h3>
                  <p class="md-muted">
                    {pe().name
                      ? "Fix the tags below, or name the next group."
                      : "The outlined face is the person this group is about. Pick a name you already use, or type a new one."}
                  </p>
                </div>
                <div class="ppl-nav">
                  <button type="button" class="md-btn md-nav" onClick={() => next(-1)} title="Previous group">‹</button>
                  <span class="md-muted">{selIndex() + 1} / {people().length}</span>
                  <button type="button" class="md-btn md-nav" onClick={() => next(1)} title="Next group">›</button>
                </div>
              </header>

              <div class="ppl-stage">
                <Show when={cover()?.photo} fallback={<p class="md-muted">This group has no photo left.</p>}>
                  {(it) => (
                    <figure class="ppl-photo">
                      <Show when={artUrl(p.sdk, it().poster, 1000)}>
                        {(src) => <img src={src()} alt="" />}
                      </Show>
                      <FaceBox bbox={cover()?.bbox} label={pe().name || "This person"} />
                    </figure>
                  )}
                </Show>
              </div>

              <Show when={pe().covers.length > 1}>
                <div class="ppl-strip">
                  <For each={pe().covers}>
                    {(c, i) => (
                      <button type="button" class={["ppl-strip-shot", { on: currentCover(pe())?.item === c.item }]} onClick={() => setCoverAt(i())} title="Show this photo">
                        <Show when={art(c.item, 160)}>{(src) => <img src={src()} alt="" loading="lazy" />}</Show>
                        <Show when={c.bbox?.length === 4}>
                          <span
                            class="ppl-strip-box"
                            style={{ left: `${c.bbox![0]! * 100}%`, top: `${c.bbox![1]! * 100}%`, width: `${c.bbox![2]! * 100}%`, height: `${c.bbox![3]! * 100}%` }}
                          />
                        </Show>
                      </button>
                    )}
                  </For>
                </div>
              </Show>

              <div class="ppl-answers">
                <div class="ppl-answer-row">
                  <input
                    class="mc-input"
                    placeholder="Name this person…"
                    value={who()}
                    onInput={(e) => setWho(e.currentTarget.value)}
                    onKeyDown={(e) => e.key === "Enter" && who().trim() && void (pe().name ? saveName(pe().id, who()) : saveName(pe().id, who()))}
                  />
                  <button type="button" class="md-btn primary md-nav" disabled={busy() || !who().trim()} onClick={() => void saveName(pe().id, who())}>
                    {pe().name ? "Rename" : "Save name"}
                  </button>
                  <Show when={!pe().name}>
                    <button type="button" class="md-btn md-nav" disabled={busy()} onClick={() => next(1)}>Skip</button>
                  </Show>
                </div>
                <Show when={named().filter((x) => x.id !== pe().id).length}>
                  <div class="ppl-chips">
                    <span class="md-muted">Already a person:</span>
                    <For each={named().filter((x) => x.id !== pe().id)}>
                      {(other) => (
                        <button type="button" class="ppl-chip" disabled={busy()} onClick={() => void merge(pe().id, other.id)} title={`This is ${other.name}: merge the two groups`}>
                          {other.name}
                        </button>
                      )}
                    </For>
                  </div>
                </Show>
                <div class="ppl-fix-row">
                  <Show when={!pe().name}>
                    <button type="button" class="md-btn md-nav ppl-danger" disabled={busy()} onClick={() => void forget(pe().id)}>
                      Not a person — forget this group
                    </button>
                  </Show>
                  <Show when={pe().name}>
                    <label class="ppl-merge">
                      Merge into
                      <MediaSelect label="Merge this person into another" value={mergeTo()} onChange={setMergeTo} options={[{ value: "", label: "Choose a person…" }, ...people().filter((person) => person.id !== pe().id).map((person) => ({ value: person.id, label: person.name || "Unnamed person" }))]} />
                    </label>
                    <button type="button" class="md-btn md-nav" disabled={!mergeTo() || busy()} onClick={() => void merge(pe().id, mergeTo())}>Merge</button>
                    <button type="button" class="md-btn md-nav ppl-danger" disabled={busy()} onClick={() => void forget(pe().id)}>Delete person</button>
                  </Show>
                </div>
              </div>

              <Show when={pe().name}>
                <h4 class="ppl-subhead">Tagged photos ({pe().photos.length})</h4>
                <div class="md-wall ppl-shots">
                  <For each={pe().photos.map((id) => byId.get(id)).filter(Boolean) as Item[]}>
                    {(it) => (
                      <div class="ppl-shot">
                        <button type="button" class="md-tile md-nav" onClick={() => p.onOpen(pe().photos.map((id) => byId.get(id)!).filter(Boolean) as Item[], pe().photos.indexOf(it.id))}>
                          <div class="md-tile-art">
                            <Show when={artUrl(p.sdk, it.poster, 320)}>{(src) => <img class="md-art" src={src()} alt="" loading="lazy" />}</Show>
                          </div>
                          <div class="md-tile-title">{it.title}</div>
                        </button>
                        <button type="button" class="ppl-drop" title="Not this person" onClick={() => void unassign(it.id, pe().id)}>×</button>
                      </div>
                    )}
                  </For>
                </div>
              </Show>
            </section>
          )}
        </Show>
      </div>
    );
  };

  // --- still-untagged photos, tagged from a picker --------------------------
  const Untagged = () => (
    <>
      <h3 class="ppl-subhead ppl-untagged-head">Photos without a face tag ({untagged().length})</h3>
      <p class="md-muted mc-small">Everyone in a photo is a separate group; a photo stays here until a face in it has a name.</p>
      <div class="md-wall ppl-shots">
        <For each={untagged()}>
          {(it) => (
            <div class="ppl-shot">
              <button type="button" class="md-tile md-nav" onClick={() => p.onOpen([it], 0)}>
                <div class="md-tile-art">
                  <Show when={artUrl(p.sdk, it.poster, 320)}>{(src) => <img class="md-art" src={src()} alt="" loading="lazy" />}</Show>
                </div>
                <div class="md-tile-title">{it.title}</div>
              </button>
              <Show when={people().length}>
                <MediaSelect class="ppl-assign" label="Tag this photo" value="" onChange={(value) => { if (value) void tagAs(it.id, value); }} options={[{ value: "", label: "Tag as…" }, ...people().map((person) => ({ value: person.id, label: person.name || "Unnamed person" }))]} />
              </Show>
            </div>
          )}
        </For>
      </div>
    </>
  );

  return (
    <div class="ppl-wrap">
      <div class="ph-bar">
        <h2 class="ph-title">People</h2>
        <div class="ppl-tabs" role="tablist">
          <button type="button" class={["md-nav", { on: view() === "browse" }]} onClick={() => setView("browse")}>People</button>
          <button type="button" class={["md-nav", { on: view() === "tag" }]} onClick={() => setView("tag")}>
            Tag & fix<Show when={unnamed().length}>{(n) => <span class="ppl-badge">{n()}</span>}</Show>
          </button>
        </div>
        <span class="md-muted">{people().length} people · {assigned().size} tagged · {untagged().length} untagged</span>
        <span class="md-grow" />
        <label class="ppl-find">
          <Icon name="search" size={15} />
          <input type="search" placeholder="Find a person…" value={filter()} onInput={(e) => setFilter(e.currentTarget.value)} aria-label="Find a person" />
        </label>
      </div>
      <div class="ppl-scroll">
        <Show when={view() === "browse"} fallback={<Tag />}>
          <Browse />
          <Untagged />
        </Show>
      </div>
    </div>
  );
}

const host = (url: string) => {
  try {
    const u = new URL(url.replace(/\{[a-z]\}/g, "0"));
    return u.protocol.startsWith("http") ? u.host : "";
  } catch {
    return url;
  }
};

/** Where the pictures were taken: a map with thumbnails, nearby ones
 * gathered into one with a count. Tiles come from OpenStreetMap unless the
 * person sets another server. */
function Places(p: { sdk: Sdk; items: Item[]; onOpen: (list: Item[], index: number) => void }) {
  const placed = () => p.items.filter((i) => i.photo?.gps && i.kind === "photo");
  const DEFAULT = "https://tile.openstreetmap.org/{z}/{x}/{y}.png";
  const [tiles, setTiles] = createSignal<string>(DEFAULT);
  const [editing, setEditing] = createSignal(false);
  let map: L.Map | undefined;
  let layer: L.LayerGroup | undefined;
  let tileLayer: L.TileLayer | undefined;
  void json<{ default: { map_tiles?: string } }>(p.sdk, "/p/media/prefs").then(
    (r) => {
      if (r.default.map_tiles) {
        setTiles(r.default.map_tiles);
        tileLayer?.setUrl(r.default.map_tiles);
      }
    },
    () => {},
  );
  const draw = () => {
    if (!map || !layer) return;
    layer.clearLayers();
    // Gather pictures closer than 56 px at this zoom.
    const clusters: { at: L.Point; items: Item[] }[] = [];
    for (const it of placed()) {
      const pt = map.project(L.latLng(it.photo!.gps![0], it.photo!.gps![1]), map.getZoom());
      const c = clusters.find((c) => c.at.distanceTo(pt) < 56);
      if (c) c.items.push(it);
      else clusters.push({ at: pt, items: [it] });
    }
    for (const c of clusters) {
      const first = c.items[0]!;
      const src = artUrl(p.sdk, first.poster, 200) ?? "";
      const icon = L.divIcon({
        className: "ph-pin",
        html: `<img src="${src.replace(/"/g, "&quot;")}" alt="">${c.items.length > 1 ? `<span>${c.items.length}</span>` : ""}`,
        iconSize: [52, 52],
        iconAnchor: [26, 26],
      });
      L.marker(map.unproject(c.at, map.getZoom()), { icon, title: c.items.length > 1 ? `${c.items.length} photos` : first.title, keyboard: true })
        .on("click", () => p.onOpen(c.items, 0))
        .addTo(layer);
    }
  };
  const init = (el: HTMLDivElement) => {
    useCss("stilla-leaflet-css", leafletCss);
    requestAnimationFrame(() => {
      map = L.map(el, { zoomControl: true, worldCopyJump: true, attributionControl: true });
      tileLayer = L.tileLayer(tiles(), { maxZoom: 19, attribution: '© <a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener noreferrer">OpenStreetMap</a> contributors' }).addTo(map);
      layer = L.layerGroup().addTo(map);
      const pts = placed().map((i) => L.latLng(i.photo!.gps![0], i.photo!.gps![1]));
      if (pts.length) map.fitBounds(L.latLngBounds(pts), { padding: [40, 40], maxZoom: 14 });
      else map.setView([20, 0], 2);
      map.on("zoomend", draw);
      draw();
    });
  };
  onCleanup(() => map?.remove());
  const saveTiles = async (url: string) => {
    const v = url.trim() || DEFAULT;
    await json(p.sdk, "/p/media/prefs", { scope: "", prefs: { map_tiles: v === DEFAULT ? null : v } });
    setTiles(v);
    tileLayer?.setUrl(v);
    setEditing(false);
  };
  return (
    <div class="ph-places">
      <div class="ph-bar">
        <h2 class="ph-title">Places</h2>
        <span class="md-muted">
          {placed().length} of {p.items.filter((i) => i.kind === "photo").length} photos have a place
        </span>
        <span class="md-grow" />
        <Show
          when={editing()}
          fallback={
            <button type="button" class="md-btn md-nav" title="Where the map pictures come from" onClick={() => setEditing(true)}>
              <Icon name="sources" size={18} /> Map tiles
            </button>
          }
        >
          <form
            class="mc-rename"
            onSubmit={(e) => {
              e.preventDefault();
              void saveTiles(String(new FormData(e.currentTarget).get("tiles") ?? ""));
            }}
          >
            <input class="mc-input" name="tiles" value={tiles()} aria-label="Tile server URL, with {z}, {x} and {y}" size={50} />
            <button type="submit" class="mc-btn primary">
              Save
            </button>
          </form>
        </Show>
      </div>
      <Show when={host(tiles())}>
        <p class="md-muted mc-small">Map pictures load from {host(tiles())}, which learns which areas you look at.</p>
      </Show>
      <div class="ph-map" ref={init} />
    </div>
  );
}
