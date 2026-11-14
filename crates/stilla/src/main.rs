//! `stilla`: serve the workspace suite, and administer it.

mod admin;
mod config;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context;
use clap::{Args, Parser, Subcommand};

use crate::config::FileConfig;

#[derive(Parser)]
#[command(name = "stilla", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Serve the web app and the API.
    Serve(Serve),
    /// Manage instance administrators (who installs plugins, sees every
    /// workspace in the admin dashboard, …).
    Admin {
        #[command(flatten)]
        common: Common,
        #[command(subcommand)]
        action: AdminAction,
    },
}

#[derive(Subcommand)]
enum AdminAction {
    /// Make an existing account an instance administrator.
    Grant { email: String },
    /// Stop an account being an instance administrator.
    Revoke { email: String },
    /// List instance administrators.
    List,
}

/// What every command needs: where the data is and which database.
#[derive(Args)]
struct Common {
    /// Where workspaces and Stilla's own state live (and `stilla.toml`).
    #[arg(long, env = "STILLA_DATA_DIR", default_value = "./data", global = true)]
    data_dir: PathBuf,
    /// Postgres URL (default postgres://postgres@127.0.0.1:5432/stilla).
    #[arg(long, env = "STILLA_DATABASE_URL", global = true)]
    database_url: Option<String>,
}

#[derive(Args)]
struct Serve {
    #[command(flatten)]
    common: Common,
    #[arg(long, env = "STILLA_HOST")]
    host: Option<String>,
    #[arg(long, env = "STILLA_PORT")]
    port: Option<u16>,
    /// Listen for Git over SSH on this port.
    #[arg(long, env = "STILLA_GIT_SSH_PORT")]
    git_ssh_port: Option<u16>,
    /// Mark the session cookie `Secure`. On whenever Stilla is reached over
    /// HTTPS, which is every deployment but a local one.
    #[arg(long, env = "STILLA_SECURE_COOKIES")]
    secure_cookies: Option<bool>,
    /// Largest single upload in MiB (0 = no limit).
    #[arg(long, env = "STILLA_MAX_UPLOAD_MB")]
    max_upload_mb: Option<u64>,
    /// Leave a built-in plugin out (repeatable; adds to `disabled_plugins`).
    #[arg(long, value_name = "ID")]
    disable_plugin: Vec<String>,
}

/// The plugins linked into this binary.
fn builtin_plugins() -> Vec<Box<dyn stilla_plugin_api::Plugin>> {
    vec![
        Box::new(stilla_plugin_docs::Docs),
        Box::new(stilla_plugin_hello::Hello),
        Box::new(stilla_plugin_kanban::Kanban),
        Box::new(stilla_plugin_sheets::Sheets),
        Box::new(stilla_plugin_bases::Bases),
        Box::new(stilla_plugin_todo::Todo),
        Box::new(stilla_plugin_projects::Projects),
        Box::new(stilla_plugin_media::Media),
        Box::new(stilla_plugin_metadata::Metadata),
        Box::new(stilla_plugin_downloads::Downloads),
    ]
}

#[ntex::main]
async fn main() -> anyhow::Result<()> {
    // Dependencies enable both Ring and AWS-LC, so Rustls needs an explicit default.
    rustls::crypto::ring::default_provider()
        .install_default()
        .map_err(|_| anyhow::anyhow!("Rustls crypto provider already initialized"))?;
    match Cli::parse().command {
        Command::Serve(args) => serve(args).await,
        Command::Admin { common, action } => {
            let (data_dir, file) = prepare(&common)?;
            let plugins =
                stilla_plugin_api::PluginRegistry::new(builtin_plugins(), &file.disabled_plugins)?;
            let mut app = stilla_platform::load_app(&data_dir, &plugins.resources())?;
            if let Some(url) = common.database_url.or(file.database_url) {
                app.config.database.url = url;
            }
            let platform = apiplant_server::Platform::boot(app, Default::default()).await?;
            let state = platform.state();
            match action {
                AdminAction::Grant { email } => admin::grant(state, &email).await,
                AdminAction::Revoke { email } => admin::revoke(state, &email).await,
                AdminAction::List => admin::list(state).await,
            }
        }
    }
}

fn prepare(common: &Common) -> anyhow::Result<(PathBuf, FileConfig)> {
    std::fs::create_dir_all(&common.data_dir)
        .with_context(|| format!("creating {}", common.data_dir.display()))?;
    let data_dir = std::fs::canonicalize(&common.data_dir)?;
    let file = FileConfig::load(&data_dir)?;
    Ok((data_dir, file))
}

