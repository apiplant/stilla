// The app host (doc 05): opens a file with its best handler. A plugin
// handler's UI module is imported on demand; `files.raw` is the built-in
// fallback (media, text, PDF, or a download).

import { Errored, For, Loading, Match, Show, Switch, createEffect, createMemo, createSignal, onCleanup, onSettled, untrack, useContext } from "solid-js";
import { ApiError, makeSdk, type FileMeta, type UiPlugin } from "@stilla/sdk";
import { Button, EmptyState, Icon, Spinner, toast } from "@stilla/ui";
import { Folder, iconFor, Breadcrumbs } from "./Folder";
import type { InspectorTab } from "./files/Inspector";
import { formatSize, formatTime, joinPath, parentOf } from "./format";
import { parseCsv, renderMarkdown } from "./markdown";
import { isTextMime } from "./preview";
import { highlight } from "./highlight";
import { fileHref, navigate } from "./router";
import { SessionContext } from "./session";

const TEXT_LIMIT = 2 * 1024 * 1024;

const isText = (m: FileMeta) => isTextMime(m.mime);

/** One import per plugin module, shared by every file it opens. */
const modules = new Map<string, Promise<UiPlugin>>();
export function loadPlugin(url: string): Promise<UiPlugin> {
  let m = modules.get(url);
  if (!m) {
    m = import(/* @vite-ignore */ url)
      .then((mod) => mod.default as UiPlugin)
      .catch((error) => {
        // A transient fetch failure must not poison this plugin for the rest
        // of the page session. A later attempt can then fetch it again.
        if (modules.get(url) === m) modules.delete(url);
        throw error;
      });
    modules.set(url, m);
  }
  return m;
}

export function Viewer(props: { meta: FileMeta; onInspect: (path: string, tab: InspectorTab) => void }) {
  const session = useContext(SessionContext);
  const client = session.client;
  const handlers = () => props.meta.handlers ?? ["files.raw"];
  // Opening a file makes it recent (doc 05: Recent).
  void client.opened(untrack(() => props.meta.path)).catch(() => {});
  const [starred, setStarred] = createSignal(untrack(() => !!props.meta.starred));
  const toggleStar = async () => {
    const on = !starred();
    await client.star(props.meta.path, on);
    setStarred(on);
    toast(on ? "Starred" : "Unstarred");
  };
  // `?as=files`: the plain file view of something an app would take over.
  const [chosen, setChosen] = createSignal<string | undefined>(
    new URLSearchParams(window.location.search).get("as") === "files" ? "files.raw" : undefined,
  );
  const [mode, setMode] = createSignal<"view" | "edit">("view");
  const handler = () => chosen() ?? handlers()[0] ?? "files.raw";
  const handlerInfo = (id: string) => session.plugins().flatMap((p) => p.handlers).find((h) => h.id === id);
  /** An immersive app among this file's handlers (a media library…). */
  const immersiveApp = () => handlers().find((h) => handlerInfo(h)?.immersive);
  const immersive = () => !!handlerInfo(handler())?.immersive;
  // The app takes the whole window: no sidebar, no file toolbar.
  createEffect(immersive, (on) => {
    document.documentElement.classList.toggle("immersive", on);
  });
  onCleanup(() => document.documentElement.classList.remove("immersive"));
  const setUrlFiles = (files: boolean) => {
    const url = new URL(window.location.href);
    if (files) url.searchParams.set("as", "files");
    else url.searchParams.delete("as");
    history.replaceState(null, "", url);
  };
  const leave = () => {
    setChosen("files.raw");
    setUrlFiles(true);
  };
  const enter = () => {
    setChosen(immersiveApp());
    setUrlFiles(false);
  };
  const names = createMemo(() => {
    const map = new Map<string, string>([["files.raw", props.meta.kind === "dir" ? "Browse as folder" : "Preview"]]);
    for (const p of session.plugins()) for (const h of p.handlers) map.set(h.id, h.name);
    return map;
  });

  return (
    <section class="viewer">
      <header class={["toolbar", { "toolbar-slim": props.meta.kind === "dir" }]}>
        {/* A folder shows its own breadcrumbs below. */}
        <Show when={props.meta.kind !== "dir"} fallback={<span class="toolbar-note">{props.meta.name}</span>}>
          <Breadcrumbs path={props.meta.path} />
        </Show>
        <div class="toolbar-actions">
          <Show when={!immersive() && immersiveApp()}>
            {(id) => (
              <Button variant="primary" icon="video" onClick={enter}>
                Open as {handlerInfo(id())?.name ?? "app"}
              </Button>
            )}
          </Show>
          <Show when={handlers().length > 1}>
            <select class="ui-input handler-select" value={handler()} onChange={(e) => { setChosen(e.currentTarget.value); setMode("view"); }} aria-label="Open with">
              {handlers().map((id) => (
                <option value={id}>{names().get(id) ?? id}</option>
              ))}
            </select>
          </Show>
          <Show when={!immersive() && handlerInfo(handler())?.edits}>
            <Button icon={mode() === "edit" ? "check" : "pencil"} variant={mode() === "edit" ? "primary" : undefined}
              title={mode() === "edit" ? "Finish editing" : "Edit this file"}
              onClick={() => setMode(mode() === "edit" ? "view" : "edit")}>{mode() === "edit" ? "Done" : "Edit"}</Button>
          </Show>
          <Button icon="star" title={starred() ? "Unstar" : "Star"} onClick={() => void toggleStar()} />
          <Button icon="info" title="Details" onClick={() => props.onInspect(props.meta.path, "details")} />
          <Button icon="history" title="History" onClick={() => props.onInspect(props.meta.path, "history")} />
          <Button icon="download" title="Download" onClick={() => (window.location.href = client.rawUrl(props.meta.path, true))} />
          <Button icon="x" title="Close" onClick={() => navigate(fileHref(parentOf(props.meta.path)))} />
        </div>
      </header>
      <div class="viewer-body">
        <Errored fallback={(err) => (console.error(err()), <EmptyState icon="x" title="This file could not be opened">{String(err())}</EmptyState>)}>
          <Show
            when={handler() !== "files.raw"}
            fallback={props.meta.kind === "dir" ? <Folder path={props.meta.path} onInspect={props.onInspect} /> : <RawView meta={props.meta} />}
          >
            <PluginApp handler={handler()} meta={props.meta} mode={mode()} leave={immersive() ? leave : undefined} />
          </Show>
        </Errored>
      </div>
    </section>
  );
}

