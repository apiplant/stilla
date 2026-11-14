import { MediaSelect } from "./MediaSelect";
// Media collections (doc 19): playlists of songs and clips, collections of
// films and shows, albums of photos. Items are references into libraries;
// playlists stay in one gallery. Mirrors
// crates/plugins/media/src/collections.rs.

import { For, Show, createEffect, createMemo, createSignal } from "solid-js";
import type { Sdk } from "@stilla/sdk";
import { Icon, type IconName } from "./Icon";
import { Drawer, json } from "./Panels";
import { artUrl, formatDuration, runtime, type Item, type Progress } from "./api";
import { DownloadLink } from "./Download";
import { hasMetadataEditor, MetadataEditor } from "./Metadata";

export type CollectionKind = "playlist" | "collection" | "album";

export interface Collection {
  id: string;
  name: string;
  overview?: string;
  poster?: string;
  kind: CollectionKind;
  shared: boolean;
  owner: string;
  owner_name?: string;
  updated: number;
  count: number;
  covers: string[];
  libraries: string[];
  mine: boolean;
  /** Items of the library asked about that it holds. */
  has?: string[];
}

export interface Ref {
  library: string;
  item: string;
}

export const KIND_LABEL: Record<CollectionKind, string> = { playlist: "Playlist", collection: "Collection", album: "Album" };
const KIND_PLURAL: Record<CollectionKind, string> = { playlist: "Playlists", collection: "Collections", album: "Albums" };
export const plural = (k: CollectionKind) => KIND_PLURAL[k];

/** What a collection of `kind` takes (as the server checks). */
export function takes(kind: CollectionKind, item: Item["kind"] | "photo"): boolean {
  if (kind === "playlist") return item === "track" || item === "video" || item === "episode";
  if (kind === "collection") return item === "movie" || item === "show" || item === "game";
  return item === "photo" || item === "video";
}

/** The kind of collection an item goes in. */
export function kindFor(item: Item["kind"] | "photo"): CollectionKind | undefined {
  if (item === "movie" || item === "show" || item === "game") return "collection";
  if (item === "track" || item === "video" || item === "episode" || item === "album") return "playlist";
  if (item === "photo") return "album";
  return undefined;
}

/** The kind of collection a library's home lists. */
export const kindOfLibrary = (k?: string): CollectionKind => (k === "movies" || k === "tv" || k === "games" ? "collection" : k === "photos" ? "album" : "playlist");

export async function listCollections(sdk: Sdk, library?: string): Promise<Collection[]> {
  const r = await json<{ collections: Collection[] }>(sdk, `/p/media/collections${library ? `?library=${encodeURIComponent(library)}` : ""}`);
  return r.collections;
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Up to four covers as a mosaic, else the kind's icon. */
export function Mosaic(p: { sdk: Sdk; covers: string[]; kind: CollectionKind; name: string; size?: number }) {
  const urls = () => p.covers.map((c) => artUrl(p.sdk, c, p.size ?? 240)).filter(Boolean) as string[];
  return (
    <div class={["mc-mosaic", `n${Math.min(urls().length, 4) === 3 ? 2 : Math.min(urls().length, 4)}`]} style={{ "--h": String([...p.name].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7)) }}>
      <Show when={urls().length} fallback={<span class="mc-mosaic-icon"><Icon name={p.kind === "playlist" ? "queue" : "stack"} size={44} /></span>}>
        <For each={urls().slice(0, urls().length >= 4 ? 4 : 1)}>{(u) => <img src={u} alt="" loading="lazy" />}</For>
      </Show>
    </div>
  );
}

export function CollectionTile(p: { sdk: Sdk; c: Collection; onOpen: () => void }) {
  return (
    <button type="button" class="md-tile md-nav mc-coll-tile" onClick={() => p.onOpen()} title={p.c.name}>
      <div class="md-tile-art">
        <Mosaic sdk={p.sdk} covers={p.c.covers} kind={p.c.kind} name={p.c.name} />
      </div>
      <div class="md-tile-title">{p.c.name}</div>
      <div class="md-tile-sub">
        {p.c.count} item{p.c.count === 1 ? "" : "s"}
        {p.c.shared ? "" : " · only you"}
      </div>
    </button>
  );
}

