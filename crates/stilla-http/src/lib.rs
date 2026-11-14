//! Stilla's own HTTP routes, mounted beside apiplant's (doc 15).

use std::sync::{Arc, OnceLock};

use apiplant_server::Shared;
use ntex::web;
use stilla_plugin_api::{PluginRegistry, Stilla};

macro_rules! try_or {
    ($e:expr) => {
        match $e {
            Ok(v) => v,
            Err(response) => return response,
        }
    };
}

macro_rules! vfs {
    ($e:expr) => {
        match $e {
            Ok(v) => v,
            Err(e) => return $crate::fs::fail(e.into()),
        }
    };
}

mod comments;
mod events;
mod folder_passwords;
mod fs;
mod git;
pub mod git_ssh;
mod git_write;
mod instance;
mod marks;
mod mounted;
mod people;
mod plugins_admin;
mod range;
mod search;
mod shares;
mod shell;
mod upload;
mod versions;

static REGISTRY: OnceLock<Arc<PluginRegistry>> = OnceLock::new();
static MAX_UPLOAD: OnceLock<Option<u64>> = OnceLock::new();

/// What the routes need, set once before serving.
pub struct Setup {
    pub stilla: Arc<Stilla>,
    pub plugins: Arc<PluginRegistry>,
    /// Largest single upload, in bytes; `None` for no limit.
    pub max_upload_bytes: Option<u64>,
}

pub(crate) fn registry() -> &'static PluginRegistry {
    REGISTRY.get().expect("stilla_http::install was not called")
}

pub(crate) fn max_upload_bytes() -> Option<u64> {
    MAX_UPLOAD.get().copied().flatten()
}

/// Install the shared services and return the route configuration to hand
/// to `Platform::serve_with`.
pub fn install(
    setup: Setup,
) -> impl Fn(&mut web::ServiceConfig<Shared>) + Clone + Send + Sync + 'static {
    stilla_plugin_api::set_host(setup.stilla.clone());
    let plugins = setup.plugins.clone();
    stilla_collab::ws::install(stilla_collab::Collab::new(
        setup.stilla,
        move |name, mime| plugins.codec_for(name, mime),
    ));
    let _ = REGISTRY.set(setup.plugins);
    let _ = MAX_UPLOAD.set(setup.max_upload_bytes);
    |cfg: &mut web::ServiceConfig<Shared>| {
        // Specific scopes before `/api/fs`, which would otherwise match first.
        folder_passwords::routes(cfg);
        comments::routes(cfg);
        marks::routes(cfg);
        stilla_collab::ws::routes(cfg);
        upload::routes(cfg);
        versions::routes(cfg);
        people::routes(cfg);
        shares::routes(cfg);
        plugins_admin::routes(cfg);
        instance::routes(cfg);
        git::routes(cfg);
        git_write::routes(cfg);
        git_ssh::routes(cfg);
        fs::routes(cfg);
        events::routes(cfg);
        search::routes(cfg);
        registry().configure(cfg);
        shell::routes(cfg);
    }
}