async fn serve(args: Serve) -> anyhow::Result<()> {
    let (data_dir, file) = prepare(&args.common)?;
    let mut disabled = file.disabled_plugins.clone();
    disabled.extend(args.disable_plugin);

    let mut all = builtin_plugins();
    let builtin_ids: Vec<&str> = all.iter().map(|p| p.manifest().id).collect();
    // Installed plugins (doc 03): `<data_dir>/plugins/<id>/`.
    let installed = stilla_plugin_api::native::load_all(&data_dir, &builtin_ids);
    all.extend(installed);
    let plugins = stilla_plugin_api::PluginRegistry::new(all, &disabled)?;
    let mut app = stilla_platform::load_app(&data_dir, &plugins.resources())?;
    let _telemetry = apiplant_server::telemetry::init(&app.config.observability, "stilla");
    if let Some(host) = args.host.or(file.host) {
        app.config.server.host = host;
    }
    if let Some(port) = args.port.or(file.port) {
        app.config.server.port = port;
    }
    if let Some(url) = args.common.database_url.or(file.database_url) {
        app.config.database.url = url;
    }
    if let Some(name) = file.session_cookie_name {
        anyhow::ensure!(
            !name.is_empty()
                && name.len() <= 64
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
            "session_cookie_name must contain 1–64 ASCII letters, digits, underscores or dashes"
        );
        app.config.auth.cookie_name = name;
    }
    app.config.auth.cookie_secure = args.secure_cookies.or(file.secure_cookies).unwrap_or(false);
    if let Some(url) = &file.public_url {
        app.config.server.public_url = url.trim_end_matches('/').to_string();
    }
    // Sign-in providers (doc 12): the session lands in the cookie, the
    // browser on the files.
    for (name, p) in &file.oauth {
        let mut p = p.clone();
        if let Err(e) = config::discover(&mut p).await {
            tracing::warn!(provider = %name, error = %e, "sign-in provider left out");
            continue;
        }
        app.config.oauth.providers.insert(
            name.clone(),
            apiplant_core::config::OAuthProviderConfig {
                client_id: p.client_id,
                client_secret: p.client_secret,
                // What OpenID Connect providers answer email and name to.
                scopes: p.scopes.unwrap_or_else(|| {
                    if p.issuer.is_some() {
                        "openid email profile".into()
                    } else {
                        String::new()
                    }
                }),
                authorize_url: p.authorize_url.unwrap_or_default(),
                token_url: p.token_url.unwrap_or_default(),
                userinfo_url: p.userinfo_url.unwrap_or_default(),
                style: p.style.unwrap_or_default(),
                label: p.label.unwrap_or_default(),
                pkce: p.pkce,
                icon: p.icon.unwrap_or_default(),
                ..Default::default()
            },
        );
    }
    if app.config.oauth.enabled() {
        app.config.oauth.success_redirect = "/f/".into();
        app.config.oauth.failure_redirect = "/login?error=oauth".into();
        // apiplant adds its handshake table when `[oauth]` is in the file it
        // loads; these providers come from stilla.toml, so add it here.
        for (name, toml) in apiplant_core::defaults::oauth_builtins() {
            if !app.resources.contains_key(name) {
                app.add_resource(toml, "apiplant oauth")?;
            }
        }
    }
    let max_upload_mb = args.max_upload_mb.or(file.max_upload_mb).unwrap_or(0);
    tracing::info!(data_dir = %data_dir.display(), "starting stilla");

    let mut platform = apiplant_server::Platform::boot(app, Default::default()).await?;
    let stilla = stilla_platform::Stilla::boot(&data_dir, platform.state().db.clone()).await?;
    stilla_platform::register_hooks(&mut platform, stilla.clone())?;
    // Before indexing starts, so the first scan already reads plugin formats.
    if let Ok(mut extractors) = stilla.extractors.write() {
        extractors.extend(plugins.extractors());
    }
    let _indexing = stilla.start_background(4).await?;
    plugins.init(&stilla_plugin_api::HostContext {
        stilla: stilla.clone(),
    })?;
    let ssh_port = args.git_ssh_port.or(file.git_ssh_port);
    let ssh_bind = file
        .git_ssh_bind
        .unwrap_or_else(|| platform.state().app.config.server.host.clone());
    let organization_table = platform
        .state()
        .app
        .resources
        .get("organization")
        .map(|resource| resource.table_name())
        .ok_or_else(|| anyhow::anyhow!("the platform has no organization resource"))?;
    let routes = stilla_http::install(stilla_http::Setup {
        stilla,
        plugins: Arc::new(plugins),
        max_upload_bytes: (max_upload_mb > 0).then(|| max_upload_mb * 1024 * 1024),
    });
    if let Some(port) = ssh_port {
        stilla_http::git_ssh::start(
            &data_dir,
            &ssh_bind,
            port,
            file.git_ssh_host,
            organization_table,
        )
        .await?;
    }
    platform.serve_with(routes).await
}
