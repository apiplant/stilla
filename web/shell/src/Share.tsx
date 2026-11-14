// Share links (doc 12). `SharePage` is what anyone with a link sees at
// `/s/<token>`: a file (shown when the browser can, always downloadable) or
// a folder to browse, read-only, behind a password if the link has one.
// `ShareDialog` makes and lists the links to one file or folder.

import { For, Loading, Match, Show, Switch, createMemo, createSignal } from "solid-js";
import { ShareClient, makeSdk, type FileMeta, type UiPlugin } from "@stilla/sdk";
import { Button, Dialog, Icon, Spinner, toast } from "@stilla/ui";
import { iconFor } from "./files/icons";
import { formatSize, formatTime } from "./format";
import { useSession } from "./session";

interface Shared {
  name: string;
  kind: "file" | "dir";
  mime: string;
  size: number;
  mtime: number;
  expires_at?: string | null;
  locked: boolean;
  mode: "read" | "edit";
  handlers?: string[];
}

const NAME_KEY = "stilla.guest.name";

/** A plugin's editor for one shared file, talking through the link. */
function ShareApp(props: { client: ShareClient; meta: FileMeta }) {
  const app = createMemo(async () => {
    const res = await fetch("/api/plugins");
    const { plugins } = (await res.json()) as { plugins: { id: string; ui?: string; handlers: { id: string; edits: boolean }[] }[] };
    for (const h of props.meta.handlers ?? []) {
      const owner = plugins.find((p) => p.ui && p.handlers.some((x) => x.id === h && x.edits));
      if (!owner) continue;
      const mod = (await import(/* @vite-ignore */ owner.ui!)).default as UiPlugin;
      const component = mod.apps?.[h];
      if (component) return { component };
    }
    return undefined;
  });
  const sdk = makeSdk(props.client, () => {});
  return (
    <Loading fallback={<Spinner />}>
      <Show when={app()} fallback={<p class="muted">This file has no editor; download it instead.</p>}>
        {(a) => <div class="plugin-app share-app">{a().component({ path: props.meta.path, meta: props.meta, sdk, mode: "edit" }) as never}</div>}
      </Show>
    </Loading>
  );
}

interface Entry {
  name: string;
  path: string;
  kind: "file" | "dir";
  mime: string;
  size: number;
  mtime: number;
}

const KEY = (t: string) => `stilla.share.${t}`;