/** A row of collections on a library's home, with "New". */
export function CollectionsShelf(p: { sdk: Sdk; kind: CollectionKind; list: Collection[]; onOpen: (id: string) => void; onNew: () => void; all?: boolean }) {
  const mine = () => p.list.filter((c) => c.kind === p.kind);
  return (
    <section class="md-shelf">
      <h2>{plural(p.kind)}</h2>
      <div class={p.all ? "md-wall" : "md-shelf-row"}>
        <For each={mine()}>{(c) => <CollectionTile sdk={p.sdk} c={c} onOpen={() => p.onOpen(c.id)} />}</For>
        <button type="button" class="md-tile md-nav mc-coll-tile mc-coll-new" onClick={() => p.onNew()}>
          <div class="md-tile-art">
            <div class="mc-mosaic n0">
              <span class="mc-mosaic-icon"><Icon name="plus" size={40} /></span>
            </div>
          </div>
          <div class="md-tile-title">New {KIND_LABEL[p.kind].toLowerCase()}</div>
          <div class="md-tile-sub">{p.kind === "playlist" ? "Songs and clips, in order" : p.kind === "album" ? "Photos and videos" : "Films and shows"}</div>
        </button>
      </div>
    </section>
  );
}

/** Name a new collection (optionally with items already in it). */
export function NewCollection(p: { sdk: Sdk; kind: CollectionKind; gallery?: string; items?: Ref[]; onClose: () => void; onDone: (id: string) => void }) {
  const [name, setName] = createSignal("");
  const [shared, setShared] = createSignal(true);
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const submit = async (e: Event) => {
    e.preventDefault();
    if (!name().trim()) return;
    setBusy(true);
    try {
      const r = await json<{ id: string }>(p.sdk, "/p/media/collections", { name: name().trim(), kind: p.kind, gallery: p.gallery, shared: shared(), items: p.items ?? [] });
      p.onDone(r.id);
      p.onClose();
    } catch (err) {
      setError(message(err));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Drawer title={`New ${KIND_LABEL[p.kind].toLowerCase()}`} onClose={p.onClose}>
      <form class="mc-form" onSubmit={submit}>
        <input class="mc-input" autofocus placeholder={p.kind === "playlist" ? "Road trip" : p.kind === "album" ? "Summer 2026" : "Christmas films"} value={name()} onInput={(e) => setName(e.currentTarget.value)} aria-label="Name" maxlength={200} />
        <Sharing shared={shared()} onChange={setShared} />
        <Show when={error()}>
          <p class="mc-error">{error()}</p>
        </Show>
        <div class="mc-form-actions">
          <button type="button" class="mc-btn" onClick={() => p.onClose()}>
            Cancel
          </button>
          <button type="submit" class="mc-btn primary" disabled={busy() || !name().trim()}>
            Create{p.items?.length ? ` with ${p.items.length} item${p.items.length === 1 ? "" : "s"}` : ""}
          </button>
        </div>
      </form>
    </Drawer>
  );
}

function Sharing(p: { shared: boolean; onChange: (v: boolean) => void }) {
  return (
    <div class="mc-seg" role="radiogroup" aria-label="Who sees it">
      <button type="button" role="radio" aria-checked={p.shared ? "true" : "false"} class={{ on: p.shared }} onClick={() => p.onChange(true)}>
        <Icon name="people" size={18} /> Everyone in the workspace
      </button>
      <button type="button" role="radio" aria-checked={p.shared ? "false" : "true"} class={{ on: !p.shared }} onClick={() => p.onChange(false)}>
        <Icon name="lock" size={18} /> Only you
      </button>
    </div>
  );
}

/** Put items in (or take them out of) collections of the kind they fit. */
export function AddTo(p: { sdk: Sdk; kind: CollectionKind; library: string; refs: Ref[]; title: string; onClose: () => void; onChanged?: () => void }) {
  const [list, setList] = createSignal<Collection[]>();
  const [creating, setCreating] = createSignal(false);
  const [error, setError] = createSignal("");
  const load = async () => {
    try {
      setList((await listCollections(p.sdk, p.library)).filter((c) => c.kind === p.kind && c.mine));
    } catch (e) {
      setError(message(e));
    }
  };
  void load();
  const holds = (c: Collection) => p.refs.length > 0 && p.refs.every((r) => r.library === p.library && c.has?.includes(r.item));
  const toggle = async (c: Collection) => {
    setError("");
    try {
      await json(p.sdk, holds(c) ? "/p/media/collection/remove" : "/p/media/collection/add", { id: c.id, items: p.refs });
      await load();
      p.onChanged?.();
    } catch (e) {
      setError(message(e));
    }
  };
  return (
    <Show
      when={!creating()}
      fallback={
        <NewCollection
          sdk={p.sdk}
          kind={p.kind}
          gallery={p.library}
          items={p.refs}
          onClose={() => setCreating(false)}
          onDone={() => {
            p.onChanged?.();
            p.onClose();
          }}
        />
      }
    >
      <Drawer title={`Add to ${KIND_LABEL[p.kind].toLowerCase()}`} onClose={p.onClose}>
        <p class="mc-muted">
          {p.title}
          {p.refs.length > 1 ? ` · ${p.refs.length} items` : ""}
        </p>
        <Show when={error()}>
          <p class="mc-error">{error()}</p>
        </Show>
        <div class="mc-results">
          <button type="button" class="mc-result mc-nav" onClick={() => setCreating(true)}>
            <div class="mc-result-thumb mc-ph">
              <Icon name="plus" size={26} />
            </div>
            <div class="mc-result-text">
              <b>New {KIND_LABEL[p.kind].toLowerCase()}…</b>
            </div>
          </button>
          <Show when={list()} fallback={<p class="mc-muted">Loading…</p>}>
            <For each={list()}>
              {(c) => (
                <button type="button" class={["mc-result mc-nav", { on: holds(c) }]} aria-pressed={holds(c) ? "true" : "false"} onClick={() => void toggle(c)}>
                  <div class="mc-result-thumb">
                    <Mosaic sdk={p.sdk} covers={c.covers} kind={c.kind} name={c.name} size={160} />
                  </div>
                  <div class="mc-result-text">
                    <b>{c.name}</b>
                    <span class="mc-muted mc-small">
                      {c.count} item{c.count === 1 ? "" : "s"}
                      {c.shared ? "" : " · only you"}
                    </span>
                  </div>
                  <Show when={holds(c)}>
                    <span class="mc-tick" title="In it">
                      <Icon name="check" size={22} />
                    </span>
                  </Show>
                </button>
              )}
            </For>
          </Show>
        </div>
      </Drawer>
    </Show>
  );
}

type SearchKind = Extract<Item["kind"], "track" | "video" | "episode" | "movie" | "show" | "game" | "photo">;
const SEARCH_LABEL: Record<SearchKind, string> = {
  track: "songs", video: "clips", episode: "episodes", movie: "films", show: "shows", game: "games", photo: "photos",
};

/** Search the active library's items and add one directly to a collection. */
function CollectionItemSearch(p: {
  sdk: Sdk;
  id: string;
  library: string;
  libraryTitle: string;
  mediaKind: SearchKind;
  libraryItems: () => Item[];
  items: () => Item[];
  onClose: () => void;
  onAdded: () => Promise<void>;
}) {
  const [query, setQuery] = createSignal("");
  const [error, setError] = createSignal("");
  const [adding, setAdding] = createSignal<Set<string>>(new Set());
  const matches = createMemo(() => {
    const term = query().trim().toLocaleLowerCase();
    if (term.length < 2) return [];
    const rank = (item: Item) => {
      const title = item.title.toLocaleLowerCase();
      return title === term ? 0 : title.startsWith(term) ? 1 : title.includes(term) ? 2 : 3;
    };
    return p.libraryItems()
      .filter((item) => item.kind === p.mediaKind && [item.title, item.artist, item.album, item.year].some((value) => String(value ?? "").toLocaleLowerCase().includes(term)))
      .sort((a, b) => rank(a) - rank(b) || a.sort.localeCompare(b.sort))
      .slice(0, 100);
  });

  const keyOf = (item: Item) => item.id;
  const has = (item: Item) => p.items().some((existing) => existing.id === item.id && (existing.library ?? p.library) === p.library);
  const toggle = async (item: Item) => {
    if (item.kind !== p.mediaKind) return;
    const remove = has(item);
    const key = keyOf(item);
    setAdding((current) => new Set(current).add(key));
    setError("");
    try {
      await json(p.sdk, remove ? "/p/media/collection/remove" : "/p/media/collection/add", { id: p.id, items: [{ library: p.library, item: item.id }] });
      await p.onAdded();
    } catch (e) {
      setError(message(e));
    } finally {
      setAdding((current) => { const next = new Set(current); next.delete(key); return next; });
    }
  };
  const detail = (item: Item) => [
    item.artist ? [item.artist, item.album].filter(Boolean).join(" · ") : item.album,
    item.year,
    item.date,
  ].filter(Boolean).join(" · ");
  const resultIcon = (): IconName => ({ track: "note", episode: "tv", video: "clips", movie: "film", show: "tv", game: "play", photo: "image" } as const)[p.mediaKind];

  return (
    <Drawer title={`Add ${SEARCH_LABEL[p.mediaKind]}`} onClose={p.onClose}>
      <div class="mc-add-toolbar">
        <label class="mc-add-search">
          <Icon name="search" size={20} />
          <input
            class="mc-input"
            type="search"
            autofocus
            placeholder={p.mediaKind === "track" ? "Song, artist, or album" : `Search ${SEARCH_LABEL[p.mediaKind]}`}
            aria-label={`Search ${SEARCH_LABEL[p.mediaKind]} in ${p.libraryTitle}`}
            value={query()}
            onInput={(e) => setQuery(e.currentTarget.value)}
          />
        </label>
        <p class="mc-muted mc-small">Searching {p.libraryTitle} only. Select an item to add it.</p>
      </div>
      <Show when={error()}><p class="mc-error">{error()}</p></Show>
      <Show when={query().trim().length < 2} fallback={
        <Show when={matches().length} fallback={<p class="mc-add-message">No matching {SEARCH_LABEL[p.mediaKind]} found in this library.</p>}>
            <div class="mc-add-results">
              <For each={matches()}>{(item) => {
                const added = () => has(item);
                const busy = () => adding().has(keyOf(item));
                return (
                  <button type="button" class="mc-add-card" aria-pressed={added() ? "true" : "false"} disabled={busy()} aria-label={`${added() ? "Remove from collection" : "Add to collection"}: ${item.title}`} onClick={() => void toggle(item)}>
                    <span class="mc-add-art">
                      <Show when={artUrl(p.sdk, item.poster, 160)} fallback={<Icon name={resultIcon()} size={24} />}>
                        {(src) => <img src={src()} alt="" loading="lazy" />}
                      </Show>
                    </span>
                    <span class="mc-add-copy">
                      <b>{item.title}</b>
                      <Show when={detail(item)}>{(subtitle) => <span class="mc-muted mc-small">{subtitle()}</span>}</Show>
                    </span>
                    <span class={ ["mc-add-action", { added: added() }] }>
                      {busy() ? "Saving…" : added() ? <><Icon name="check" size={17} /> Remove</> : "Add"}
                    </span>
                  </button>
                );
              }}</For>
            </div>
        </Show>
      }>
        <p class="mc-add-message">Type at least two characters to search this library.</p>
      </Show>
    </Drawer>
  );
}

interface Answer {
  collection: Omit<Collection, "covers" | "count" | "libraries"> & { can_change: boolean; missing: number };
  items: Item[];
  progress: Record<string, Progress>;
}

/** A collection, full page: play it all, shuffle it, reorder, rename, share. */
export function CollectionPage(p: {
  sdk: Sdk;
  id: string;
  /** The library this page is shown in (its items open their own pages). */
  library: string;
  libraryTitle: string;
  mediaKind: SearchKind;
  libraryItems: () => Item[];
  onPlayMusic: (queue: Item[], start: number, shuffle?: boolean) => void;
  selectedSong: (item: Item) => boolean;
  metadataRevision: number;
  onEditItem: (item: Item) => void;
  onPlayVideo: (queue: Item[], start: number) => void;
  onOpenItem: (it: Item) => void;
  onGone: () => void;
  onChanged: () => void;
}) {
  const [data, setData] = createSignal<Answer>();
  const [error, setError] = createSignal("");
  const [editing, setEditing] = createSignal(false);
  const [deleting, setDeleting] = createSignal(false);
  const [addingItems, setAddingItems] = createSignal(false);
  const [sort, setSort] = createSignal<"manual" | "title" | "year">("manual");
  const [dragging, setDragging] = createSignal<number>();
  const load = async () => {
    try {
      setData(await json<Answer>(p.sdk, `/p/media/collection?id=${encodeURIComponent(p.id)}&library=${encodeURIComponent(p.library)}`));
    } catch (e) {
      setError(message(e));
    }
  };
  createEffect(() => p.metadataRevision, () => { void load(); });
  const c = () => data()?.collection;
  const items = () => data()?.items ?? [];
  const shown = createMemo(() => {
    const l = [...items()];
    if (sort() === "title") l.sort((a, b) => a.sort.localeCompare(b.sort));
    if (sort() === "year") l.sort((a, b) => (a.year ?? 0) - (b.year ?? 0) || a.sort.localeCompare(b.sort));
    return l;
  });
  const refs = (l: Item[]) => l.map((i) => ({ library: i.library!, item: i.id }));
  const total = () => items().reduce((s, i) => s + (i.duration ?? 0), 0);
  const audio = () => items().length > 0 && items().every((i) => i.kind === "track");
  const playable = () => items().filter((i) => i.file);
  const watched = (i: Item) => data()?.progress[`${i.library}#${i.id}`]?.watched;

  const save = async (url: string, body: Record<string, unknown>) => {
    setError("");
    try {
      await json(p.sdk, url, { id: p.id, ...body });
      p.onChanged();
      await load();
    } catch (e) {
      setError(message(e));
    }
  };
  const play = (start: number, shuffle = false) => {
    const q = playable();
    if (!q.length) return;
    if (audio()) p.onPlayMusic(q, start, shuffle);
    else p.onPlayVideo(shuffle ? [...q].sort(() => Math.random() - 0.5) : q, shuffle ? 0 : start);
  };
  /** Move an item, then save the whole order. */
  const move = (from: number, to: number) => {
    const l = [...items()];
    if (to < 0 || to >= l.length || from === to) return;
    const [it] = l.splice(from, 1);
    l.splice(to, 0, it!);
    setData((d) => (d ? { ...d, items: l } : d));
    void save("/p/media/collection/order", { items: refs(l) });
  };
  const remove = (it: Item) => void save("/p/media/collection/remove", { items: [{ library: it.library!, item: it.id }] });

  return (
    <div class="md-hero mc-coll">
      <Show when={editing() && c()}>
        {(collection) => <MetadataEditor sdk={p.sdk} target={{ collection: collection() }} onClose={() => setEditing(false)} onSaved={async () => {
          await load();
          p.onChanged();
        }} />}
      </Show>
      <Show when={error()}>
        <p class="md-error">{error()}</p>
      </Show>
      <Show when={c()} fallback={<Show when={!error()}><div class="md-empty">Loading…</div></Show>}>
        {(col) => (
          <>
            <div class="md-hero-body">
              <div class="md-hero-poster mc-coll-cover">
                <Mosaic sdk={p.sdk} covers={col().poster ? [col().poster!] : [...new Set(items().map((i) => i.poster).filter(Boolean) as string[])].slice(0, 4)} kind={col().kind} name={col().name} size={400} />
              </div>
              <div class="md-hero-text">
                <div class="md-kicker">{KIND_LABEL[col().kind]}</div>
                <h1>{col().name}</h1>
                <Show when={col().overview}>{(description) => <p class="md-overview">{description()}</p>}</Show>
                <div class="md-meta">
                  {[
                    `${items().length} item${items().length === 1 ? "" : "s"}`,
                    total() ? runtime(total()) : "",
                    col().mine ? "" : `by ${col().owner_name ?? "someone"}`,
                    col().shared ? "everyone in the workspace sees it" : "only you see it",
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </div>
                <Show when={col().missing}>
                  <p class="md-muted mc-small">
                    {col().missing} item{col().missing === 1 ? " is" : "s are"} not shown: gone from {col().missing === 1 ? "its library" : "their libraries"}, or in a folder you cannot open.
                  </p>
                </Show>
                <div class="md-row">
                  <button type="button" class="md-btn primary md-nav md-focus-first" disabled={!playable().length} onClick={() => play(0)}>
                    <Icon name="play" size={18} /> Play
                  </button>
                  <button type="button" class="md-btn md-nav" disabled={playable().length < 2} onClick={() => play(0, true)}>
                    <Icon name="shuffle" size={18} /> Shuffle
                  </button>
                  <Show when={col().can_change}>
                    <Show when={items().length > 0}>
                      <button type="button" class="md-btn md-nav" onClick={() => setAddingItems(true)}>
                        <Icon name="addto" size={18} /> Add items
                      </button>
                    </Show>
                    <button type="button" class="md-btn md-nav" onClick={() => setEditing(true)}><Icon name="edit" size={18} /> Edit metadata</button>
                    <button
                      type="button"
                      class="md-btn md-nav"
                      title={col().shared ? "Make it only yours" : "Let everyone in the workspace see it"}
                      onClick={() => void save("/p/media/collection/update", { shared: !col().shared })}
                    >
                      <Icon name={col().shared ? "people" : "lock"} size={18} /> {col().shared ? "Shared" : "Only you"}
                    </button>
                    <Show
                      when={deleting()}
                      fallback={
                        <button type="button" class="md-btn md-nav" onClick={() => setDeleting(true)}>
                          <Icon name="trash" size={18} /> Delete
                        </button>
                      }
                    >
                      <button
                        type="button"
                        class="md-btn md-nav mc-danger"
                        onClick={async () => {
                          try {
                            await json(p.sdk, "/p/media/collection/delete", { id: p.id });
                            p.onChanged();
                            p.onGone();
                          } catch (e) {
                            setError(message(e));
                          }
                        }}
                      >
                        Delete “{col().name}”? The files stay.
                      </button>
                      <button type="button" class="md-btn md-nav" onClick={() => setDeleting(false)}>
                        Keep
                      </button>
                    </Show>
                  </Show>
                </div>
              </div>
            </div>
            <Show when={items().length} fallback={
              <section class="mc-empty-state">
                <span class="mc-empty-icon"><Icon name={col().kind === "playlist" ? "music" : col().kind === "album" ? "image" : "stack"} size={30} /></span>
                <h2>No items yet</h2>
                <p>{col().can_change ? `Search this library to add ${SEARCH_LABEL[p.mediaKind]}.` : "This collection does not have any items yet."}</p>
                <Show when={col().can_change}>
                  <button type="button" class="md-btn primary md-nav" onClick={() => setAddingItems(true)}><Icon name="search" size={18} /> Find items</button>
                </Show>
              </section>
            }>
              <Show
                when={col().kind === "playlist"}
                fallback={
                  <section class="md-shelf">
                    <div class="md-wall-head">
                      <h2>In this {KIND_LABEL[col().kind].toLowerCase()}</h2>
                      <MediaSelect label="Sort" value={sort()} onChange={(value) => setSort(value as never)} options={[{ value: "manual", label: "As added" }, { value: "title", label: "A–Z" }, { value: "year", label: "Year" }]} />
                    </div>
                    <div class="md-wall">
                      <For each={shown()}>
                        {(it) => (
                          <div class="mc-coll-cell">
                            <button type="button" class={["md-tile md-nav", { watched: watched(it) }]} onClick={() => p.onOpenItem(it)} title={it.title}>
                              <div class="md-tile-art">
                                <Show when={artUrl(p.sdk, it.poster, 360)} fallback={<div class="md-art md-art-ph"><span>{it.title}</span></div>}>
                                  {(src) => <img class="md-art" src={src()} alt="" loading="lazy" />}
                                </Show>
                                <Show when={watched(it)}>
                                  <span class="md-check" title="Watched"><Icon name="check" size={15} /></span>
                                </Show>
                              </div>
                              <div class="md-tile-title">{it.title}</div>
                              <div class="md-tile-sub">{[it.year, it.library !== p.library ? it.library_title : ""].filter(Boolean).join(" · ")}</div>
                            </button>
                            <Show when={hasMetadataEditor(it)}>
                              <button type="button" class="mc-icon-btn mc-coll-edit md-nav" aria-label={`Edit ${it.title}`} onClick={() => p.onEditItem(it)}><Icon name="edit" size={17} /></button>
                            </Show>
                            <Show when={col().can_change}>
                              <button type="button" class="mc-icon-btn mc-coll-remove md-nav" title={`Take “${it.title}” out`} onClick={() => remove(it)}>
                                <Icon name="close" size={16} />
                              </button>
                            </Show>
                          </div>
                        )}
                      </For>
                    </div>
                  </section>
                }
              >
                <ol class="md-tracks mc-playlist">
                  <For each={items()}>
                    {(it, i) => (
                      <li
                        draggable={col().can_change ? "true" : "false"}
                        class={{ dragging: dragging() === i() }}
                        onDragStart={(e) => {
                          setDragging(i());
                          e.dataTransfer!.effectAllowed = "move";
                          e.dataTransfer!.setData("text/plain", String(i()));
                        }}
                        onDragOver={(e) => {
                          if (dragging() === undefined) return;
                          e.preventDefault();
                          e.dataTransfer!.dropEffect = "move";
                        }}
                        onDrop={(e) => {
                          e.preventDefault();
                          const from = dragging();
                          setDragging(undefined);
                          if (from !== undefined) move(from, i());
                        }}
                        onDragEnd={() => setDragging(undefined)}
                      >
                        <Show when={col().can_change}>
                          <span class="mc-grip" title="Drag to reorder (or Alt+↑/↓)">
                            <Icon name="grip" size={18} />
                          </span>
                        </Show>
                        <button
                          type="button"
                          class="md-track md-nav"
                          aria-current={p.selectedSong(it) ? "true" : undefined}
                          onClick={() => play(playable().indexOf(it))}
                          onKeyDown={(e) => {
                            if (!col().can_change || !e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
                            e.preventDefault();
                            e.stopPropagation();
                            const to = i() + (e.key === "ArrowUp" ? -1 : 1);
                            move(i(), to);
                            requestAnimationFrame(() => document.querySelectorAll<HTMLElement>(".mc-playlist .md-track")[to]?.focus());
                          }}
                        >
                          <span class="md-track-n">{i() + 1}</span>
                          <Show when={artUrl(p.sdk, it.poster, 96)} fallback={<span class="mc-thumb mc-ph"><Icon name={it.kind === "track" ? "note" : "clips"} size={18} /></span>}>
                            {(src) => <img class="mc-thumb" src={src()} alt="" loading="lazy" />}
                          </Show>
                          <span class="md-track-title">
                            {it.title}
                            <span class="md-muted"> — {[it.artist, it.album ?? it.library_title].filter(Boolean).join(" · ")}</span>
                          </span>
                          <span class="md-muted">{formatDuration(it.duration)}</span>
                        </button>
                        <Show when={hasMetadataEditor(it)}>
                          <button type="button" class="mc-icon-btn md-nav mc-edit-item" aria-label={`Edit ${it.title}`} onClick={() => p.onEditItem(it)}><Icon name="edit" size={17} /></button>
                        </Show>
                        <DownloadLink sdk={p.sdk} item={it} class="mc-icon-btn md-nav mc-row-action" compact />
                        <Show when={col().can_change}>
                          <button type="button" class="mc-icon-btn md-nav" title={`Take “${it.title}” out`} onClick={() => remove(it)}>
                            <Icon name="close" size={16} />
                          </button>
                        </Show>
                      </li>
                    )}
                  </For>
                </ol>
              </Show>
            </Show>
          </>
        )}
      </Show>
      <Show when={addingItems() && c()}>
        {(collection) => <CollectionItemSearch
          sdk={p.sdk}
          id={p.id}
          library={p.library}
          libraryTitle={p.libraryTitle}
          mediaKind={p.mediaKind}
          libraryItems={p.libraryItems}
          items={items}
          onClose={() => setAddingItems(false)}
          onAdded={async () => { p.onChanged(); await load(); }}
        />}
      </Show>
    </div>
  );
}
