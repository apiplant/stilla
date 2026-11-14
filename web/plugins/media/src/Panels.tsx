import { MediaSelect } from "./MediaSelect";
// The media centre's side panels: Get more (downloaders), Sources (the
// metadata providers and downloaders, their order and keys), Fix match.

import { For, Show, createSignal, onCleanup } from "solid-js";
import type { Sdk } from "@stilla/sdk";
import { GalleryAppearance, type ArtworkFit } from "./Appearance";
import { Icon } from "./Icon";
import { artUrl, type Item, type Library } from "./api";

interface ServiceInfo {
  id: string;
  name: string;
  description: string;
  kinds: string[];
  key: "none" | "optional" | "required";
  key_help: string;
  homepage: string;
}
interface ServiceRow {
  type: "metadata" | "downloader" | "subtitles" | "lyrics";
  info: ServiceInfo;
  enabled: boolean;
  has_key: boolean;
  usable: boolean;
  available: boolean;
  position: number;
  config?: { cookies?: string | null; cookies_from_browser?: string | null };
  cookies_file?: boolean;
}
interface Candidate {
  source: string;
  id: string;
  title: string;
  subtitle: string;
  thumb?: string | null;
  size?: number | null;
  kind?: string | null;
  year?: number | null;
  page?: string | null;
  license?: string | null;
}
interface Job {
  id: string;
  title: string;
  source: string;
  original_url?: string | null;
  folder: string;
  status: string;
  received: number;
  total?: number | null;
  percent?: number | null;
  files: string[];
  error?: string | null;
}