function PluginApp(props: { handler: string; meta: FileMeta; mode: "view" | "edit"; leave?: () => void }) {
  const session = useContext(SessionContext);
  const app = createMemo(async () => {
    const owner = session.plugins().find((p) => p.handlers.some((h) => h.id === props.handler));
    if (!owner?.ui) throw new Error(`${props.handler} has no user interface`);
    const plugin = await loadPlugin(owner.ui);
    const component = plugin.apps?.[props.handler];
    if (!component) throw new Error(`${owner.id} does not provide ${props.handler}`);
    // Wrapped: a memo's value must not itself be a function.
    return { component };
  });
  const sdk = makeSdk(session.client, navigate);
  const renderApp = () => {
    const { component } = app();
    const { meta, leave } = props;
    // A plugin's initialization can read its own signals. Keep those reads
    // from subscribing the host and remounting the plugin on state changes.
    return untrack(() => component({
      get path() { return meta.path; },
      get meta() { return meta; },
      sdk,
      get mode() { return props.mode; },
      get leave() { return leave; },
    })) as never;
  };
  return (
    <Loading fallback={<div class="center"><Spinner /></div>}>
      <div class="plugin-app">{renderApp()}</div>
    </Loading>
  );
}

function RawView(props: { meta: FileMeta }) {
  const session = useContext(SessionContext);
  const client = session.client;
  const src = () => client.rawUrl(props.meta.path);
  const m = () => props.meta;

  if (m().mime.startsWith("image/")) return <div class="media"><img src={src()} alt={m().name} /></div>;
  if (m().mime.startsWith("video/")) return <div class="media"><video src={src()} controls preload="metadata" /></div>;
  if (m().mime.startsWith("audio/")) return <div class="media"><audio src={src()} controls preload="metadata" /></div>;
  if (m().mime === "application/pdf") return <iframe class="pdf" src={src()} title={m().name} />;
  if (isText(m()) && m().size <= TEXT_LIMIT) return <TextView meta={m()} />;
  return (
    <div class="ui-empty">
      <Icon name={iconFor(m())} size={48} />
      <strong>{m().name}</strong>
      <span>
        {formatSize(m().size)} · {m().mime} · modified {formatTime(m().mtime)}
      </span>
      <Button icon="download" variant="primary" onClick={() => (window.location.href = client.rawUrl(m().path, true))}>
        Download
      </Button>
    </div>
  );
}

type TextKind = "markdown" | "csv" | "json" | "code";

function kindOf(meta: FileMeta): TextKind {
  const ext = meta.name.toLowerCase().split(".").pop() ?? "";
  if (meta.mime === "text/markdown" || ext === "md") return "markdown";
  if (meta.mime === "text/csv" || ext === "csv") return "csv";
  if (meta.mime.includes("json")) return "json";
  return "code";
}

/** Text files: a rendered preview where there is one, and an editor whose
 * saves are conditional on the version that was opened (`If-Match`), so a
 * concurrent edit is reported rather than overwritten. Every save is a new
 * version in the file's history. */
