// Mirrors of the server's JSON (stilla-core). Keep in step with the Rust
// types until they are generated (doc 05: ts-rs/specta).

export type FileKind = "file" | "dir";

export interface FileMeta {
  path: string;
  name: string;
  kind: FileKind;
  size: number;
  /** Milliseconds since the epoch. */
  mtime: number;
  mime: string;
  etag: string;
  /** Handler ids, best first; always ends with `files.raw`. */
  handlers?: string[];
  /** Starred by the caller. */
  starred?: boolean;
  /** Where the file lives on the host's disk (local) or its origin (mounted). */
  host_path?: string;
}

export interface Listing {
  path: string;
  entries: FileMeta[];
  next_cursor?: string;
  total: number;
}

export type FsEvent =
  | { type: "created"; path: string; kind: FileKind }
  | { type: "modified"; path: string }
  | { type: "deleted"; path: string }
  | { type: "moved"; from: string; to: string }
  | { type: "versioned"; path: string; seq: number };

export interface Version {
  id: number;
  file_id: string;
  seq: number;
  path: string;
  size: number;
  content_hash: string;
  mime: string;
  author_user_id: string | null;
  source: string;
  label: string | null;
  pinned: boolean;
  created_at: string;
}

export interface Organization {
  id: string;
  name: string;
  slug: string | null;
  avatar_url: string | null;
}

export interface User {
  id: string;
  email: string;
  display_name: string | null;
  avatar_url: string | null;
}

export interface FileHandler {
  id: string;
  name: string;
  mimes: string[];
  extensions: string[];
  priority: number;
  edits: boolean;
  /** Takes the whole window (a media centre, a game launcher). */
  immersive?: boolean;
}

export interface Template {
  id: string;
  label: string;
  file_name: string;
}

export interface PluginInfo {
  id: string;
  name: string;
  version: string;
  api: number;
  ui: string | null;
  handlers: FileHandler[];
  templates: Template[];
}

export interface TrashItem {
  id: string;
  original_path: string;
  name: string;
  kind: FileKind;
  size: number;
  deleted_by: string | null;
  deleted_at: string;
}

/** A comment on a file, anchored to a block by a text hash and its quote. */
export interface Comment {
  id: string;
  file_id: string;
  block_id: string | null;
  quote: string;
  body: string;
  resolved: boolean;
  author_user_id: string | null;
  author_name: string;
  created_at: string;
  updated_at: string;
}

/** A page's icon and cover; both are `null` when unset. */
export interface PageMeta {
  icon: string | null;
  cover: string | null;
}

/** Someone in the workspace, for @ mentions. */
export interface Member {
  id: string;
  name: string;
  email: string;
  avatar_url: string | null;
}

export interface SearchHit {
  path: string;
  name: string;
  kind: FileKind;
  mime: string;
  size: number;
  mtime: number;
  score: number;
  /** HTML with <b> around matches (already escaped). */
  snippet: string;
}

export interface AsOf {
  path: string;
  at: string;
  files: { name: string; path: string; version: Version }[];
  dirs: string[];
}
