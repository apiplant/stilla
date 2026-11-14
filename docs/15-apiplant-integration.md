# 15 — apiplant as the platform library

Stilla uses [`../apiplant-rs`](../../apiplant-rs) (ntex 4, sea-orm/Postgres) **as a library** for:

- users, sessions/JWT, API keys, OAuth/OIDC, email flows (verify, reset, invites),
- **multitenancy** (organisations, memberships, roles, org classes, global admins, impersonation),
- permissions grammar (`public | authenticated | member | role:x | owner | private`, deny rules),
- the **auto-generated admin dashboard** (`/admin/`) built from resource definitions,
- queues, email, rate limiting, telemetry, OpenAPI — reused where useful.

**apiplant is used as a Rust library**: Stilla's `Cargo.toml` depends on the apiplant crates and Stilla's own `main` boots it
in-process. Stilla does not run the `apiplant` binary, does not use `apiplant run`/`build`, and does not use cdylib
*functions* for its own logic — hooks and custom endpoints are plain Rust closures/handlers registered through the
embedding API. Stilla does **not** reimplement any of this. Doc 12 is rewritten in terms of apiplant.

## What apiplant gives as-is (verified in source)

| Feature | apiplant | Stilla usage |
|---|---|---|
| `App::load(dir)` | loads `main.toml` + `resources/*.toml` | Stilla ships an embedded app dir (see below) |
| Built-in resources | `organization`, `membership`, `membership_role`, `user`, `api_key`, `oauth_connection` | tenants, users, roles |
| Org isolation | `X-Organization` header, auto `organization_id` stamping/filtering | active workspace selection |
| Admin dashboard | embedded SPA, manifest derived from resources | Stilla's admin UI (zero handwritten CRUD screens) |
| Hooks | before/after CRUD via functions | provisioning workspace directories on org create, cleanup on delete |
| Queues | `apiplant-queue` | candidate backend for `stilla-jobs` (evaluate in M0) |
| Storage | dir / S3 | not used for VFS (Stilla owns files); used for avatars |

## Required upstream changes in apiplant — **decided: land in apiplant-rs and publish** (M0 tasks)

1. **Embeddable server** — today the ntex app is assembled by the private `build_app!` macro inside `run_with`. Add:
   ```rust
   pub struct Platform { state: AppState }               // apiplant-server
   impl Platform {
       pub async fn boot(app: App, opts: Options) -> Result<Platform>; // db, migrate, auth, mailer, queues…
       pub async fn serve_with(self, extra: impl Fn(&mut ServiceConfig<Shared>));  // apiplant's routes + Stilla's
       pub fn db(&self) -> &DatabaseConnection;
       pub fn authenticator(&self) -> &Authenticator;
   }
   ```
   `run_with` becomes a thin wrapper around it, so apiplant itself keeps working unchanged.
2. **Caller extractor for host routes** — a public `Caller` / `Principal` extractor (user id, active org id, roles, api key scopes, impersonation info) and `access::check(caller, policy)` so Stilla's own routes (`/api/fs/*`, plugin routes, git, WebDAV) use exactly the same rules.
3. **Programmatic / embedded app dir** — `App::from_embedded(include_dir!(...))` or `App::load` + `App::merge_resources(...)`, so plugin-contributed resources can be added at boot.
4. **Cookie token transport** — the session stays the **same apiplant JWT**; only the transport is new. Opt-in `[auth] cookie = true`:
   login/OAuth also sets it as an `HttpOnly; Secure; SameSite=Lax` cookie, and the auth middleware reads `Authorization: Bearer` **or** the cookie (Bearer wins).
   Cookie-authenticated mutating requests require a CSRF header (double-submit token). Logout clears the cookie. This makes `<video src>`, `<img>`, downloads and WebSocket work.
5. **API-key login** — already in apiplant; Stilla only maps git/WebDAV HTTP Basic (`username:apikey`) onto it (Stilla-side adapter; upstream only if trivial).
6. **ntex upgrade**: done. apiplant-rs and Stilla are both on ntex 4.8, and `ntex-ratelimiter` was replaced by an in-crate token bucket (doc 18).

**Database: Postgres, decided.** Stilla and apiplant both use Postgres (sea-orm/sea-query); no SQLite plan. Dev uses docker-compose; production docs ship compose + systemd examples.

Order of upstream work: (1) ntex upgrade → (2) `Platform` embedding → (3) `Caller` + `access::check` public → (4) embedded/merged resources → (5) cookie transport. Each is a separate apiplant PR + release (0.11.x).

