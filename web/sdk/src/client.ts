// The HTTP client. The session is apiplant's JWT in an HttpOnly cookie; every
// mutating request echoes the readable CSRF cookie in `X-CSRF-Token`
// (doc 12), and every workspace request names its workspace in
// `X-Organization`.

import type {
  AsOf,
  Comment,
  FileMeta,
  Member,
  PageMeta,
  SearchHit,
  TrashItem,
  FsEvent,
  Listing,
  Organization,
  PluginInfo,
  User,
  Version,
} from "./types";

/** One change from `POST /api/fs/diff`. */
export interface StructuralChange {
  op: "added" | "removed" | "changed" | "moved";
  key: string;
  title: string;
  details?: string[];
}

const CSRF_COOKIE = "apiplant_session_csrf";
const PLATFORM = "/api/platform";

export class ApiError extends Error {
  constructor(
    readonly status: number,
    message: string,
    readonly lockedPath?: string,
  ) {
    super(message);
  }
}

function cookie(name: string): string | undefined {
  for (const part of document.cookie.split(";")) {
    const [k, ...v] = part.trim().split("=");
    if (k === name) return decodeURIComponent(v.join("="));
  }
  return undefined;
}

const q = (params: Record<string, string | number | boolean | undefined>) => {
  const s = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) if (v !== undefined) s.set(k, String(v));
  return s.toString();
};

export interface UploadProgress {
  sent: number;
  total: number;
}

/** Chunk size for resumable uploads. */
const UPLOAD_CHUNK = 8 * 1024 * 1024;

export class Client {
  /** The workspace (organisation id) requests act in. */
  workspace: string | undefined;
  /** Where live documents connect (`/api/collab` unless a share link says otherwise). */
  collabBase?: string;
  collabParams?: Record<string, string>;

  constructor(workspace?: string) {
    this.workspace = workspace;
  }

  headers(extra?: HeadersInit, method = "GET"): Headers {
    const h = new Headers(extra);
    if (this.workspace) h.set("X-Organization", this.workspace);
    if (method !== "GET" && method !== "HEAD") {
      const name = document.querySelector<HTMLMetaElement>('meta[name="stilla-csrf-cookie"]')?.content || CSRF_COOKIE;
      const csrf = cookie(name);
      if (csrf) h.set("X-CSRF-Token", csrf);
    }
    return h;
  }

  /** `fetch` with the session, the workspace and CSRF applied. */
  async fetch(url: string, init: RequestInit = {}): Promise<Response> {
    const method = (init.method ?? "GET").toUpperCase();
    return fetch(url, {
      ...init,
      credentials: "same-origin",
      headers: this.headers(init.headers, method),
    });
  }

  async json<T>(url: string, init: RequestInit = {}): Promise<T> {
    const res = await this.fetch(url, init);
    const text = await res.text();
    const body = text ? JSON.parse(text) : null;
    if (!res.ok) throw new ApiError(res.status, body?.error ?? res.statusText, body?.locked_path);
    return body as T;
  }