function TextView(props: { meta: FileMeta }) {
  const session = useContext(SessionContext);
  const client = session.client;
  const kind = kindOf(props.meta);
  const [text, setText] = createSignal<string | undefined>();
  const [draft, setDraft] = createSignal("");
  const [etag, setEtag] = createSignal(props.meta.etag);
  const [mode, setMode] = createSignal<"preview" | "source" | "edit">(kind === "code" ? "source" : "preview");
  const [saving, setSaving] = createSignal(false);
  const [error, setError] = createSignal("");
  const dirty = () => mode() === "edit" && draft() !== text();

  const load = async () => {
    try {
      const res = await client.read(props.meta.path);
      setEtag(res.headers.get("etag") ?? props.meta.etag);
      setText(await res.text());
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  void load();

  const save = async () => {
    if (!dirty() || saving()) return;
    setSaving(true);
    try {
      const meta = await client.write(props.meta.path, draft(), { ifMatch: etag() });
      setEtag(meta.etag);
      setText(draft());
      toast("Saved");
    } catch (e) {
      if (e instanceof ApiError && e.status === 412) {
        toast("Someone else changed this file. Your text is kept here; reload to see theirs.", { error: true });
      } else toast(`Save: ${e instanceof Error ? e.message : String(e)}`, { error: true });
    } finally {
      setSaving(false);
    }
  };

  onSettled(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === "s") {
        e.preventDefault();
        void save();
      }
    };
    const leave = (e: BeforeUnloadEvent) => dirty() && e.preventDefault();
    window.addEventListener("keydown", key);
    window.addEventListener("beforeunload", leave);
    return () => {
      window.removeEventListener("keydown", key);
      window.removeEventListener("beforeunload", leave);
    };
  });

  const dir = parentOf(props.meta.path);
  const resolve = (url: string) =>
    /^(https?:|\/|#|mailto:)/i.test(url) ? url : client.rawUrl(joinPath(dir, url.replace(/^\.\//, "")));

  const pretty = createMemo(() => {
    const t = text() ?? "";
    if (kind !== "json") return t;
    try {
      return JSON.stringify(JSON.parse(t), null, 2);
    } catch {
      return t;
    }
  });

  return (
    <div class="textview">
      <div class="textview-bar">
        <div class="segmented" role="tablist">
          <Show when={kind !== "code"}>
            <button class={{ on: mode() === "preview" }} onClick={() => setMode("preview")}>
              Preview
            </button>
          </Show>
          <button class={{ on: mode() === "source" }} onClick={() => setMode("source")}>
            Source
          </button>
          <button
            class={{ on: mode() === "edit" }}
            onClick={() => {
              setDraft(text() ?? "");
              setMode("edit");
            }}
          >
            Edit
          </button>
        </div>
        <Show when={mode() === "edit"}>
          <span class="muted small">{dirty() ? "Unsaved changes" : "No changes"} · ⌘S to save</span>
          <Button variant="primary" icon="check" disabled={!dirty() || saving()} onClick={() => void save()}>
            Save
          </Button>
        </Show>
      </div>
      <Show when={!error()} fallback={<EmptyState icon="x" title="Could not read the file">{error()}</EmptyState>}>
        <Show when={text() !== undefined} fallback={<div class="center"><Spinner /></div>}>
          <Switch>
            <Match when={mode() === "edit"}>
              <textarea
                class="editor"
                spellcheck={kind === "markdown"}
                value={draft()}
                onInput={(e) => setDraft(e.currentTarget.value)}
                onKeyDown={(e) => {
                  if (e.key === "Tab") {
                    e.preventDefault();
                    e.currentTarget.setRangeText("  ", e.currentTarget.selectionStart, e.currentTarget.selectionEnd, "end");
                    setDraft(e.currentTarget.value);
                  }
                }}
              />
            </Match>
            <Match when={mode() === "preview" && kind === "markdown"}>
              <article class="prose" innerHTML={renderMarkdown(text() ?? "", resolve)} />
            </Match>
            <Match when={mode() === "preview" && kind === "csv"}>
              <CsvTable text={text() ?? ""} />
            </Match>
            <Match when={true}>
              <Code
                text={mode() === "preview" ? pretty() : (text() ?? "")}
                ext={kind === "code" || kind === "json" ? (props.meta.name.split(".").pop() ?? "").toLowerCase() : undefined}
              />
            </Match>
          </Switch>
        </Show>
      </Show>
    </div>
  );
}

function Code(props: { text: string; ext?: string }) {
  const lines = createMemo(() => props.text.split("\n"));
  const html = createMemo(() => (props.ext ? highlight(props.text, props.ext) : undefined));
  return (
    <div class="code">
      <pre class="gutter" aria-hidden="true">
        {lines().map((_, i) => `${i + 1}\n`).join("")}
      </pre>
      <Show when={html()} fallback={<pre class="lines">{props.text}</pre>}>
        {(h) => <pre class="lines" innerHTML={h()} />}
      </Show>
    </div>
  );
}

function CsvTable(props: { text: string }) {
  const rows = createMemo(() => parseCsv(props.text).filter((r) => r.some((c) => c !== "")));
  const numeric = (c: string) => /^-?[\d,.]+%?$/.test(c.trim());
  return (
    <div class="csv">
      <table>
        <thead>
          <tr>
            <th class="rownum" />
            <For each={rows()[0] ?? []}>{(c) => <th>{c}</th>}</For>
          </tr>
        </thead>
        <tbody>
          <For each={rows().slice(1)}>
            {(row, i) => (
              <tr>
                <td class="rownum">{i() + 1}</td>
                <For each={row}>{(c) => <td class={{ num: numeric(c) }}>{c}</td>}</For>
              </tr>
            )}
          </For>
        </tbody>
      </table>
      <p class="muted small pad">{Math.max(0, rows().length - 1)} rows</p>
    </div>
  );
}
