# 02 — Virtual File System (VFS)

The VFS is the backbone. Every feature is expressed as **paths, files and directories**.

## Paths

- `VfsPath`: normalized, absolute, UTF-8, `/`-separated, no `..`, no trailing slash (except root).
- Mapped to disk with strict containment checks (canonicalize + prefix check, symlink policy configurable: `follow-inside-root` default).
- Hidden internal dir `/.stilla` is never exposed.

## Providers

```rust
#[async_trait]
pub trait VfsProvider: Send + Sync {
    fn id(&self) -> &str;
    fn capabilities(&self) -> ProviderCaps;            // read, write, rename, watch, seek, index_by_default
    async fn stat(&self, ctx: &Ctx, path: &VfsPath) -> Result<FileMeta>;
    async fn list(&self, ctx: &Ctx, path: &VfsPath, page: Page) -> Result<Listing>;   // paginated, may stream
    async fn open(&self, ctx: &Ctx, path: &VfsPath, range: Option<ByteRange>) -> Result<FileStream>;
    async fn write(&self, ctx: &Ctx, path: &VfsPath, body: ByteStream, opts: WriteOpts) -> Result<FileMeta>;
    async fn mkdir(&self, ctx: &Ctx, path: &VfsPath) -> Result<()>;
    async fn rename(&self, ctx: &Ctx, from: &VfsPath, to: &VfsPath) -> Result<()>;
    async fn delete(&self, ctx: &Ctx, path: &VfsPath, opts: DeleteOpts) -> Result<()>;
}
```

`FileStream` can be:
- `Bytes` stream (with known/unknown length, range support flag),
- `Redirect(url)` (e.g. plugin points to a signed remote URL / HLS manifest),
- `Proxy(upstream request)` (server proxies a remote resource, adds range support if upstream has it).

### Built-in providers

| Provider | Mounted at | Description |
|---|---|---|
| `local` | `/` | The root directory on disk. |
| `trash` | `/.trash` (virtual, per user) | Soft-deleted files (stored in `.stilla/trash/`). |
| `shared` | `/.shared-with-me` | Virtual listing of items shared with the user. |
| plugin providers | anywhere | See below. |

## Mounts

Mount table (stored in `.stilla/mounts.toml`, editable in UI):

```toml
[[mount]]
path = "/Media/Podcasts"
provider = "podcast-rss"
feeds = ["https://example.org/feed.xml"]
index = false                  # default false for plugin mounts
```

Additionally **mount files**: a file `Something.mount` (TOML, same schema without `path`) placed anywhere in the tree
turns into a virtual directory at that location. This keeps the "everything is a file" rule: adding a remote source
= dropping a file in a folder.

Resolution = longest-prefix match over mounts; then provider receives the path relative to its mount.

**Built (M4).** Both kinds exist. The **table** (`.stilla/mounts.toml`, `[[mount]] path provider …settings`) is
edited by workspace admins on the **Mounts** page (`/api/mounts`), which also lists the `.mount` files in the
workspace; a table mount can sit at any path that is not on disk. **Mount files**: `Podcasts.mount`
(`provider = "podcast-rss"` plus the provider's settings) shows a folder `Podcasts` next to it
(`inode/x-stilla-mount`, a cloud icon). A path is inside a mount when a folder on the way is not on disk but
`<name>.mount` is (`stilla_plugin_api::mounts::resolve`). `/api/fs/list`, `stat` and `raw` answer for mounted paths:
listings come from the provider (cached a minute, `&fresh=true` asks again, 90 s deadline), and files are streamed
through the server (`MountFile::Proxy`) with ranges — cut by the server when the source ignores them — so browsers
seek and never talk to the remote host. Every proxied URL and redirect is checked against the server's own network.
Mounted folders are read-only (writes, folders, moves and uploads into them are refused) and not indexed. In the file
manager: New → Mount: <provider> writes the `.mount` file with the provider's example and opens it to edit; a mounted
folder's menu has Mount settings, Refresh and Remove mount.

## File types & handlers

Type resolution order:
1. Directory "kinds": a directory can be typed by marker content
   - contains `.git/` or is a bare repo (`HEAD`, `objects/`, `refs/`) → `inode/x-git-repo`
   - name ends in `.flow` and contains `flow.yaml` → `inode/x-stilla-automation`
   - plugins may register more detectors (`DirDetector` trait, must be O(1) stat checks).
2. File extension → MIME via registry (built-in table + plugin registrations).
3. Content sniffing (`infer` crate, first 512 bytes) only if extension unknown.

Stilla-native extensions:

| Ext | MIME | Plugin |
|---|---|---|
| `.sdoc` | `application/vnd.stilla.doc+json` | docs |
| `.md`, `.markdown`, `.txt` | text/markdown, text/plain | docs |
| `.ssheet` | `application/vnd.stilla.sheet+json` | sheets |
| `.xlsx`, `.csv`, `.ods` (read) | standard | sheets |
| `.sbase` | `application/vnd.stilla.base+json` | bases |
| `.todo` / `*.todo.md` | `application/vnd.stilla.todo` | todo |
| `.kanban` | `application/vnd.stilla.kanban+yaml` | kanban |
| `.sproj` | `application/vnd.stilla.project+yaml` | projects |
| `*.flow/` dir | `inode/x-stilla-automation` | automations |
| git repo dir | `inode/x-git-repo` | git |
| audio/video/image | standard | media |
| `.mount` | `application/vnd.stilla.mount+toml` | core |

**Handlers**: plugins register `FileHandler { id, mimes/globs, priority, ui_entry, capabilities(view/edit/create) }`.
`FileMeta.handlers` is the ordered list; user can choose "Open with…" and set per-type defaults (stored per user).
`files.raw` (download / text view / hex) is always the last fallback.

"Directory apps": a typed directory (git repo, automation) opens its app on double click; the generic
folder view is always reachable via "Browse as folder".

## Virtual (plugin) directories

Plugin providers return listings generated by code (API calls, feeds, computed views). Rules:

- **Not indexed / not searchable by default** (`index = false`). Can be enabled per mount.
- If indexing is enabled, the provider must implement `list` cheaply and may implement
  `fn changes_since(cursor) -> ChangeSet` for incremental crawling; the crawler is rate-limited (configurable
  per mount: max depth, max items, interval).
- Listing calls have a **deadline** (default 5s) and results are cached (`ttl` declared by provider per listing).
- Entries may carry rich metadata (`title`, `duration`, `thumbnail_url`, `artist`, `published_at`, …) in
  `FileMeta.extra: serde_json::Value` so the media UI can render posters without opening files.
- Virtual files are read-only unless the provider declares `write`.

## Core VFS HTTP API

```
GET    /api/fs/stat?path=
GET    /api/fs/list?path=&cursor=&limit=&sort=&filter=
GET    /api/fs/raw?path=            # supports Range, ETag, If-None-Match
PUT    /api/fs/raw?path=            # upload/overwrite (If-Match)
POST   /api/fs/upload               # resumable chunked uploads (tus-like: create/patch/head)
POST   /api/fs/mkdir   {path}
POST   /api/fs/move    {from,to,overwrite}
POST   /api/fs/copy    {from,to}
POST   /api/fs/delete  {paths, permanent}
POST   /api/fs/create  {path, template}  # e.g. new .sdoc/.kanban from plugin template
GET    /api/fs/thumb?path=&size=
GET    /api/fs/zip?paths=               # streamed zip download
```