  post<T>(url: string, body: unknown): Promise<T> {
    return this.json<T>(url, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(body),
    });
  }

  // --- account ---------------------------------------------------------

  /** The signed-in user (`/auth/me` names them; the record has the rest). */
  async me(): Promise<User> {
    const who = await this.json<{ user_id: string }>(`${PLATFORM}/auth/me`);
    return this.json<User>(`${PLATFORM}/user/${who.user_id}`);
  }
  login(email: string, password: string): Promise<{ user: User }> {
    return this.post(`${PLATFORM}/auth/login`, { email, password });
  }
  register(email: string, password: string): Promise<{ user: User }> {
    return this.post(`${PLATFORM}/auth/register`, { email, password });
  }
  async logout(): Promise<void> {
    await this.fetch(`${PLATFORM}/auth/logout`, { method: "POST" });
  }
  organizations(): Promise<Organization[]> {
    return this.json(`${PLATFORM}/organization`);
  }

  // --- files -------------------------------------------------------------

  stat(path: string): Promise<FileMeta> {
    return this.json(`/api/fs/stat?${q({ path })}`);
  }
  list(path: string, opts: { cursor?: string; limit?: number; hidden?: boolean } = {}): Promise<Listing> {
    return this.json(`/api/fs/list?${q({ path, ...opts })}`);
  }
  /** URL of a file's bytes, usable as `<img src>`, `<video src>` or a
   * download link: the cookie authenticates it and `ws` names the workspace. */
  rawUrl(path: string, download = false): string {
    return `/api/fs/raw?${q({ path, download: download || undefined, ws: this.workspace })}`;
  }
  versionRawUrl(id: number): string {
    return `/api/fs/versions/raw?${q({ id, ws: this.workspace })}`;
  }
  async read(path: string): Promise<Response> {
    const res = await this.fetch(this.rawUrl(path));
    if (!res.ok) throw new ApiError(res.status, (await res.json().catch(() => null))?.error ?? res.statusText);
    return res;
  }
  async write(path: string, body: BodyInit, opts: { ifMatch?: string; parents?: boolean } = {}): Promise<FileMeta> {
    return this.json(`/api/fs/raw?${q({ path, parents: opts.parents || undefined })}`, {
      method: "PUT",
      body,
      headers: opts.ifMatch ? { "if-match": opts.ifMatch } : {},
    });
  }
  /** A new file from a plugin template. */
  create(path: string, template: string): Promise<FileMeta> {
    return this.post("/api/fs/create", { path, template });
  }
  mkdir(path: string, parents = false): Promise<FileMeta> {
    return this.post("/api/fs/mkdir", { path, parents });
  }
  move(from: string, to: string, overwrite = false): Promise<FileMeta> {
    return this.post("/api/fs/move", { from, to, overwrite });
  }
  copy(from: string, to: string, overwrite = false): Promise<FileMeta> {
    return this.post("/api/fs/copy", { from, to, overwrite });
  }
  /** To the trash (or for good with `permanent`). */
  delete(paths: string[], permanent = false): Promise<{ results: { path: string; ok: boolean; error?: string; trash_id?: string }[] }> {
    return this.post("/api/fs/delete", { paths, permanent });
  }
  thumbUrl(meta: Pick<FileMeta, "path" | "etag">, size = 256): string {
    return `/api/fs/thumb?${q({ path: meta.path, size, v: meta.etag, ws: this.workspace })}`;
  }

  // --- trash, stars, recent ----------------------------------------------

  trash(): Promise<{ items: TrashItem[] }> {
    return this.json("/api/trash");
  }
  untrash(ids: string[], to?: string): Promise<{ results: { id: string; ok: boolean; error?: string; file?: FileMeta }[] }> {
    return this.post("/api/trash/restore", { ids, to });
  }
  purge(ids: string[] | "all"): Promise<{ purged: number }> {
    return this.post("/api/trash/purge", ids === "all" ? { all: true } : { ids });
  }
  starred(): Promise<{ entries: FileMeta[] }> {
    return this.json("/api/starred");
  }
  star(path: string, on: boolean): Promise<unknown> {
    return this.post("/api/starred", { path, on });
  }
  recent(): Promise<{ entries: FileMeta[] }> {
    return this.json("/api/recent");
  }
  async opened(path: string): Promise<void> {
    await this.fetch("/api/recent", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ path }),
    });
  }

  // --- comments, page chrome, people --------------------------------------

  comments(path: string): Promise<{ comments: Comment[] }> {
    return this.json(`/api/comments?${q({ path })}`);
  }
  addComment(path: string, body: string, anchor: { block_id?: string; quote?: string } = {}): Promise<Comment> {
    return this.post("/api/comments", { path, body, ...anchor });
  }
  updateComment(id: string, patch: { body?: string; resolved?: boolean }): Promise<Comment> {
    return this.json(`/api/comments/${encodeURIComponent(id)}`, {
      method: "PATCH",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(patch),
    });
  }
  async deleteComment(id: string): Promise<void> {
    await this.fetch(`/api/comments/${encodeURIComponent(id)}`, { method: "DELETE" });
  }
  pageMeta(path: string): Promise<PageMeta> {
    return this.json(`/api/fs/meta?${q({ path })}`);
  }
  setPageMeta(path: string, meta: PageMeta): Promise<PageMeta> {
    return this.post("/api/fs/meta", { path, ...meta });
  }
  members(): Promise<{ members: Member[] }> {
    return this.json("/api/members");
  }

  // --- search --------------------------------------------------------------

  search(query: string, limit = 30, signal?: AbortSignal): Promise<{ hits: SearchHit[] }> {
    return this.json(`/api/search?${q({ q: query, limit })}`, { signal });
  }

  /** Upload a file in resumable chunks; a failed chunk is retried from the
   * offset the server reports. */
  async upload(
    path: string,
    file: Blob,
    opts: { overwrite?: boolean; parents?: boolean; onProgress?: (p: UploadProgress) => void } = {},
  ): Promise<FileMeta> {
    const created = await this.post<{ id: string; offset: number; file?: FileMeta }>("/api/fs/uploads", {
      path,
      size: file.size,
      overwrite: opts.overwrite ?? false,
      parents: opts.parents ?? true,
    });
    if (created.file) return created.file;
    let offset = created.offset;
    let failures = 0;
    for (;;) {
      opts.onProgress?.({ sent: offset, total: file.size });
      const chunk = file.slice(offset, offset + UPLOAD_CHUNK);
      try {
        const res = await this.json<{ offset: number; file?: FileMeta }>(`/api/fs/uploads/${created.id}`, {
          method: "PATCH",
          headers: { "upload-offset": String(offset) },
          body: chunk,
        });
        if (res.file) {
          opts.onProgress?.({ sent: file.size, total: file.size });
          return res.file;
        }
        offset = res.offset;
        failures = 0;
      } catch (e) {
        if (++failures > 5 || (e instanceof ApiError && e.status !== 409 && e.status < 500)) throw e;
        await new Promise((r) => setTimeout(r, 500 * failures));
        offset = (await this.json<{ offset: number }>(`/api/fs/uploads/${created.id}`)).offset;
      }
    }
  }

  // --- history -----------------------------------------------------------

  versions(path: string): Promise<{ versions: Version[] }> {
    return this.json(`/api/fs/versions?${q({ path })}`);
  }
  restore(id: number, to?: string): Promise<FileMeta> {
    return this.post("/api/fs/versions/restore", { id, to });
  }
  versionMeta(id: number, meta: { label?: string; pinned?: boolean }): Promise<Version> {
    return this.json(`/api/fs/versions/${id}`, {
      method: "PATCH",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(meta),
    });
  }
  /** What changed by the file's structure (cards, requirements, blocks),
   * when its plugin knows; `null` otherwise. */
  async structuralDiff(name: string, old: string, now: string): Promise<StructuralChange[] | null> {
    return (await this.post<{ changes: StructuralChange[] | null }>("/api/fs/diff", { name, old, new: now })).changes;
  }
  async versionText(id: number): Promise<string> {
    const res = await this.fetch(this.versionRawUrl(id));
    if (!res.ok) throw new ApiError(res.status, res.statusText);
    return res.text();
  }
  asOf(path: string, at: string): Promise<AsOf> {
    return this.json(`/api/fs/asof?${q({ path, at })}`);
  }

  // --- plugins -----------------------------------------------------------

  plugins(): Promise<{ plugins: PluginInfo[] }> {
    return this.json("/api/plugins");
  }

  // --- events ------------------------------------------------------------

  /** Subscribe to the workspace's file events. Reconnects until stopped.
   * (fetch, not EventSource, so the workspace header can be sent.) */
  events(onEvent: (e: FsEvent) => void, opts: { path?: string; onReset?: () => void } = {}): () => void {
    const abort = new AbortController();
    const run = async () => {
      while (!abort.signal.aborted) {
        try {
          const res = await this.fetch(`/api/events?${q({ path: opts.path })}`, { signal: abort.signal });
          if (!res.ok || !res.body) throw new Error(`events: ${res.status}`);
          const reader = res.body.pipeThrough(new TextDecoderStream()).getReader();
          let buffer = "";
          for (;;) {
            const { value, done } = await reader.read();
            if (done) break;
            buffer += value;
            let end;
            while ((end = buffer.indexOf("\n\n")) >= 0) {
              const frame = buffer.slice(0, end);
              buffer = buffer.slice(end + 2);
              const event = /^event: (.*)$/m.exec(frame)?.[1];
              const data = /^data: (.*)$/m.exec(frame)?.[1];
              if (event === "fs" && data) onEvent(JSON.parse(data));
              if (event === "lagged") opts.onReset?.();
            }
          }
        } catch {
          if (abort.signal.aborted) return;
        }
        // Missed events while away: let the caller reload.
        opts.onReset?.();
        await new Promise((r) => setTimeout(r, 3000));
      }
    };
    void run();
    return () => abort.abort();
  }
}
