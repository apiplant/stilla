//! `<data_dir>/stilla.toml`: settings that belong with the deployment.
//! Flags and `STILLA_*` variables win over the file; the file wins over the
//! defaults.
//!
//! ```toml
//! host = "0.0.0.0"
//! port = 8640
//! database_url = "postgres://stilla@db/stilla"
//! secure_cookies = true
//! max_upload_mb = 4096
//! disabled_plugins = ["hello"]
//! public_url = "https://files.example.org"   # for sign-in redirects and links
//!
//! # Sign in with an OpenID Connect provider (Keycloak, Authentik, Google…):
//! [oauth.company]
//! issuer = "https://id.example.org/realms/main"   # endpoints found by discovery
//! client_id = "stilla"
//! client_secret = "…"
//! label = "Company account"
//! ```
//!
//! `github`, `google`, `linkedin` and `x` need only `client_id` and
//! `client_secret`; any other provider names an `issuer` (or its three
//! endpoints). The redirect URI to register is
//! `<public_url>/api/platform/auth/oauth/<name>/callback`.

use std::path::Path;

use anyhow::Context;
use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileConfig {
    pub host: Option<String>,
    pub port: Option<u16>,
    pub database_url: Option<String>,
    pub git_ssh_port: Option<u16>,
    pub git_ssh_bind: Option<String>,
    pub git_ssh_host: Option<String>,
    pub session_cookie_name: Option<String>,
    pub secure_cookies: Option<bool>,
    pub max_upload_mb: Option<u64>,
    #[serde(default)]
    pub disabled_plugins: Vec<String>,
    pub public_url: Option<String>,
    #[serde(default)]
    pub oauth: std::collections::BTreeMap<String, OAuthProvider>,
}

/// One sign-in provider (doc 12).
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OAuthProvider {
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
    /// OpenID Connect issuer: `<issuer>/.well-known/openid-configuration`
    /// gives the endpoints.
    pub issuer: Option<String>,
    pub authorize_url: Option<String>,
    pub token_url: Option<String>,
    pub userinfo_url: Option<String>,
    pub scopes: Option<String>,
    pub label: Option<String>,
    pub icon: Option<String>,
    /// `oidc` (default) or `github`.
    pub style: Option<String>,
    pub pkce: Option<bool>,
}

/// Fill a provider's endpoints from its issuer's discovery document.
pub async fn discover(p: &mut OAuthProvider) -> anyhow::Result<()> {
    let Some(issuer) = &p.issuer else {
        return Ok(());
    };
    if p.authorize_url.is_some() && p.token_url.is_some() && p.userinfo_url.is_some() {
        return Ok(());
    }
    let url = format!(
        "{}/.well-known/openid-configuration",
        issuer.trim_end_matches('/')
    );
    let doc: serde_json::Value = reqwest::Client::new()
        .get(&url)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .with_context(|| format!("fetching {url}"))?
        .error_for_status()
        .with_context(|| format!("fetching {url}"))?
        .json()
        .await
        .with_context(|| format!("reading {url}"))?;
    let field = |k: &str| doc[k].as_str().map(str::to_string);
    p.authorize_url = p.authorize_url.take().or(field("authorization_endpoint"));
    p.token_url = p.token_url.take().or(field("token_endpoint"));
    p.userinfo_url = p.userinfo_url.take().or(field("userinfo_endpoint"));
    if p.pkce.is_none()
        && doc["code_challenge_methods_supported"]
            .as_array()
            .is_some_and(|m| m.iter().any(|x| x == "S256"))
    {
        p.pkce = Some(true);
    }
    anyhow::ensure!(
        p.authorize_url.is_some() && p.token_url.is_some() && p.userinfo_url.is_some(),
        "{url} lacks an authorization, token or userinfo endpoint"
    );
    Ok(())
}

impl FileConfig {
    pub fn load(data_dir: &Path) -> anyhow::Result<FileConfig> {
        let path = data_dir.join("stilla.toml");
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                toml::from_str(&text).with_context(|| format!("reading {}", path.display()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(FileConfig::default()),
            Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_file_and_refuses_unknown_keys() {
        let dir = std::env::temp_dir().join(format!("stilla-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(FileConfig::load(&dir).unwrap().port.is_none());
        std::fs::write(
            dir.join("stilla.toml"),
            "port = 9000\ndisabled_plugins = [\"hello\"]\n",
        )
        .unwrap();
        let c = FileConfig::load(&dir).unwrap();
        assert_eq!(c.port, Some(9000));
        assert_eq!(c.disabled_plugins, ["hello"]);
        std::fs::write(dir.join("stilla.toml"), "prot = 9000\n").unwrap();
        assert!(FileConfig::load(&dir).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