Dependency: `apiplant-server` with `default-features = false` and only the features Stilla uses (doc 18)
plus `apiplant-core`, `apiplant-db`, `apiplant-auth`. During development a `[patch]` to the local path; Stilla releases depend on published apiplant versions only.

## The embedded apiplant app (`crates/stilla-platform/app/`)

```
app/
├── main.toml                # [app] name="Stilla", [server] base_path="/api/platform", [admin] path="/admin",
│                            # [organization] enabled=true global_admin_role="superadmin", [auth] cookie=true
└── resources/
    ├── workspace_settings.toml   # per-org: quota (live files only), versions_dir, versioning policy, default handlers
    ├── file_meta.toml            # NOT a resource: see doc 04 (per-file icon/cover/tags/comments live in Stilla tables)
    ├── mount.toml                # plugin mounts (provider, config json, index flag)
    ├── share.toml                # share links (file uuid, perms, expiry, password hash)
    ├── acl_grant.toml            # path-prefix grants inside an org (principal, perms)
    ├── plugin_install.toml       # global: installed plugins, approved permissions, enabled
    ├── plugin_setting.toml       # per-org plugin settings
    ├── secret.toml               # per-org secrets for automations / sources (encrypted at rest, value write-only)
    ├── version_retention.toml    # per-org/per-path retention rules (doc 16)
    └── audit_event.toml          # read-only for admins
```

Each gets `[admin] group = "…"`, so the dashboard shows tidy sections (Workspaces, Sharing, Plugins, Automations, Storage).
**Plugins may contribute resources** (`Registrar::resource(toml)`) → automatically in admin UI and API (e.g. `media_library`,
`automation_runner`). Admin UI therefore needs no Stilla-specific code; Stilla's shell only links to `/admin/`.

Hooks implemented as in-process Rust functions (registered via the embedding API, not cdylib):
- `organization.after_create` → create `<data_dir>/workspaces/<org-slug>/` and default folders.
- `organization.after_update` (slug changed) → rename the workspace directory + version/index dirs atomically (workspace is read-only during the move).
- `organization.after_delete` → move workspace to `.stilla/deleted-workspaces/` (grace period job).
- `membership.after_create` → create `/Users/<username>` inside the org if `personal_folders = true`.

## Tenancy model in Stilla

| apiplant | Stilla |
|---|---|
| organisation | **workspace** = an isolated VFS root + its own index, versions, mounts, plugins settings |
| personal organisation (auto-created per user) | personal drive |
| membership role `admin` | workspace admin (members, mounts, plugins settings, retention) |
| role `member` / custom (`editor`, `viewer`, `guest`) | default perms on workspace root |
| `acl_grant` rows | finer path-prefix permissions within the workspace (doc 12) |
| global admin (`superadmin`) | instance admin: installs `.so` plugins, quotas, RetroArch/runner config |
| impersonation | support/debug, audited |

Workspace roots (**multitenant always, via apiplant**; `[organization] enabled = true`):
- `stilla serve --data-dir /var/lib/stilla` → `<data_dir>/workspaces/<org-slug>/` per organisation.
- Slug comes from apiplant's `organization.slug`; it must be filesystem-safe (`[a-z0-9-]`, validated by a before-create/update hook) and unique.
- Every user's personal organisation → personal drive (slug = username).
- A single-person install is simply one user with their personal workspace — same code path, no special mode.

Every request: apiplant middleware resolves caller + active org → Stilla resolves `WorkspaceCtx { org, root, vfs, index, versions }` (cached) → VFS ops with ACL.
Frontend: workspace switcher in sidebar sends `X-Organization` (and cookie stores last active org).

## Database layout

One Postgres database:
- apiplant-managed tables (resources above).
- Stilla-owned derived tables (`files`, `links`, `tags`, `jobs`, `thumbs`, `versions`, `p_<plugin>_*`) via Stilla's own migrations (sea-query/sqlx), **every row has `organization_id`**, all queries go through a repository layer that requires a `WorkspaceCtx`.
- These high-volume tables are intentionally *not* apiplant resources (no generic CRUD over the file index), but a few read-only admin views can be exposed as resources with `[permissions] all = "role:admin"` if needed.
- Tantivy: one index per workspace (`<data_dir>/index/<org-slug>/`).
- Per-file metadata for any file (icon, cover, tags, comments, custom props) is **DB-only** (Stilla tables keyed by stable `file_id`), never sidecar files.
