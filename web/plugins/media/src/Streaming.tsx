import { For, Show, createSignal, onCleanup } from "solid-js";
import type { Sdk } from "@stilla/sdk";
import { Icon } from "./Icon";
import { GalleryBrowser } from "./GalleryBrowser";

interface Provider {
  id: string;
  name: string;
  description: string;
  key_help: string;
  homepage: string;
  needs_key: boolean;
  enabled: boolean;
  available: boolean;
  categories: { id: string; title: string }[];
}

interface Title {
  id: string;
  title: string;
  kind: "video" | "series";
  summary: string;
  byline: string;
  artwork?: string | null;
}

type Playback = { kind: "direct"; url: string } | { kind: "embed"; url: string; page: string } | { kind: "external"; page: string };
interface Episode { number: number; title: string; playback: Playback }
interface Season { number: number; title: string; episodes: Episode[] }
interface Detail { title: Title; playback: Playback | null; seasons: Season[]; source: string | null }
interface Page { items: Title[]; next: string | null }

const PREVIEW_LIMIT = 8;

function https(value: string | null | undefined) {
  if (!value) return undefined;
  try {
    const url = new URL(value);
    if (url.protocol === "https:" && !url.username && !url.password) return url.href;
  } catch {
    // Ignore malformed provider links.
  }
}

