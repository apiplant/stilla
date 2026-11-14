# 18 — apiplant-rs: Cargo features and the ntex 4 upgrade

Stilla uses apiplant as a Rust library (doc 15) and needs only part of it.
`apiplant-server` now splits its subsystems into Cargo features, so Stilla
compiles only what it uses. All of this work is committed on the apiplant-rs branch
`feature-split-and-cookie-auth` (not pushed).

## Features in `apiplant-server`

| Feature | Brings | Stilla |
|---|---|---|
| `typescript` | V8 (`deno_core`), TypeScript functions | **off**: everything in Stilla is Rust |
| `payments` | Stripe, `/billing` | off |
| `ai` | `/ai`, agents, `chat` | off |
| `cache` | Redis | off |
| `telemetry` | OpenTelemetry + OTLP | off (may become a Stilla feature later) |
| `email` | lettre, liquid templates, invitations, address confirmation, password reset | **on** |
| `oauth` | `/auth/oauth/*` | **on** |
| `storage` | `/uploads`, `/files` | **off**: Stilla owns all file routes (`/files` is free) |
| `queues` | `/queues/{topic}`, `[publish]`, the subscriber | **on** (candidate backend for `stilla-jobs`) |
| `admin` | the embedded admin dashboard | **on**: the auto-generated admin UI |

```toml
# stilla's Cargo.toml
apiplant-server = { version = "0.11", default-features = false, features = [
  "email", "oauth", "queues", "admin",
] }
```

`default` is everything, and the `apiplant` binary turns on everything except
`typescript`, which its own slim switch controls, so `apiplant run` is
unchanged.

Function support (`apiplant-abi`, `abi_stable`) is always compiled in. Hooks,
access checks and CRUD depend on it throughout, and Stilla links `abi_stable`
for its own `.so` plugins anyway.

**How it works.** When a feature is off, its types are replaced by stand-ins in
`src/optional.rs`. For an optional service (Mailer, Payments, Ai, Cache,
Providers, Storage) the stand-in is an empty enum, so the `Option` that holds
it is always `None`. The queue becomes a unit struct that refuses to publish.
The feature's routes and modules are behind `#[cfg]`, and `telemetry_off.rs`
keeps logging working without OpenTelemetry.

**Config is checked against the build.** `optional::check` refuses to boot if
`main.toml` configures a subsystem the build lacks, and names the missing
feature. Two subsystems are on by default in config, so they get softer
handling:

- **storage:** without the feature, `backend = "local"` is read as `none`; only
  an explicit `s3` is refused.
- **admin:** without the feature, the dashboard is not served and boot only
  warns.

**Dependency tree** (unique crates, `cargo tree -e normal`):

| Build | Crates |
|---|---|
| All features (before this work, the only option) | 561 |
| Stilla's features (`email`, `oauth`, `queues`, `admin`) | 397 |
| No optional features | 332 |

## ntex 4

apiplant-rs moved from ntex 2.18 to **ntex 4.8** (latest), and Stilla uses the
same major version.

- `ntex-ratelimiter` was dropped. Its 0.4 release is built on ntex 3, which
  would have compiled a second web stack. apiplant only used its token buckets,
  so they now live in `apiplant-server/src/token_bucket.rs` (same algorithm,
  same names).
- **App state.** ntex 4 removed `web::types::State`. The app state is now
  `Shared(Arc<AppState>)`, and `apiplant_server::State<AppState>` is the
  extractor, built on `FromRequest<Shared>`, so handler signatures did not
  change. Stilla's handlers use the same `State` and `Caller` extractors.
- **Middleware.** The rate-limit and telemetry middlewares are ported to
  `ntex-service` 5 (`Middleware<S, St>`, `Service<St, Req>`, `Ctx`,
  `forward!`). Middleware now runs in registration order, so telemetry is
  registered first to stay outermost.
- **Route registration.** `build_app!` registers everything inside
  `App::configure` / `Scope::configure`, because `service()` and `route()` now
  return a different builder type.
- **Uploads.** ntex 4 only has an app-wide payload limit, so uploads read
  their body as a stream and enforce `[storage] max_size_mb` chunk by chunk,
  only after the caller is authenticated.
- **Server.** `HttpServer::with_config` gives every worker the same `Shared`
  state. `Platform::serve_with` takes `Fn(&mut ServiceConfig<Shared>)`.

## Also done on the branch

- JWT-in-cookie transport (`[auth] cookie`), CSRF double-submit,
  `POST /auth/logout`.
- `Platform::boot` / `serve` / `serve_with`, the `Caller` extractor with
  `require(policy)`, and public `AppState`, `Shared`, `State` and `Caller`.
- Docs: apiplant's `docs/embedding.md`, the cookie section in
  `docs/authentication.md`, and the configuration table.

## Commits (apiplant-rs, branch `feature-split-and-cookie-auth`)

- `03b4e1c`: features, cookie sessions, embedding (`Platform`, `Caller`), ntex 4.
- `49320d8`: the admin manifest lists the compiled features (`features`).
- `a7580df`: a CI job runs `cargo hack clippy --each-feature --all-targets -- -D warnings`
  over apiplant-server and apiplant-assets.
- `c427397`: tokio features are listed per crate instead of `full`. Stilla's build
  gets rt, sync, time, fs, net, io-util and macros only (`full` still comes in
  with `typescript`, through deno_core).

## Later apiplant work (0.11.1)

- `Platform::on(resource, event, closure)`: native Rust hooks; Stilla's organisation hooks use them.
- `App::add_resource(toml, source)`: resources added at boot; Stilla's own and plugins' resources use it.

## Not done yet

- `/auth/logout` and the cookie in the OpenAPI document.
