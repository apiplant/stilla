# 12 — Security, Auth, Sharing

> **Superseded in part by doc 15**: identity, sessions, API keys, OAuth, organisations (workspaces), roles, impersonation and the admin UI are provided by apiplant. This doc keeps Stilla-specific rules.

## Users & auth (via apiplant)

- Users, password hashing, JWT sessions, API keys, OAuth, email flows, rate limiting: apiplant.
- Browser sessions: the apiplant JWT carried in an HttpOnly cookie + CSRF header (upstream addition, doc 15) so media/img/WS requests authenticate.
- API keys used by git basic auth, WebDAV, CLI, automations, the RetroArch agent; Stilla adds scopes (`fs:read`, `fs:write`, `git`, `automations`).
- Audit log for admin and impersonation actions (`audit_event` resource).

**Built (M4): sign-in providers.** `stilla.toml` names them under `[oauth.<name>]`: `github`, `google`, `linkedin` and
`x` with a client id and secret; any OpenID Connect provider (Keycloak, Authentik, Authelia, Zitadel, Google
Workspace…) with an `issuer`, whose `.well-known/openid-configuration` gives the endpoints at start (and PKCE when it
offers S256); scopes default to `openid email profile`. Stilla hands them to apiplant's OAuth, so the session is the
same JWT cookie as a password sign-in; a verified email signs in to the account that has it. The login page shows a
"Continue with …" button per provider; a failed sign-in comes back to `/login?error=oauth`. Register
`<public_url>/api/platform/auth/oauth/<name>/callback` with the provider. Tested against a mock provider
(`tests/e2e/oidc_mock.py`, `tests/e2e/auth.sh`).

## Authorization

- Tenant boundary = apiplant organisation (workspace): a caller only reaches workspaces they are a member of (`X-Organization`).
- Inside a workspace: membership role gives the default on the root; `acl_grant` resource rows (path prefix, user/role, perms read|write|share|admin) refine it, most specific prefix wins, deny overrides.
- Default config: each user gets `/Users/<name>` private + shared spaces configured by admin; a personal install is just one user with their personal workspace.
- Every VFS call goes through `Ctx { principal, perms }`; plugins cannot bypass (built-ins use the same handle). Search results filtered by ACL.
- Share links: tokenized, optional password/expiry, read or edit; edit links for docs allow anonymous collab with a guest name.

**Built (M4): workspaces, members and access.** Any account creates workspaces (the switcher's "New workspace…"; an
apiplant organisation, whose creator is its admin) and each has its own files, index and versions. **Members**
(`/members`; `/api/workspace/members`): admins add people who have an account by email with a role, change roles and
remove them; anyone leaves; a workspace always keeps an admin. Roles: `admin` (everything), `member` (read and
write), `viewer` (read), `guest` (only what grants open). **Grants** (`stilla_acl_grant`; `/api/access/grants`; a
folder's or file's "Access…"): a person, a role or everyone gets no access, view or edit under a path; the most
specific path wins, then a person over a role over everyone, then "none"; admins and instance admins always have
everything (`stilla_plugin_api::access`). Enforced in the file API (list and search show only what may be read; a
path that may not be read is "not found"; walking to a folder granted below a closed one works), uploads, versions,
comments, trash, starred and recent, live events, live documents (a viewer joins read-only: their edits are
dropped), every plugin route with `?path=` (checked in `request_workspace`) and every plugin write (`write_file`
checks the acting user). Read-only folders show "View only" instead of New and Upload. Tested by
`tests/e2e/access.sh` and `web/e2e/people.mjs`.

**Built (M4): share links.** "Share link…" on a file or folder (anyone who may change it) makes a link
`/s/<token>` that opens without an account: a file shown when the browser can (image, video, audio, PDF) and always
downloadable, or a folder to browse, read-only. Optional password (argon2; a right answer gives a 12-hour key, a
wrong one is answered slowly) and end date (a day, a week, a month); links list their downloads and can be removed
at once. A link reaches only what was shared (paths are resolved inside it), sends `noindex`, and serves files with
ranges like the file API. `stilla_share_link`; `/api/shares`, `/api/s/<token>/…`; tested by `tests/e2e/shares.sh`
and `web/e2e/people.mjs`. **Edit links** ("Can edit"): the guest picks a name and opens documents in their own editor
(the plugin's UI, with a `ShareClient` that talks through `/api/s/<token>/…`), live with members, cursors and all;
in a shared folder they can also add files. Their changes are versioned with the source "share link". A view link
joins documents read-only and refuses every write.

## Plugin & automation safety

- Plugins are native `.so` = trusted code; only instance admins install them; manifest permissions are shown on install. Marketplace with signing later.
- Automations never run on the host: Firecracker microVMs only (doc 11).
- Plugin UI: same-origin → trusted on install (shown clearly in UI). CSP: `script-src 'self'`, no inline scripts except import map hash.
- Path traversal guards centralized in `stilla-vfs`; fuzz tests for path normalization.
- Uploads: size limits, no execution; served with `Content-Disposition` + `X-Content-Type-Options: nosniff`; HTML/SVG served from raw endpoint as attachment or sandboxed.

## Deployment

- TLS: behind reverse proxy (recommended) or built-in rustls with ACME (later).
- Docker image (with ffmpeg + git), systemd unit, `stilla.toml` example.
- Backups: workspace roots + version stores (doc 16) + a Postgres dump (`pg_dump`). `stilla backup` orchestrates all three consistently.

## Accounts and quotas (M4.5, built)

- **Sign-up** is open by default; an instance admin closes it in Accounts (`stilla_instance_settings.signup_open`).
  Closed, a `user` create by nobody signed in is refused (403): password registration and a first OAuth sign-in
  alike. Accounts an admin creates still go through. The sign-in page hides "Create one".
- **Quotas** (`stilla_platform::quota`): a person's quota (their own in `stilla_user_quota`, else the default) covers
  the live files of every workspace they own, the owner being the workspace's first admin. History does not count;
  the trash does until emptied. Usage is measured on disk, cached for a minute and adjusted by each write. A write,
  copy or finished upload that would go over is refused with **507** and says how much is left; an upload is refused
  when it starts, from its declared size.
- `GET /api/instance`, `POST /api/instance/settings`, `POST /api/instance/users/{id}/quota` (instance admins),
  `GET /api/instance/signup` (anyone), `GET /api/me/storage` (the sidebar meter).