export function SharePage(props: { token: string }) {
  const [info, setInfo] = createSignal<Shared>();
  const [error, setError] = createSignal("");
  const [key, setKey] = createSignal(sessionStorage.getItem(KEY(props.token)) ?? "");
  const [password, setPassword] = createSignal("");
  const [dir, setDir] = createSignal("");
  const [entries, setEntries] = createSignal<Entry[]>();
  const [open, setOpen] = createSignal<Entry>();
  const [guest, setGuest] = createSignal(localStorage.getItem(NAME_KEY) ?? "");
  const [editing, setEditing] = createSignal<FileMeta>();
  const client = () => new ShareClient(props.token, key(), info()?.kind === "file", guest() || "Guest");
  /** Open a document in its editor (edit links). */
  const edit = async (rel: string) => {
    const res = await fetch(`${base}/stat?${q({ path: rel })}`);
    if (res.ok) setEditing((await res.json()) as FileMeta);
  };
  const editable = (handlers?: string[]) => (handlers ?? []).some((h) => h !== "files.raw" && h !== "media.player" && h !== "media.ebook");
  const addFiles = async (files: FileList | null) => {
    for (const f of [...(files ?? [])]) {
      const rel = dir() ? `${dir()}/${f.name}` : f.name;
      const res = await fetch(`${base}/raw?${q({ path: rel })}`, { method: "PUT", body: f });
      if (!res.ok) toast(`${f.name}: ${((await res.json().catch(() => ({}))) as { error?: string }).error ?? res.status}`, { error: true });
      else toast(`${f.name} added`);
    }
    await browse(dir());
  };
  const base = `/api/s/${props.token}`;
  const q = (o: Record<string, string>) => new URLSearchParams({ ...o, ...(key() ? { k: key() } : {}) }).toString();
  const rawUrl = (path: string, download = false) => `${base}/raw?${q({ path, ...(download ? { download: "1" } : {}) })}`;

  const load = async () => {
    const res = await fetch(base, { headers: key() ? { "x-share-key": key() } : {} });
    if (!res.ok) {
      setError(res.status === 404 ? "This link does not work any more: it was removed or has expired." : `Could not open the link (${res.status}).`);
      return;
    }
    const s = (await res.json()) as Shared;
    setInfo(s);
    if (!s.locked && s.kind === "dir") await browse("");
    if (!s.locked && s.kind === "file" && s.mode === "edit" && editable(s.handlers)) await edit("");
  };
  const browse = async (path: string) => {
    setDir(path);
    setOpen(undefined);
    const res = await fetch(`${base}/list?${q({ path })}`);
    if (res.ok) setEntries(((await res.json()) as { entries: Entry[] }).entries);
  };
  const unlock = async (e: SubmitEvent) => {
    e.preventDefault();
    const res = await fetch(`${base}/unlock`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ password: password() }) });
    if (!res.ok) {
      toast("Wrong password", { error: true });
      return;
    }
    const k = ((await res.json()) as { key: string }).key;
    sessionStorage.setItem(KEY(props.token), k);
    setKey(k);
    await load();
  };
  void load();

  const Preview = (p: { path: string; mime: string; name: string }) => (
    <Switch fallback={<div class="share-noview"><Icon name={iconFor({ kind: "file", mime: p.mime, name: p.name })} size={48} /></div>}>
      <Match when={p.mime.startsWith("image/") && !p.mime.includes("svg")}>
        <img class="share-media" src={rawUrl(p.path)} alt={p.name} />
      </Match>
      <Match when={p.mime.startsWith("video/")}>
        <video class="share-media" src={rawUrl(p.path)} controls playsinline />
      </Match>
      <Match when={p.mime.startsWith("audio/")}>
        <audio src={rawUrl(p.path)} controls />
      </Match>
      <Match when={p.mime === "application/pdf"}>
        <iframe class="share-media share-pdf" src={rawUrl(p.path)} title={p.name} />
      </Match>
    </Switch>
  );

  return (
    <main class="share-page">
      <header class="share-head">
        <span class="brand">
          <span class="brand-mark" /> Stilla
        </span>
        <span class="muted small">Shared with you · {info()?.mode === "edit" ? "you can edit" : "read-only"}</span>
      </header>
      <Show when={!error()} fallback={<p class="share-error">{error()}</p>}>
        <Show when={info()} fallback={<Spinner />}>
          {(s) => (
            <Show
              when={!s().locked}
              fallback={
                <form class="login-card share-lock" onSubmit={unlock}>
                  <h1>
                    <Icon name="lock" /> {s().name}
                  </h1>
                  <p class="muted small">This link has a password.</p>
                  <input class="ui-input" type="password" required autofocus value={password()} onInput={(e) => setPassword(e.currentTarget.value)} aria-label="Password" />
                  <Button type="submit" variant="primary">
                    Open
                  </Button>
                </form>
              }
            >
              <Show when={s().mode !== "edit" || guest()} fallback={
                <form
                  class="login-card share-lock"
                  onSubmit={(e) => {
                    e.preventDefault();
                    const n = (new FormData(e.currentTarget).get("name") as string).trim();
                    if (!n) return;
                    localStorage.setItem(NAME_KEY, n);
                    setGuest(n);
                  }}
                >
                  <h1>{s().name}</h1>
                  <p class="muted small">You can edit this. Others see your changes and your name while you work.</p>
                  <input class="ui-input" name="name" required autofocus placeholder="Your name" aria-label="Your name" />
                  <Button type="submit" variant="primary">
                    Continue
                  </Button>
                </form>
              }>
              <Show when={editing()}>
                {(m) => (
                  <section class="share-editor">
                    <div class="share-open-head">
                      <b>{m().name}</b>
                      <span class="muted small">editing as {guest()}</span>
                      <Show when={s().kind === "dir"}>
                        <Button variant="ghost" icon="x" title="Close" onClick={() => setEditing(undefined)} />
                      </Show>
                    </div>
                    <ShareApp client={client()} meta={m()} />
                  </section>
                )}
              </Show>
              <Show when={!editing()}>
              <Show
                when={s().kind === "dir"}
                fallback={
                  <section class="share-file">
                    <h1>{s().name}</h1>
                    <p class="muted small">
                      {formatSize(s().size)} · {formatTime(s().mtime)}
                      {s().expires_at ? ` · link works until ${new Date(s().expires_at!).toLocaleDateString()}` : ""}
                    </p>
                    <Preview path="" mime={s().mime} name={s().name} />
                    <a class="ui-button primary share-download" href={rawUrl("", true)}>
                      <Icon name="download" /> Download
                    </a>
                  </section>
                }
              >
                <section class="share-folder">
                  <h1>
                    <Icon name="folder" /> {s().name}
                    <Show when={dir()}>
                      <span class="muted"> / {dir()}</span>
                    </Show>
                  </h1>
                  <Show when={open()}>
                    {(f) => (
                      <div class="share-open">
                        <div class="share-open-head">
                          <b>{f().name}</b>
                          <a class="ui-button" href={rawUrl(f().path, true)}>
                            <Icon name="download" /> Download
                          </a>
                          <Button variant="ghost" icon="x" title="Close" onClick={() => setOpen(undefined)} />
                        </div>
                        <Preview path={f().path} mime={f().mime} name={f().name} />
                      </div>
                    )}
                  </Show>
                  <Show when={s().mode === "edit"}>
                    <label class="ui-button share-add">
                      <Icon name="upload" /> Add files
                      <input type="file" multiple hidden onChange={(e) => void addFiles(e.currentTarget.files)} />
                    </label>
                  </Show>
                  <div class="table">
                    <Show when={dir()}>
                      <button class="row" onClick={() => void browse(dir().split("/").slice(0, -1).join("/"))}>
                        <span class="name">
                          <Icon name="arrowLeft" /> Up
                        </span>
                      </button>
                    </Show>
                    <For each={entries()} fallback={<p class="muted pad">Empty folder.</p>}>
                      {(e) => (
                        <button
                          class="row"
                          onClick={async () => {
                            if (e.kind === "dir") return void browse(e.path);
                            if (s().mode === "edit") {
                              const st = await fetch(`${base}/stat?${q({ path: e.path })}`);
                              const meta = st.ok ? ((await st.json()) as FileMeta) : undefined;
                              if (meta && editable(meta.handlers)) return setEditing(meta);
                            }
                            setOpen(e);
                          }}
                        >
                          <span class="name">
                            <Icon name={iconFor(e)} class={e.kind === "dir" ? "icon-folder" : "icon-file"} />
                            <span class="ellipsis">{e.name}</span>
                          </span>
                          <span class="num muted">{e.kind === "dir" ? "" : formatSize(e.size)}</span>
                          <span class="muted">{formatTime(e.mtime)}</span>
                        </button>
                      )}
                    </For>
                  </div>
                </section>
              </Show>
              </Show>
              </Show>
            </Show>
          )}
        </Show>
      </Show>
    </main>
  );
}

