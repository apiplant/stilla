// Shared by the todo, kanban and projects UIs (bundled into each; not a
// package). A file-backed model loaded from a plugin route, changed through
// operations the server applies one at a time, and reloaded when anyone else
// changes the file.

import { createSignal, onCleanup } from "solid-js";
import type { Member, Sdk } from "@stilla/sdk";
import { renderMarkdown } from "../../shell/src/markdown";

export { renderMarkdown };

export interface Live<T> {
  data: () => T | undefined;
  error: () => string;
  saving: () => boolean;
  /** Send operations; resolves with the server's outcomes. */
  op: (ops: unknown | unknown[]) => Promise<unknown[]>;
  /** Show a local guess at once, until the server answers. */
  guess: (f: (draft: T) => void) => void;
  reload: () => Promise<void>;
}

/** `GET /p/<plugin>/<what>?path=` → `{ <what>, etag }`, `POST /p/<plugin>/op?path=`. */
export function live<T>(
  sdk: Sdk,
  plugin: string,
  what: string,
  path: () => string,
  /** Sees every response body (for what rides along, like live issue states). */
  onBody?: (body: Record<string, unknown>) => void,
): Live<T> {
  const [data, setData] = createSignal<T>();
  const [error, setError] = createSignal("");
  const [saving, setSaving] = createSignal(false);
  let etag = "";
  let pending = 0;
  const url = (route: string) => `/p/${plugin}/${route}?path=${encodeURIComponent(path())}`;
  const take = (body: Record<string, unknown>) => {
    etag = String(body.etag ?? "");
    setData(() => body[what] as T);
    onBody?.(body);
  };
  /** Someone is typing in a field: a remote change waits until they leave
   * it, so their text is not replaced under them. */
  const typing = () => {
    const el = document.activeElement;
    return !!el && (el instanceof HTMLTextAreaElement || (el instanceof HTMLInputElement && /^(text|search|)$/.test(el.type)));
  };
  let deferred = false;
  const onLeave = () => {
    if (deferred && !typing()) {
      deferred = false;
      void reload();
    }
  };
  const focusOut = () => setTimeout(onLeave, 0);
  document.addEventListener("focusout", focusOut);
  const reload = async (fromEvent = false) => {
    if (fromEvent && typing()) {
      deferred = true;
      return;
    }
    try {
      const res = await sdk.fetch(url(what));
      const body = await res.json();
      if (!res.ok) throw new Error(body?.error ?? res.statusText);
      if (pending === 0) {
        if (body.etag !== etag) take(body);
        else onBody?.(body);
      }
      setError("");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  const op = async (ops: unknown | unknown[]) => {
    pending++;
    setSaving(true);
    try {
      const res = await sdk.fetch(url("op"), {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(Array.isArray(ops) ? { ops } : ops),
      });
      const body = await res.json();
      if (!res.ok) throw new Error(body?.error ?? res.statusText);
      take(body);
      return (body.outcomes ?? []) as unknown[];
    } catch (e) {
      // The guess was wrong: show the file as it is.
      void reload();
      throw e;
    } finally {
      pending--;
      setSaving(pending > 0);
    }
  };
  const guess = (f: (draft: T) => void) => {
    const now = data();
    if (now === undefined) return;
    const draft = structuredClone(now);
    f(draft);
    setData(() => draft);
  };
  void reload();
  // Someone else changed it: reload (a little later, to let bursts settle).
  let timer: ReturnType<typeof setTimeout> | undefined;
  const stop = sdk.client.events(
    () => {
      clearTimeout(timer);
      timer = setTimeout(() => void reload(true), 60);
    },
    { path: path(), onReset: () => void reload(true) },
  );
  onCleanup(() => {
    document.removeEventListener("focusout", focusOut);
    stop();
    clearTimeout(timer);
  });
  return { data, error, saving, op, guess, reload };
}

/** Workspace members, once per page. */
let membersPromise: Promise<Member[]> | undefined;
export function members(sdk: Sdk): Promise<Member[]> {
  return (membersPromise ??= sdk.client
    .members()
    .then((r: { members: Member[] }) => r.members)
    .catch(() => [] as Member[]));
}

/** How a member is written in files: `ana` for ana@example.com. */
export const handle = (m: Member) => m.email.split("@")[0] ?? m.name;

export function initials(name: string): string {
  const parts = name.replace(/[@._-]+/g, " ").trim().split(/\s+/);
  return ((parts[0]?.[0] ?? "?") + (parts[1]?.[0] ?? "")).toUpperCase();
}

/** A stable colour per name. */
export function hue(name: string): number {
  let h = 0;
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) % 360;
  return h;
}

export const today = () => new Date().toISOString().slice(0, 10);

export function dueClass(due: string | null | undefined, done = false): string {
  if (!due || done) return "";
  const t = today();
  if (due < t) return "overdue";
  if (due === t) return "due-today";
  return "";
}

export function formatDue(due: string): string {
  const d = new Date(due + "T00:00:00");
  if (Number.isNaN(d.getTime())) return due;
  const t = new Date(today() + "T00:00:00");
  const days = Math.round((d.getTime() - t.getTime()) / 86_400_000);
  if (days === 0) return "Today";
  if (days === 1) return "Tomorrow";
  if (days === -1) return "Yesterday";
  return d.toLocaleDateString(undefined, { day: "numeric", month: "short", year: d.getFullYear() === t.getFullYear() ? undefined : "numeric" });
}

/** Inject a stylesheet once. */
export function useCss(id: string, css: string) {
  if (document.getElementById(id)) return;
  const style = document.createElement("style");
  style.id = id;
  style.textContent = css;
  document.head.append(style);
}

/** The shell's URL for a workspace path: `/Plans/A b.md` → `/f/Plans/A%20b.md`. */
export const fileUrl = (path: string) => "/f" + path.split("/").map(encodeURIComponent).join("/");

/** Open a workspace path in the shell. */
export const openPath = (sdk: Sdk, path: string) => sdk.navigate(fileUrl(path));

/** Open a `stilla://f/<id>` link or a workspace path in the shell. */
export async function openRef(sdk: Sdk, ref: string) {
  const m = /^stilla:\/\/f\/([0-9a-f-]{36})(.*)$/.exec(ref);
  if (m) {
    const res = await sdk.fetch(`/api/fs/resolve?id=${m[1]}`);
    if (res.ok) {
      const body = await res.json();
      if (body.path) return openPath(sdk, body.path);
    }
    return;
  }
  if (ref.startsWith("/")) return openPath(sdk, ref.split("#")[0]!);
  window.open(ref, "_blank", "noopener");
}
