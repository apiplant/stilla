//! apiplant, embedded (doc 15): accounts, organisations, permissions and the
//! admin dashboard come from apiplant; this crate adds what Stilla means by
//! an organisation, a **workspace**: a directory under
//! `<data_dir>/workspaces/<org-slug>/`.

pub mod extract;
mod files;
mod hooks;
mod indexing;
pub mod quota;
pub mod thumbs;
mod workspace;

use std::path::{Path, PathBuf};

use anyhow::Context;
use apiplant_core::App;
use include_dir::{Dir, include_dir};

pub use files::{Actor, Files, OrgEvent, Stilla};
pub use hooks::register as register_hooks;
pub use indexing::{Indexing, is_text};
pub use stilla_vfs::WriteOpts;
pub use workspace::{Workspace, Workspaces, is_safe_slug};

/// The apiplant app Stilla runs: `main.toml` and `resources/`.
static APP_DIR: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/app");

/// Where the embedded app is written: apiplant loads an app from disk.
pub fn app_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(stilla_core::INTERNAL_DIR).join("platform")
}

/// Load Stilla's apiplant app: `main.toml` from the embedded directory
/// (written under `data_dir`, since apiplant reads its configuration from
/// disk), then Stilla's resources and `extra` (plugin resources), added with
/// `App::add_resource` straight from the binary. Environment references
/// (`${STILLA_DATABASE_URL}`, …) are resolved as each is read.
pub fn load_app(data_dir: &Path, extra: &[(String, &'static str)]) -> anyhow::Result<App> {
    let dir = app_dir(data_dir);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).with_context(|| format!("clearing {}", dir.display()))?;
    }
    std::fs::create_dir_all(&dir)?;
    let main = APP_DIR
        .get_file("main.toml")
        .context("the embedded app has no main.toml")?;
    std::fs::write(dir.join("main.toml"), main.contents())?;
    let mut app = App::load(&dir).with_context(|| format!("loading {}", dir.display()))?;

    let own = APP_DIR
        .get_dir("resources")
        .map(|d| d.files().collect::<Vec<_>>())
        .unwrap_or_default();
    for file in own {
        let text = file
            .contents_utf8()
            .context("a resource file is not UTF-8")?;
        let source = format!("stilla {}", file.path().display());
        app.add_resource(text, &source)
            .with_context(|| source.clone())?;
    }
    for (source, text) in extra {
        app.add_resource(text, source)
            .with_context(|| source.clone())?;
    }
    Ok(app)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_embedded_app_loads() {
        let dir = std::env::temp_dir().join(format!("stilla-test-{}", uuid::Uuid::new_v4()));
        let app = super::load_app(&dir, &[]).unwrap();
        assert!(app.config.auth.cookie);
        assert_eq!(app.config.server.base_path, "/api/platform");
        assert!(app.resources.contains_key("workspace_settings"));
        assert!(app.resources.contains_key("organization"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod config_tests {
    /// A bare role in `global_admin_role` would make every account a global
    /// admin (each is the admin of its personal organisation).
    #[test]
    fn global_admins_are_scoped_to_an_org_class() {
        let dir = std::env::temp_dir().join(format!("stilla-test-{}", uuid::Uuid::new_v4()));
        let app = super::load_app(&dir, &[]).unwrap();
        assert!(
            app.config
                .organization
                .global_admin_role
                .contains("@org_class=")
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