interface Link {
  token: string;
  path: string;
  created_at: string;
  expires_at?: string | null;
  password: boolean;
  downloads: number;
  by_name?: string;
}

/** Make and manage links to one file or folder. */
export function ShareDialog(props: { path: string; name: string; onClose: () => void }) {
  const session = useSession();
  const [links, setLinks] = createSignal<Link[]>();
  const [days, setDays] = createSignal("");
  const [password, setPassword] = createSignal("");
  const [mode, setMode] = createSignal<"read" | "edit">("read");
  const url = (t: string) => `${window.location.origin}/s/${t}`;
  const load = async () => {
    const res = await session.client.fetch(`/api/shares?path=${encodeURIComponent(props.path)}`);
    setLinks(res.ok ? ((await res.json()) as { links: Link[] }).links : []);
  };
  void load();
  const create = async () => {
    const res = await session.client.fetch("/api/shares", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ path: props.path, mode: mode(), days: days() ? Number(days()) : undefined, password: password() || undefined }),
    });
    if (!res.ok) {
      const b = await res.json().catch(() => ({}));
      toast(b.error ?? `Could not make a link (${res.status})`, { error: true });
      return;
    }
    const { token } = (await res.json()) as { token: string };
    await navigator.clipboard?.writeText(url(token)).then(
      () => toast("Link copied"),
      () => {},
    );
    setPassword("");
    await load();
  };
  const remove = async (l: Link) => {
    await session.client.fetch(`/api/shares/${l.token}`, { method: "DELETE" });
    toast("Link removed: it no longer opens");
    await load();
  };
  return (
    <Dialog title={`Share “${props.name}”`} wide onClose={props.onClose}>
      <p class="muted small">
        Anyone with a link can open and download it, without an account. “Can edit” links also let them change documents together with you and add files to a shared folder,
        under a name they choose; every change is in the history.
      </p>
      <Show when={links()} fallback={<Spinner />}>
        <ul class="access-list">
          <For each={links()} fallback={<li class="muted small">No links yet.</li>}>
            {(l) => (
              <li>
                <input class="ui-input share-url" readonly value={url(l.token)} onFocus={(e) => e.currentTarget.select()} aria-label="Link" />
                <span class="muted small">
                  {(l as Link & { mode?: string }).mode === "edit" ? "can edit · " : "view · "}
                  {l.password ? "password · " : ""}
                  {l.expires_at ? `until ${new Date(l.expires_at).toLocaleDateString()} · ` : ""}
                  {l.downloads} downloads
                </span>
                <Button variant="ghost" icon="copy" title="Copy" onClick={() => void navigator.clipboard?.writeText(url(l.token)).then(() => toast("Link copied"))} />
                <Button variant="ghost" icon="trash" title="Remove link" onClick={() => void remove(l)} />
              </li>
            )}
          </For>
        </ul>
      </Show>
      <div class="access-add">
        <select class="ui-input" value={mode()} onChange={(e) => setMode(e.currentTarget.value as "read" | "edit")} aria-label="What they can do">
          <option value="read">Can view</option>
          <option value="edit">Can edit</option>
        </select>
        <select class="ui-input" value={days()} onChange={(e) => setDays(e.currentTarget.value)} aria-label="Works for">
          <option value="">Works until removed</option>
          <option value="1">For a day</option>
          <option value="7">For a week</option>
          <option value="30">For a month</option>
        </select>
        <input class="ui-input" type="password" placeholder="Password (optional)" value={password()} onInput={(e) => setPassword(e.currentTarget.value)} aria-label="Password" />
        <Button variant="primary" icon="plus" onClick={() => void create()}>
          New link
        </Button>
      </div>
      <div class="ui-dialog-actions">
        <Button onClick={props.onClose}>Done</Button>
      </div>
    </Dialog>
  );
}
