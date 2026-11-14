// A client for someone opening a share link (doc 12): the same `Client`
// apps already use, answering through `/api/s/<token>/…` instead of the
// workspace API. Paths are inside what was shared (`/notes.sdoc`, or the
// file's own name when one file was shared). What a guest has no use for
// (comments, members, search, events) answers empty.

import { Client } from "./client";
import type { FileMeta, User } from "./types";

export class ShareClient extends Client {
  constructor(
    readonly token: string,
    readonly key: string,
    /** One file was shared (every path is that file). */
    readonly single: boolean,
    readonly guestName: string,
  ) {
    super(undefined);
    const scheme = location.protocol === "https:" ? "wss" : "ws";
    this.collabBase = `${scheme}://${location.host}/api/s/${token}/collab`;
    this.collabParams = key ? { k: key } : {};
  }

  rel(path: string): string {
    return this.single ? "" : path.replace(/^\/+/, "");
  }

  private url(op: string, path: string, extra: Record<string, string> = {}): string {
    const q = new URLSearchParams({ path: this.rel(path), ...extra, ...(this.key ? { k: this.key } : {}) });
    return `/api/s/${this.token}/${op}?${q}`;
  }

  /** Workspace URLs an app builds itself, sent to the link's equivalents. */
  override async fetch(url: string, init: RequestInit = {}): Promise<Response> {
    const u = new URL(url, location.origin);
    const path = u.searchParams.get("path") ?? "/";
    const map: Record<string, string> = { "/api/fs/raw": "raw", "/api/fs/stat": "stat", "/api/fs/id": "id" };
    const op = map[u.pathname];
    if (!op) return new Response(JSON.stringify({ error: "not available through a share link" }), { status: 404, headers: { "content-type": "application/json" } });
    const headers = new Headers(init.headers);
    if (this.key) headers.set("x-share-key", this.key);
    return fetch(this.url(op, path), { ...init, headers, credentials: "omit" });
  }

  override rawUrl(path: string, download = false): string {
    return this.url("raw", path, download ? { download: "1" } : {});
  }

  override async me(): Promise<User> {
    return { id: "", email: `${this.guestName}@guest`, display_name: this.guestName, avatar_url: null };
  }

  override async write(path: string, body: BodyInit, opts: { ifMatch?: string } = {}): Promise<FileMeta> {
    const res = await this.fetch(`/api/fs/raw?path=${encodeURIComponent(path)}`, { method: "PUT", body, headers: opts.ifMatch ? { "if-match": opts.ifMatch } : {} });
    if (!res.ok) throw new Error((await res.json().catch(() => ({}))).error ?? `HTTP ${res.status}`);
    return res.json();
  }

  // What a guest has no use for.
  override async opened(): Promise<void> {}
  override events(): () => void {
    return () => {};
  }
  override async comments() {
    return { comments: [] };
  }
  override async members() {
    return { members: [] };
  }
  override async recent() {
    return { entries: [] };
  }
  override async search() {
    return { hits: [] };
  }
  override async pageMeta(): Promise<never> {
    return {} as never;
  }
}
