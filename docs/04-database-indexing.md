# 04 — Database, Indexing & Search

## Role

The DB is attached to an **instance of a root directory** (`<root>/.stilla/stilla.db`). It provides what plain files
cannot: fast metadata queries, search, backlinks, thumbnails cache, users/sessions, shares, job queue, media library.

Recoverable: `stilla reindex` rebuilds everything derivable. **Not** derivable and therefore backed up with the DB dump: platform data, per-file metadata (icons, covers, tags, comments — DB-only by decision), version metadata. Non-derivable data (users, ACLs, shares, settings) is also
mirrored to `.stilla/state/*.toml` for backup.

> **Updated by doc 15**: users, sessions, API tokens, orgs, memberships, shares, ACL grants, mounts and settings are **apiplant resources** (Postgres, admin UI for free). The tables below that remain Stilla-owned all gain `organization_id`; the `users/sessions/api_tokens/acl/shares` tables listed here are superseded. Version tables: doc 16.
>
> **Links (M2)**: `stilla_links(organization_id, src_file_id, dst_file_id)`, both sides stable file ids, so backlinks
> survive renames on either end. A plugin's `Extractor` finds them (`stilla://f/<uuid>`, embed `src`); a scan or an
> index job replaces a file's outgoing links.

## Core schema (original sketch)

```sql
files(id INTEGER PK, path TEXT UNIQUE, parent_id, name, kind, mime, size, mtime, inode, content_hash,
      dir_kind TEXT NULL, indexed_at, extra JSON, deleted INTEGER DEFAULT 0)
-- id is stable across renames (watcher rename events / inode matching) → links survive moves

file_ids(uuid TEXT PK, file_id)          -- public stable ids used in URLs/links (stilla://f/<uuid>)
links(src_file_id, dst_file_id NULL, dst_path, kind)   -- doc links, requirement→issue, etc. → backlinks
tags(file_id, tag)
file_meta(file_id, icon, cover, color, props JSONB)   -- DB-only by decision; follows file_id across renames
comments(id, file_id, anchor JSONB, author, body, resolved, created_at)  -- for any file type
favorites(user_id, file_id); recents(user_id, file_id, at)

users(id, username, display_name, password_hash, role, created_at, disabled)
sessions(id, user_id, created_at, expires_at, ua, ip)
api_tokens(id, user_id, name, hash, scopes, created_at, last_used_at)
acl(path_prefix, principal, perms)        -- see doc 12
shares(id, file_id, created_by, token, perms, password_hash NULL, expires_at NULL)

jobs(id, kind, payload JSON, state, attempts, run_after, progress, error, created_at, updated_at)
thumbs(file_id, size, content_hash, blob_path)
user_prefs(user_id, key, value JSON)       -- default handlers, view modes, etc.
plugin_kv(plugin_id, key, value BLOB)
```

Plugins add tables prefixed `p_<id>_` (e.g. `p_media_items`, `p_projects_reqs`, `p_automations_runs`).
These are always **projections** of files (rebuildable by re-running the plugin's indexer).

## Indexing pipeline

1. **Initial scan**: parallel walk (`ignore` crate, respects `.stillaignore` + `.gitignore` optional) → upsert `files`.
2. **Watcher** (`notify` debounced 500ms) → `FileChanged` events → enqueue `index` jobs.
3. **Periodic reconcile** (configurable, default hourly) for missed events / network filesystems.
4. `index` job per file: compute hash (lazy, large files sampled), call matching plugin `Indexer`s:

```rust
pub trait Indexer {
    fn matches(&self, meta: &FileMeta) -> bool;
    async fn index(&self, ctx: &IndexCtx, file: &FileRef) -> Result<IndexOutput>;
}
pub struct IndexOutput {
    pub text: Option<String>,          // full text for tantivy
    pub title: Option<String>,
    pub fields: Vec<(String, Value)>,  // facets: status, assignee, artist, req_type...
    pub links: Vec<Link>,              // outgoing references
    pub tags: Vec<String>,
}
```

Git repos: index only the repo's metadata + README + (optional) HEAD tree text files; `.git/` internals excluded.

## Search (Tantivy)

Fields: `file_id, path (tokenized + raw), name, title, body, mime, kind, tags, owner, mtime, facets (json)`.

Query language (parsed in core, compiled to tantivy):
`invoice type:pdf in:/Work modified:>2026-01-01 tag:finance status:done is:todo`.

API: `GET /api/search?q=&path=&limit=&cursor=` → hits with snippets/highlights; ACL-filtered post query
(path-prefix filter added to query for efficiency).

Command palette (Ctrl+K) uses search + recent files + commands.

## Virtual directories

Not indexed unless `index = true` on the mount. When enabled, a `crawl` job walks it with provider-declared limits; entries
stored in `files` with `provider` column ≠ local; text from `FileMeta.extra` (title/description) only — no content fetch unless the
mount opts in (`index_content = true`).