const size = (n?: number | null) => {
  if (!n) return "";
  const u = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let v = n;
  while (v >= 1024 && i < u.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(v >= 10 || i === 0 ? 0 : 1)} ${u[i]}`;
};

export async function json<T>(sdk: Sdk, url: string, body?: unknown): Promise<T> {
  const res = await sdk.fetch(url, body === undefined ? {} : { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
  const out = await res.json();
  if (!res.ok) throw new Error(out?.error ?? res.statusText);
  return out as T;
}

export function Drawer(p: { title: string; onClose: () => void; children: unknown; wide?: boolean; left?: boolean }) {
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.stopPropagation();
      p.onClose();
    }
  };
  document.addEventListener("keydown", onKey, true);
  onCleanup(() => document.removeEventListener("keydown", onKey, true));
  return (
    <>
      <div class="mc-scrim" onClick={() => p.onClose()} />
      <aside class={["mc-drawer", { wide: p.wide, "mc-drawer-left": p.left }]} role="dialog" aria-label={p.title}>
        <header class="mc-drawer-head">
          <h2>{p.title}</h2>
          <button type="button" class="mc-icon-btn" title="Close (Esc)" onClick={() => p.onClose()}>
            <Icon name="close" size={20} />
          </button>
        </header>
        <div class="mc-drawer-body">{p.children as never}</div>
      </aside>
    </>
  );
}

/** Search a source or paste a link; pick results; download into the library. */
export function GetMore(p: { sdk: Sdk; library: Library; onClose: () => void; onDone: () => void }) {
  const kindFor = { movies: "video", tv: "video", music: "audio", videos: "video" } as Record<string, string>;
  const [q, setQ] = createSignal("");
  const [source, setSource] = createSignal("");
  const [sources, setSources] = createSignal<ServiceRow[]>([]);
  const [searchedUrl, setSearchedUrl] = createSignal<string>();
  const [results, setResults] = createSignal<Candidate[]>();
  const [errors, setErrors] = createSignal<{ source: string; error: string }[]>([]);
  const [picked, setPicked] = createSignal<Set<string>>(new Set());
  const [busy, setBusy] = createSignal(false);
  const [jobs, setJobs] = createSignal<Job[]>([]);
  const [resuming, setResuming] = createSignal<Set<string>>(new Set());
  const [ownFolder, setOwnFolder] = createSignal(p.library.kind === "movies");
  const [message, setMessage] = createSignal("");
  const loadSources = () => void json<{ services: ServiceRow[] }>(p.sdk, "/p/media/services")
    .then((result) => setSources(result.services.filter((row) => row.type === "downloader")))
    .catch((err) => setMessage(err instanceof Error ? err.message : String(err)));
  loadSources();
  const sourceName = (id: string) => sources().find((row) => row.info.id === id)?.info.name ?? id;
  const jobLabels: Record<string, string> = { running: "Downloading", done: "Completed", failed: "Failed", cancelled: "Cancelled", queued: "Queued", error: "Failed" };
  const key = (c: Candidate) => `${c.source}|${c.id}`;

  const search = async (e?: Event) => {
    e?.preventDefault();
    const searchTerm = q().trim();
    if (!searchTerm) return;
    setBusy(true);
    setResults(undefined);
    setPicked(new Set<string>());
    try {
      const r = await json<{ candidates: Candidate[]; errors: { source: string; error: string }[] }>(
        p.sdk,
        `/p/downloads/search?q=${encodeURIComponent(searchTerm)}&source=${source()}&kind=${kindFor[p.library.kind] ?? ""}`,
      );
      setSearchedUrl(/^https?:\/\//i.test(searchTerm) ? searchTerm : undefined);
      setResults(r.candidates);
      setErrors(r.errors);
    } catch (err) {
      setErrors([{ source: "", error: err instanceof Error ? err.message : String(err) }]);
      setResults([]);
    } finally {
      setBusy(false);
    }
  };

  const pollJobs = async () => {
    try {
      const r = await json<{ jobs: Job[] }>(
        p.sdk,
        `/p/downloads/jobs?folder=${encodeURIComponent(p.library.path)}`,
      );
      const before = jobs().filter((j) => j.status === "running").length;
      setJobs(r.jobs);
      if (before && !r.jobs.some((j) => j.status === "running")) p.onDone();
    } catch {
      /* next tick */
    }
  };
  void pollJobs();
  const timer = setInterval(() => void pollJobs(), 1500);
  onCleanup(() => clearInterval(timer));

  const download = async () => {
    const chosen = (results() ?? []).filter((c) => picked().has(key(c)));
    for (const c of chosen) {
      const sub = ownFolder() ? (c.year ? `${c.title} (${c.year})` : c.title) : undefined;
      try {
        await json(p.sdk, "/p/downloads/start", { source: c.source, id: c.id, folder: p.library.path, subfolder: sub, title: c.title, original_url: searchedUrl() ?? c.page });
      } catch (err) {
        setMessage(err instanceof Error ? err.message : String(err));
      }
    }
    setPicked(new Set<string>());
    void pollJobs();
  };

  return (
    <Drawer title="Downloader" wide onClose={p.onClose}>
      <form class="mc-search" onSubmit={search}>
        <input
          class="mc-input mc-grow"
          placeholder="Search, or paste a link (mega.nz, archive.org, a video page, a file URL)"
          value={q()}
          onInput={(e) => setQ(e.currentTarget.value)}
          ref={(el) => requestAnimationFrame(() => el.focus())}
        />
        <MediaSelect label="Source" value={source()} onChange={setSource} options={[{ value: "", label: "All sources" }, ...sources().filter((row) => row.usable).map((row) => ({ value: row.info.id, label: row.info.name }))]} />
        <button type="submit" class="mc-btn primary" disabled={busy()}>
          {busy() ? "Searching…" : "Search"}
        </button>
      </form>
      <Show when={errors().length}>
        <For each={errors()}>{(e) => <p class="mc-error">{e.source ? `${sourceName(e.source)}: ` : ""}{e.error}</p>}</For>
      </Show>
      <Show when={message()}>
        <p class="mc-error">{message()}</p>
      </Show>
      <Show when={results()}>
        {(list) => (
          <Show when={list().length} fallback={<p class="mc-muted">Nothing found.</p>}>
            <div class="mc-pick-bar">
              <span>{picked().size} selected</span>
              <label class="mc-check">
                <input type="checkbox" checked={ownFolder()} onChange={(e) => setOwnFolder(e.currentTarget.checked)} />
                Each in its own folder (“Title (Year)”)
              </label>
              <span class="mc-grow" />
              <button type="button" class="mc-btn primary" disabled={!picked().size} onClick={() => void download()}>
                Download {picked().size || ""} into {p.library.title}
              </button>
            </div>
            <div class="mc-results">
              <For each={list()}>
                {(c) => (
                  <label class={["mc-result", { on: picked().has(key(c)) }]}>
                    <input
                      type="checkbox"
                      checked={picked().has(key(c))}
                      onChange={() => {
                        const s = new Set(picked());
                        if (s.has(key(c))) s.delete(key(c));
                        else s.add(key(c));
                        setPicked(s);
                      }}
                    />
                    <Show when={c.thumb} fallback={<div class="mc-result-thumb mc-ph">{sourceName(c.source)}</div>}>
                      <img class="mc-result-thumb" src={c.thumb!} alt="" loading="lazy" referrerpolicy="no-referrer" />
                    </Show>
                    <div class="mc-result-text">
                      <b>{c.title}</b>
                      <span class="mc-muted">{[c.subtitle, size(c.size)].filter(Boolean).join(" · ")}</span>
                      <span class="mc-muted mc-small">
                        {sources().find((s) => s.info.id === c.source)?.info.name ?? c.source}
                        <Show when={c.license}> · License: {c.license!.replace(/^https?:\/\//, "")}</Show>
                        <Show when={c.page}>
                          {" · "}
                          <a href={c.page!} target="_blank" rel="noopener noreferrer" onClick={(e) => e.stopPropagation()}>
                            Source page
                          </a>
                        </Show>
                      </span>
                    </div>
                  </label>
                )}
              </For>
            </div>
          </Show>
        )}
      </Show>
      <Show when={jobs().length}>
        <h3 class="mc-sub">Downloads</h3>
        <div class="mc-jobs">
          <For each={jobs()}>
            {(j) => {
              const pct = () => j.percent ?? (j.total ? (100 * j.received) / j.total : undefined);
              return (
                <div class={["mc-job", j.status]}>
                  <div class="mc-job-head">
                    <b>{j.title}</b>
                    <span class="mc-muted">
                      {j.status === "running" ? (pct() !== undefined ? `${pct()!.toFixed(0)}%` : size(j.received)) : (jobLabels[j.status] ?? j.status.charAt(0).toUpperCase() + j.status.slice(1))}
                    </span>
                    <Show when={j.status === "running"}>
                      <button type="button" class="mc-link" onClick={() => void json(p.sdk, "/p/downloads/cancel", { id: j.id }).then(pollJobs)}>
                        Cancel
                      </button>
                    </Show>
                    <Show when={j.status === "failed" || j.status === "cancelled"}>
                      <button
                        type="button"
                        class="mc-link"
                        disabled={resuming().has(j.id)}
                        onClick={() => {
                          const next = new Set(resuming());
                          next.add(j.id);
                          setResuming(next);
                          void json(p.sdk, "/p/downloads/resume", { id: j.id })
                            .then(pollJobs)
                            .catch((err) => setMessage(err instanceof Error ? err.message : String(err)))
                            .finally(() => {
                              const remaining = new Set(resuming());
                              remaining.delete(j.id);
                              setResuming(remaining);
                            });
                        }}
                      >
                        {resuming().has(j.id) ? "Resuming…" : "Resume"}
                      </button>
                    </Show>
                  </div>
                  <div class="mc-bar">
                    <div style={{ width: `${j.status === "done" ? 100 : (pct() ?? 5)}%` }} />
                  </div>
                  <div class="mc-job-source mc-small">
                    <Show when={j.original_url}>{(url) =>
                      <a href={url()} target="_blank" rel="noopener noreferrer">{url()}</a>
                    }</Show>
                    <span class="mc-muted" title="Save location">{j.files.length === 1 ? j.files[0] : j.folder}</span>
                  </div>
                  <Show when={j.error}>
                    <div class="mc-error mc-small">{j.error}</div>
                  </Show>
                </div>
              );
            }}
          </For>
        </div>
      </Show>
    </Drawer>
  );
}

/** Every metadata provider and downloader: on/off, order, keys. */
export function Sources(p: { sdk: Sdk; onlyYtDlp?: boolean; onClose: () => void; onChanged: () => void }) {
  const [rows, setRows] = createSignal<ServiceRow[]>([]);
  const [error, setError] = createSignal("");
  const [keyFor, setKeyFor] = createSignal<string>();
  const [cookiesFor, setCookiesFor] = createSignal<string | undefined>(() => p.onlyYtDlp ? "ytdlp" : undefined);
  const [cookiesFile, setCookiesFile] = createSignal<File>();
  const load = async () => {
    const r = await json<{ services: ServiceRow[] }>(p.sdk, "/p/media/services");
    setRows(r.services.sort((a, b) => a.type.localeCompare(b.type) || a.position - b.position));
  };
  void load().catch((err) => setError(err instanceof Error ? err.message : String(err)));
  const save = async (id: string, change: Record<string, unknown>) => {
    setError("");
    try {
      await json(p.sdk, "/p/media/services", { id, ...change });
      await load();
      p.onChanged();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  const uploadCookies = async () => {
    const f = cookiesFile();
    if (!f) return;
    setError("");
    try {
      const res = await p.sdk.fetch("/p/media/ytdlp/cookies", {
        method: "POST",
        headers: { "content-type": "text/plain" },
        body: await f.text(),
      });
      if (!res.ok) throw new Error((await res.text()) || res.statusText);
      setCookiesFile(undefined);
      await load();
      p.onChanged();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  const removeCookies = async () => {
    setError("");
    try {
      const res = await p.sdk.fetch("/p/media/ytdlp/cookies", { method: "DELETE" });
      if (!res.ok) throw new Error((await res.text()) || res.statusText);
      await load();
      p.onChanged();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  const move = (row: ServiceRow, d: number) => {
    const same = rows().filter((r) => r.type === row.type);
    const i = same.findIndex((r) => r.info.id === row.info.id);
    const other = same[i + d];
    if (!other) return;
    void save(row.info.id, { position: other.position }).then(() => save(other.info.id, { position: row.position }));
  };
  const Section = (q: { type: ServiceRow["type"]; title: string; note: string }) => (
    <section class="mc-section">
      <h3 class="mc-sub">{q.title}</h3>
      <p class="mc-muted mc-small">{q.note}</p>
      <For each={rows().filter((r) => r.type === q.type && (!p.onlyYtDlp || r.info.id === "ytdlp"))}>
        {(r, i) => (
          <div class={["mc-service", { off: !r.usable }]}>
            <label class="mc-switch" title={r.enabled ? "On" : "Off"}>
              <input type="checkbox" checked={r.enabled} disabled={!r.available} onChange={(e) => void save(r.info.id, { enabled: e.currentTarget.checked })} />
              <span />
            </label>
            <div class="mc-service-text">
              <b>
                {r.info.name}
                <Show when={r.info.key !== "none"}>
                  <span class={["mc-tag", { warn: r.info.key === "required" && !r.has_key }]}>
                    {r.has_key ? "Key set" : r.info.key === "required" ? "Key required" : "Key optional"}
                  </span>
                </Show>
                <Show when={r.info.id === "ytdlp"}>
                  <span class="mc-tag">{r.cookies_file ? "Cookies file uploaded" : "No cookies file"}</span>
                  <span class="mc-tag">{r.config?.cookies_from_browser ? "Browser: " + r.config.cookies_from_browser : "No browser set"}</span>
                </Show>
                <Show when={!r.available}>
                  <span class="mc-tag warn">Not installed</span>
                </Show>
              </b>
              <span class="mc-muted mc-small">
                {r.info.description} <span class="mc-faint">({r.info.kinds.join(", ")})</span>
              </span>
              <Show when={keyFor() === r.info.id}>
                <form
                  class="mc-key"
                  onSubmit={(e) => {
                    e.preventDefault();
                    const v = String(new FormData(e.currentTarget).get("key") ?? "");
                    void save(r.info.id, { key: v }).then(() => setKeyFor(undefined));
                  }}
                >
                  <p class="mc-small">{r.info.key_help}</p>
                  <input name="key" type="password" class="mc-input mc-grow" placeholder={r.has_key ? "A new key replaces the old one" : "API key"} autocomplete="off" />
                  <button type="submit" class="mc-btn primary">Save</button>
                  <Show when={r.has_key}>
                    <button type="button" class="mc-btn" onClick={() => void save(r.info.id, { key: "" })}>Remove key</button>
                  </Show>
                </form>
              </Show>
              <Show when={cookiesFor() === r.info.id}>
                <div class="mc-key">
                  <p class="mc-small">
                    Some sites ask yt-dlp to sign in (YouTube does this for some networks). Export the cookies of a browser logged
                    in to that site as a Netscape <code>cookies.txt</code> and upload it here, or name a browser installed on the
                    server. Bookmarks, passwords and history are not involved.
                  </p>
                  <label class="mc-btn mc-file">
                    {cookiesFile()?.name ?? "Choose cookies.txt"}
                    <input type="file" accept=".txt,text/plain" onChange={(e) => setCookiesFile(e.currentTarget.files?.[0])} />
                  </label>
                  <button type="button" class="mc-btn primary" disabled={!cookiesFile()} onClick={() => void uploadCookies()}>
                    Upload
                  </button>
                  <Show when={r.cookies_file}>
                    <button type="button" class="mc-btn" onClick={() => void removeCookies()}>Remove cookies</button>
                  </Show>
                </div>
                <form
                  class="mc-key"
                  onSubmit={(e) => {
                    e.preventDefault();
                    const b = String(new FormData(e.currentTarget).get("browser") ?? "").trim();
                    // Keep an uploaded file when there is one; the browser is
                    // the fallback for a machine with a logged-in browser.
                    void save(r.info.id, {
                      config: {
                        cookies: r.cookies_file ? (r.config?.cookies ?? null) : null,
                        cookies_from_browser: b || null,
                      },
                    });
                  }}
                >
                  <p class="mc-small">
                    Or read cookies from a browser on the server: <code>firefox</code>, <code>chrome</code>,{" "}
                    <code>chrome:Default</code>.
                  </p>
                  <input
                    name="browser"
                    class="mc-input mc-grow"
                    aria-label="Server browser and profile"
                    placeholder="firefox"
                    value={r.config?.cookies_from_browser ?? ""}
                    autocomplete="off"
                  />
                  <button type="submit" class="mc-btn primary">Save browser</button>
                </form>
              </Show>
            </div>
            <div class="mc-service-actions">
              <Show when={r.info.key !== "none"}>
                <button type="button" class="mc-link" onClick={() => setKeyFor(keyFor() === r.info.id ? undefined : r.info.id)}>
                  {r.has_key ? "Change key" : "Add key"}
                </button>
              </Show>
              <Show when={r.info.id === "ytdlp"}>
                <button type="button" class="mc-link" onClick={() => setCookiesFor(cookiesFor() === r.info.id ? undefined : r.info.id)}>
                  {r.cookies_file || r.config?.cookies_from_browser ? "Sign-in set" : "Sign-in"}
                </button>
              </Show>
              <Show when={r.info.homepage}>
                <a class="mc-link" href={r.info.homepage} target="_blank" rel="noopener noreferrer">site</a>
              </Show>
              <button type="button" class="mc-icon-btn small" title="Earlier" disabled={i() === 0} onClick={() => move(r, -1)}><Icon name="up" size={15} /></button>
              <button type="button" class="mc-icon-btn small" title="Later" onClick={() => move(r, 1)}><Icon name="down" size={15} /></button>
            </div>
          </div>
        )}
      </For>
    </section>
  );
  return (
    <Drawer title={p.onlyYtDlp ? "yt-dlp settings" : "Sources"} onClose={p.onClose}>
      <Show when={error()}>
        <p class="mc-error">{error()}</p>
      </Show>
      <Show when={!p.onlyYtDlp}>
      <Section type="metadata" title="Information" note="Who a film, show, album or game is: titles, plots, posters, episodes. Asked in this order; the first good match wins." />
      <Section type="subtitles" title="Subtitles" note="Where the player looks for subtitles (“Download subtitles…”). Asked in this order; subtitles made for your exact file come first." />
      <Section type="lyrics" title="Lyrics" note="Where the music player finds lyrics when a song has none next to it or in its tags. Synced lyrics follow the song." />
      </Show>
      <Section type="downloader" title="Downloads" note="Where “Get more” searches and what links it can take. Download only what you have the right to." />
      <p class="mc-muted mc-small">More sources come from plugins. API keys and cookies are kept for this workspace and never shown again.</p>
    </Drawer>
  );
}

/** Pick the right database entry for an item, or say there is none. */
export function FixMatch(p: { sdk: Sdk; library: Library; item: Item; onClose: () => void; onDone: () => void }) {
  type Cand = { provider: string; id: string; title: string; year?: number | null; subtitle: string; poster?: string | null; score: number };
  const [q, setQ] = createSignal(
    // Songs and albums search "artist title" — unless the artist is just
    // the scanner's placeholder.
    p.item.artist && !/^unknown/i.test(p.item.artist)
      ? `${p.item.artist} ${p.item.title}`
      : p.item.title,
  );
  const [year, setYear] = createSignal(p.item.year ? String(p.item.year) : "");
  const [list, setList] = createSignal<Cand[]>();
  const [errors, setErrors] = createSignal<{ provider: string; error: string }[]>([]);
  const [busy, setBusy] = createSignal(false);
  const search = async (e?: Event) => {
    e?.preventDefault();
    setBusy(true);
    try {
      const r = await json<{ candidates: Cand[]; errors: { provider: string; error: string }[] }>(
        p.sdk,
        `/p/media/match/search?path=${encodeURIComponent(p.library.path)}&item=${p.item.id}&q=${encodeURIComponent(q())}&year=${year()}`,
      );
      setList(r.candidates);
      setErrors(r.errors);
    } finally {
      setBusy(false);
    }
  };
  void search();
  const choose = async (value: string | null) => {
    setBusy(true);
    await json(p.sdk, "/p/media/match", { path: p.library.path, item: p.item.id, value });
    setBusy(false);
    p.onDone();
    p.onClose();
  };
  return (
    <Drawer title={`Fix match — ${p.item.title}`} wide onClose={p.onClose}>
      <form class="mc-search" onSubmit={search}>
        <input class="mc-input mc-grow" value={q()} onInput={(e) => setQ(e.currentTarget.value)} aria-label="Title" />
        <input class="mc-input mc-year" value={year()} placeholder="Year" onInput={(e) => setYear(e.currentTarget.value)} aria-label="Year" />
        <button type="submit" class="mc-btn primary" disabled={busy()}>
          Search
        </button>
      </form>
      <p class="mc-muted mc-small">
        Currently: {p.item.matched ?? "no match"}.{" "}
        <button type="button" class="mc-link" onClick={() => void choose(null)}>Back to automatic</button>
        {" · "}
        <button type="button" class="mc-link" onClick={() => void choose("none")}>Not in any database</button>
      </p>
      <For each={errors()}>{(e) => <p class="mc-error">{e.provider}: {e.error}</p>}</For>
      <Show when={list()} fallback={<p class="mc-muted">Searching…</p>}>
        {(l) => (
          <div class="mc-results">
            <For each={l()}>
              {(c) => (
                <button type="button" class={["mc-result mc-nav", { on: p.item.matched === `${c.provider}:${c.id}` }]} onClick={() => void choose(`${c.provider}:${c.id}`)}>
                  <Show when={artUrl(p.sdk, c.poster ?? undefined, 200)} fallback={<div class="mc-result-thumb mc-ph">{c.provider}</div>}>
                    {(src) => <img class="mc-result-thumb" src={src()} alt="" loading="lazy" />}
                  </Show>
                  <div class="mc-result-text">
                    <b>
                      {c.title} {c.year ? `(${c.year})` : ""}
                    </b>
                    <span class="mc-muted">{c.subtitle}</span>
                    <span class="mc-muted mc-small">
                      {c.provider} · {Math.round(c.score * 100)}% match
                    </span>
                  </div>
                </button>
              )}
            </For>
          </div>
        )}
      </Show>
    </Drawer>
  );
}

/** Library settings: tagging model for photos, plus the shared sources. */
export function Settings(p: { sdk: Sdk; library: Library; artworkFit: ArtworkFit; onArtworkFit: (fit: ArtworkFit) => Promise<void>; onClose: () => void; onSources?: () => void; onYtDlp?: () => void }) {
  const isPhotos = () => p.library.kind === "photos";
  const [cfg, setCfg] = createSignal({ size: "base", enabled: true, gpu: false, cached: false });
  const [dl, setDl] = createSignal<{ state: string; progress: number; message: string } | null>(null);
  const [note, setNote] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [section, setSection] = createSignal<"general" | "appearance">("general");
  const base = () => `/p/media`;

  const load = async () => {
    if (!isPhotos()) return;
    try {
      const r = await json<{ size: string; enabled: boolean; gpu: boolean; cached: boolean }>(p.sdk, `${base()}/tagger?path=${encodeURIComponent(p.library.path)}`);
      setCfg({ size: r.size ?? "base", enabled: r.enabled ?? true, gpu: !!r.gpu, cached: !!r.cached });
    } catch {
      /* leave defaults */
    }
  };
  void load();

  const save = async () => {
    setBusy(true);
    try {
      await json(p.sdk, `${base()}/tagger`, { path: p.library.path, size: cfg().size, enabled: cfg().enabled });
      setNote("Saved. New scans tag photos in the background.");
      await load();
    } catch {
      setNote("Could not save that.");
    } finally {
      setBusy(false);
    }
  };
  const download = async () => {
    setNote("");
    try {
      await json(p.sdk, `${base()}/tagger/download`, { path: p.library.path });
      const poll = async () => {
        try {
          const r = await json<{ state: string; progress?: number; message?: string }>(p.sdk, `${base()}/tagger/status`);
          setDl({ state: r.state, progress: r.progress ?? 0, message: r.message ?? "" });
          if (r.state === "downloading") setTimeout(poll, 1200);
          else if (r.state === "ready") {
            setNote("Model ready.");
            await load();
          } else if (r.state === "error") setNote(r.message ?? "Download failed.");
        } catch {
          /* ignore */
        }
      };
      setTimeout(poll, 700);
    } catch {
      setNote("Could not start the download.");
    }
  };
  const runTagging = async (again: boolean) => {
    setBusy(true);
    try {
      await json(p.sdk, `${base()}/tags/run`, { path: p.library.path, again });
      setNote(again ? "Tagging every photo again, in the background." : "Tagging the untagged photos, in the background.");
    } catch {
      setNote("Could not start tagging.");
    } finally {
      setBusy(false);
    }
  };

  const recommended = () => (cfg().gpu ? "large" : "base");
  const MODEL: { value: "base" | "large"; name: string; desc: string; meta: string }[] = [
    { value: "base", name: "Base", desc: "Fast; comfortable on the CPU.", meta: "0.2 B · ~0.5 GB download" },
    { value: "large", name: "Large", desc: "Sharper, longer descriptions. Needs a GPU to stay quick.", meta: "0.8 B · ~1.5 GB download" },
  ];

  return (
    <Drawer title="Settings" onClose={() => p.onClose()}>
      <p class="set-sub">{p.library.title}</p>
      <div class="mc-settings-sections" role="group" aria-label="Settings sections">
        <button type="button" aria-pressed={section() === "general" ? "true" : "false"} onClick={() => setSection("general")}>General</button>
        <button type="button" aria-pressed={section() === "appearance" ? "true" : "false"} onClick={() => setSection("appearance")}>Appearance</button>
      </div>
      <Show when={section() === "appearance"} fallback={
        <>
          <button type="button" class="set-nav" onClick={() => p.onSources?.()}>
            <span class="set-nav-icon"><Icon name="sources" size={18} /></span>
            <span class="set-nav-text">
              <b>Sources &amp; providers</b>
              <span>Databases, downloaders, subtitles and lyrics — their API keys and the order they are asked.</span>
            </span>
            <Icon name="down" size={16} class="set-chev" />
          </button>
          <button type="button" class="set-nav" onClick={() => p.onYtDlp?.()}>
            <span class="set-nav-icon"><Icon name="settings" size={18} /></span>
            <span class="set-nav-text"><b>yt-dlp settings</b><span>Check or change the cookies file and server browser.</span></span>
            <Icon name="down" size={16} class="set-chev" />
          </button>
          <Show
            when={isPhotos()}
            fallback={
              <section class="set-sec">
                <h3 class="set-h">Library settings</h3>
                <div class="set-empty">
                  <span class="set-nav-icon"><Icon name={p.library.kind === "music" ? "music" : p.library.kind === "tv" ? "tv" : p.library.kind === "photos" ? "image" : "film"} size={18} /></span>
                  <span>
                    Settings for {p.library.kind} libraries are on the way. Until then a <b>Rescan</b> picks up new and changed
                    files, and the top-bar tabs stay as you left them.
                  </span>
                </div>
              </section>
            }
          >
            <section class="set-sec">
              <div class="set-row">
                <label class="mc-switch" title={cfg().enabled ? "Tagging on" : "Tagging off"}>
                  <input type="checkbox" checked={cfg().enabled} onChange={(e) => setCfg({ ...cfg(), enabled: e.currentTarget.checked })} />
                  <span />
                </label>
                <div class="set-row-text">
                  <span class="set-row-label">Describe photos automatically</span>
                  <span class="set-row-desc">
                    After each scan a local vision model (Florence-2, this machine — no cloud, no LLM) writes
                    8–15 tags plus one sentence per photo. They are searched with full text, so “dog on a beach”
                    finds the picture.
                  </span>
                </div>
              </div>
              <p class="set-chip" >
                <Icon name="speed" size={13} />
                <Show when={cfg().gpu} fallback={<>No GPU — tagging runs on the CPU</>}>GPU detected — the large model runs well</Show>
              </p>
              <h3 class="set-h">Model</h3>
              <div class="set-opt-grid">
                <For each={MODEL}>
                  {(m) => (
                    <button type="button" class={["set-opt", { on: cfg().size === m.value }]} onClick={() => setCfg({ ...cfg(), size: m.value })}>
                      <span class="set-opt-name">
                        {m.name}
                        <Show when={recommended() === m.value}>
                          <span class="set-reco">recommended</span>
                        </Show>
                      </span>
                      <span class="set-opt-desc">{m.desc}</span>
                      <span class="set-opt-meta">{m.meta}</span>
                    </button>
                  )}
                </For>
              </div>
              <div class="set-status">
                <Show
                  when={cfg().cached}
                  fallback={
                    <>
                      <span class="set-chip warn">Model not downloaded yet</span>
                      <button type="button" class="md-btn md-nav" onClick={() => void download()}>Download the {cfg().size} model</button>
                    </>
                  }
                >
                  <span class="set-chip ok"><Icon name="check" size={13} /> Model cached and ready</span>
                  <span class="mc-muted mc-small">{recommended() === cfg().size ? "" : `Tip: ${recommended()} suits this machine better.`}</span>
                </Show>
              </div>
              <Show when={dl()?.state === "downloading"}>
                <div class="set-progress">
                  <div class="progress"><div class="progress-bar" style={{ width: `${Math.round((dl()!.progress ?? 0) * 100)}%` }} /></div>
                  <span class="mc-muted mc-small">{dl()!.message}</span>
                </div>
              </Show>
              <Show when={note()}>
                <p class="set-note">{note()}</p>
              </Show>
              <div class="set-actions">
                <button type="button" class="md-btn primary md-nav" disabled={busy()} onClick={() => void save()}>Save</button>
                <button type="button" class="md-btn md-nav" disabled={busy() || !cfg().cached} onClick={() => void runTagging(false)}>Tag new photos now</button>
                <button type="button" class="md-btn md-nav" disabled={busy() || !cfg().cached} onClick={() => void runTagging(true)}>Retag everything</button>
              </div>
            </section>
          </Show>
        </>
      }>
        <GalleryAppearance artworkFit={p.artworkFit} onArtworkFit={p.onArtworkFit} ebookSettings={p.library.kind === "ebooks"} />
      </Show>
    </Drawer>
  );
}