export function StreamingApp({ sdk }: { sdk: Sdk }) {
  const [provider, setProvider] = createSignal<Provider>();
  const [category, setCategory] = createSignal("");
  const [query, setQuery] = createSignal("");
  const [search, setSearch] = createSignal("");
  const [items, setItems] = createSignal<Title[]>([]);
  const [cursor, setCursor] = createSignal<string | null>(null);
  const [detail, setDetail] = createSignal<Detail>();
  const [season, setSeason] = createSignal(0);
  const [playing, setPlaying] = createSignal<{ title: string; playback: Playback }>();
  const [loading, setLoading] = createSignal(false);
  const [error, setError] = createSignal("");
  const [playerError, setPlayerError] = createSignal("");
  const [settings, setSettings] = createSignal(false);
  const [galleryPicker, setGalleryPicker] = createSignal(false);
  const preferredProvider = new URLSearchParams(window.location.search).get("provider") ?? undefined;
  const isSearching = () => search().trim().length > 0;
  let searchInput: HTMLInputElement | undefined;
  const returnPath = () => new URLSearchParams(window.location.search).get("path") ?? "/";
  const filesHref = () => {
    const path = returnPath().split("/").filter(Boolean).map(encodeURIComponent).join("/");
    const workspace = new URLSearchParams(window.location.search).get("ws") ?? sdk.client.workspace ?? "";
    return `/f/${path}?ws=${encodeURIComponent(workspace)}`;
  };
  let request: AbortController | undefined;
  document.documentElement.classList.add("immersive");
  onCleanup(() => document.documentElement.classList.remove("immersive"));
  onCleanup(() => request?.abort());

  const load = async <T,>(operation: (signal: AbortSignal) => Promise<T>, apply: (result: T) => void) => {
    request?.abort();
    const current = new AbortController();
    request = current;
    setError("");
    setLoading(true);
    try {
      const result = await operation(current.signal);
      if (!current.signal.aborted) apply(result);
    } catch (err) {
      if (!current.signal.aborted) setError(err instanceof Error ? err.message : String(err));
    } finally {
      if (request === current) setLoading(false);
    }
  };

  const get = <T,>(path: string, signal: AbortSignal) => sdk.client.json<T>("/p/media/streaming/" + path, { signal });
  const browse = (selected: Provider, next?: string) => {
    setDetail(undefined);
    setPlaying(undefined);
    if (!next) {
      setItems([]);
      setCursor(null);
    }
    const params = new URLSearchParams({ provider: selected.id, q: search() });
    if (category()) params.set("category", category());
    if (next) params.set("cursor", next);
    void load((signal) => get<Page>("browse?" + params, signal), (page) => {
      setItems((previous) => next ? [...previous, ...page.items.filter((item) => !previous.some((old) => old.id === item.id))] : page.items);
      setCursor(page.next);
    });
  };

  const choose = (selected: Provider) => {
    request?.abort();
    setLoading(false);
    setError("");
    setProvider(selected);
    setDetail(undefined);
    setPlaying(undefined);
    setCategory("");
    setQuery("");
    setSearch("");
    setItems([]);
    setCursor(null);
    setSettings(false);
    if (selected.available) browse(selected);
  };

  const showProviders = (list: Provider[], preferred?: string) => {
    const selected = list.find((item) => item.id === preferred) ?? list.find((item) => item.available) ?? list[0];
    if (selected) choose(selected);
  };
  void load(
    (signal) => get<{ providers: Provider[] }>("providers", signal),
    ({ providers }) => showProviders(providers, preferredProvider),
  );

  const save = (selected: Provider, change: { key?: string; enabled?: boolean }) => void load(async (signal) => {
    await sdk.client.json("/p/media/services", {
      method: "POST",
      signal,
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ id: selected.id, ...change }),
    });
    return get<{ providers: Provider[] }>("providers", signal);
  }, ({ providers }) => showProviders(providers, selected.id));

  const open = (item: Title) => {
    const selected = provider();
    if (!selected) return;
    const params = new URLSearchParams({ provider: selected.id, id: item.id });
    void load((signal) => get<Detail>("detail?" + params, signal), (result) => {
      setSeason(0);
      setDetail(result);
    });
  };

  const play = (title: string, playback: Playback) => {
    setPlayerError("");
    setPlaying({ title, playback });
  };

  const TitleCard = (props: { item: Title }) => <button type="button" class="ms-card" onClick={() => open(props.item)}>
    <div class="ms-art">
      <Icon name={props.item.kind === "series" ? "tv" : "film"} size={32} />
      <Show when={https(props.item.artwork)}>{(src) =>
        <img src={src()} alt="" loading="lazy" referrerpolicy="no-referrer" onError={(event) => { event.currentTarget.hidden = true; }} />
      }</Show>
    </div>
    <span class="ms-card-label">
      <strong>{props.item.title}</strong>
      <small>{props.item.kind === "series" ? "Series" : props.item.byline}</small>
    </span>
  </button>;

  function Player(props: { title: string; playback: Playback }) {
    const playback = props.playback;
    const url = playback.kind === "external" ? undefined : https(playback.url);
    if (playback.kind === "external") return null;
    if (!url) return <p role="alert">The playback link is unavailable.</p>;
    return <div class="ms-player">
      <Show when={playback.kind === "direct"} fallback={
        <iframe src={url} title={props.title} allow="autoplay; encrypted-media; picture-in-picture; fullscreen"
          allowfullscreen referrerpolicy="strict-origin-when-cross-origin" />
      }>
        <video src={url} title={props.title} controls autoplay playsinline onError={() => setPlayerError("This video could not be played.")} />
      </Show>
    </div>;
  }

  return <div class="md-app ms-page" data-kind="streaming">
    <header class="mc-top ms-gallery-top">
      <button type="button" class="mc-brand" onClick={() => { setDetail(undefined); setPlaying(undefined); }} title="Browse streaming">
        <span class="mc-kind"><Icon name="clips" size={28} /></span>
        <span class="mc-brand-title">Streaming</span>
        <span class="mc-status">{provider()?.name ?? "Free media sources"}</span>
      </button>
      <button type="button" class="mc-icon-btn mc-more-media" aria-label="Browse media galleries" title="Browse media galleries"
        aria-expanded={galleryPicker() ? "true" : "false"} onClick={() => setGalleryPicker(true)}>
        <Icon name="galleries" size={23} />
      </button>
      <span class="md-grow" />
      <nav class="mc-actions" aria-label="Streaming actions">
        <Show when={provider()?.available && !detail()}>
          <button type="button" class="mc-action md-nav" title={`Search ${provider()?.name ?? "catalog"}`} onClick={() => searchInput?.focus()}>
            <span><Icon name="search" size={24} /></span>Search
          </button>
        </Show>
        <button type="button" class="mc-action md-nav" title="Back to files" onClick={() => sdk.navigate(filesHref())}>
          <span><Icon name="files" size={24} /></span>Files
        </button>
      </nav>
    </header>
    <div class="ms-content">
    <header class="ms-header">
      <div class="ms-heading"><div><h1>{provider()?.name ?? "Streaming"}</h1><p>{provider()?.description ?? "Explore free films, series, and videos from connected sources."}</p></div></div>
      <Show when={provider()}>
        <button type="button" class="ms-plain" aria-expanded={settings() ? "true" : "false"} onClick={() => setSettings(!settings())}>Provider settings</button>
      </Show>
    </header>
    <Show when={error()}><p class="ms-error" role="alert">{error()}</p></Show>
    <Show when={loading()}><p class="ms-status" role="status">Loading…</p></Show>
    <Show when={!loading() && !error() && !provider()}><p class="ms-status">No streaming providers are registered.</p></Show>
    <Show when={provider()} keyed>{(selected) => <>
      <Show when={settings() || !selected.available}>
        <section class="ms-setup" aria-label={selected.name + " setup"}>
          <Show when={selected.key_help}>
            <h2>{selected.needs_key ? "Connect " + selected.name : selected.name + " API key"}</h2>
            <p>{selected.key_help} Workspace admins can manage this key.</p>
            <Show when={https(selected.homepage)}>{(href) =>
              <a href={href()} target="_blank" rel="noopener noreferrer">API setup guide ↗</a>
            }</Show>
            <form onSubmit={(event) => {
              event.preventDefault();
              const key = String(new FormData(event.currentTarget).get("key") ?? "").trim();
              if (key) save(selected, { key, enabled: true });
            }}>
              <input type="password" name="key" placeholder={selected.needs_key ? "API key" : "Enter a replacement key"} aria-label="API key" required maxlength={256} autocomplete="off" />
              <button type="submit" class="ms-action" disabled={loading()}>Save key</button>
              <Show when={!selected.needs_key}>
                <button type="button" class="ms-plain" disabled={loading()} onClick={() => save(selected, { key: "" })}>Remove key</button>
              </Show>
            </form>
          </Show>
          <Show when={!selected.needs_key}>
            <button type="button" class="ms-plain" disabled={loading()} onClick={() => save(selected, { enabled: !selected.enabled })}>
              {selected.enabled ? "Disable for this workspace" : "Enable for this workspace"}
            </button>
          </Show>
        </section>
      </Show>
      <Show when={selected.available}>
        <Show when={detail()} keyed fallback={<>
          <form class="ms-search" onSubmit={(event) => {
            event.preventDefault();
            setSearch(query().trim());
            browse(selected);
          }}>
            <input type="search" aria-label={"Search " + selected.name} placeholder={"Search " + selected.name} maxlength={120}
              ref={(element) => { searchInput = element; }} value={query()} onInput={(event) => setQuery(event.currentTarget.value)} />
            <button type="submit" class="ms-action">Search</button>
          </form>
          <div class="ms-categories" role="group" aria-label="Categories">
            <button type="button" aria-pressed={!category() ? "true" : "false"} onClick={() => { setCategory(""); browse(selected); }}>All</button>
            <For each={selected.categories}>{(item) =>
              <button type="button" aria-pressed={category() === item.id ? "true" : "false"} onClick={() => { setCategory(item.id); browse(selected); }}>{item.title}</button>
            }</For>
          </div>
          <Show when={!loading() && !error() && items().length === 0 && !isSearching()}>
            <p class="ms-status">No titles found.</p>
          </Show>
          <Show when={isSearching()} fallback={<>
            <section class="ms-shelf" aria-label="Popular titles">
              <div class="ms-shelf-heading">
                <h2>{category() ? selected.categories.find((item) => item.id === category())?.title ?? "Popular titles" : "Popular titles"}</h2>
                <p>Search to explore the full {selected.name} catalog.</p>
              </div>
              <div class="ms-grid ms-preview-grid">
                <For each={items().slice(0, PREVIEW_LIMIT)}>{(item) => <TitleCard item={item} />}</For>
              </div>
            </section>
          </>}>
            <section class="ms-results" aria-label="Search results">
              <div class="ms-shelf-heading">
                <h2>Results for “{search()}”</h2>
                <p>{items().length} title{items().length === 1 ? "" : "s"} loaded</p>
              </div>
              <Show when={!loading() && !error() && items().length === 0}>
                <p class="ms-status">No matches on {selected.name}.</p>
              </Show>
              <div class="ms-grid">
                <For each={items()}>{(item) => <TitleCard item={item} />}</For>
              </div>
            </section>
          </Show>
          <Show when={isSearching() && cursor()}>{(next) =>
            <button type="button" class="ms-action ms-more" disabled={loading()} onClick={() => browse(selected, next())}>Load more</button>
          }</Show>
        </>}>{(item) => <section class="ms-detail">
          <button type="button" class="ms-plain" onClick={() => { setDetail(undefined); setPlaying(undefined); }}>← Browse {selected.name}</button>
          <div class="ms-detail-head">
            <div>
              <h2>{item.title.title}</h2>
              <p class="ms-byline">{item.title.byline}</p>
              <Show when={item.title.summary}><p class="ms-summary">{item.title.summary}</p></Show>
              <Show when={item.playback} keyed>{(playback) =>
                playback.kind === "external"
                  ? <Show when={https(playback.page)}>{(href) => <a class="ms-action" href={href()} target="_blank" rel="noopener noreferrer">Watch on {selected.name} ↗</a>}</Show>
                  : <button type="button" class="ms-action" onClick={() => play(item.title.title, playback)}>Play video</button>
              }</Show>
              <Show when={https(item.source)}>{(href) =>
                <a class="ms-source" href={href()} target="_blank" rel="noopener noreferrer">About this title ↗</a>
              }</Show>
            </div>
            <Show when={!playing() && https(item.title.artwork)}>{(src) =>
              <img class="ms-detail-art" src={src()} alt="" referrerpolicy="no-referrer" onError={(event) => { event.currentTarget.hidden = true; }} />
            }</Show>
          </div>
          <Show when={playing()} keyed>{(active) => <>
            <Show when={item.seasons.length}><h3>{active.title}</h3></Show>
            <Player title={active.title} playback={active.playback} />
            <Show when={playerError()}><p class="ms-error" role="alert">{playerError()}</p></Show>
            <Show when={active.playback.kind === "embed" && https(active.playback.page)}>{(page) =>
              <a class="ms-source" href={page()} target="_blank" rel="noopener noreferrer">Open original player ↗</a>
            }</Show>
          </>}</Show>
          <Show when={item.seasons.length}>
            <label class="ms-season">Season <select value={season()} onChange={(event) => setSeason(Number(event.currentTarget.value))}>
              <For each={item.seasons}>{(entry, index) => <option value={index()}>{entry.title || `Season ${entry.number}`}</option>}</For>
            </select></label>
            <ol class="ms-episodes">
              <For each={item.seasons[season()]?.episodes}>{(episode) => <li>
                <span>{episode.number}. {episode.title}</span>
                <Show when={episode.playback.kind !== "external"} fallback={
                  <Show when={episode.playback.kind === "external" && https(episode.playback.page)}>{(href) =>
                    <a class="ms-action" href={href()} target="_blank" rel="noopener noreferrer">Watch ↗</a>
                  }</Show>
                }>
                  <button type="button" class="ms-action" aria-label={"Play " + episode.title}
                    onClick={() => play(episode.title, episode.playback)}>Play</button>
                </Show>
              </li>}</For>
            </ol>
          </Show>
        </section>}</Show>
      </Show>
    </>}</Show>
    </div>
    <Show when={galleryPicker()}><GalleryBrowser sdk={sdk} path={returnPath()} onClose={() => setGalleryPicker(false)} /></Show>
  </div>;
}
