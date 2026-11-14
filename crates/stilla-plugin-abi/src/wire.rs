//! The JSON that crosses the boundary, as serde types both sides share.

use serde::{Deserialize, Serialize};

/// What a native plugin is and adds.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NativeManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    /// Mount providers: folders whose contents come from the plugin.
    #[serde(default)]
    pub mounts: Vec<MountInfo>,
    /// Ids of metadata providers (`meta.info`, `meta.search`, `meta.details`).
    #[serde(default)]
    pub metadata: Vec<String>,
    /// Ids of downloaders (`dl.info`, `dl.handles`, `dl.search`, `dl.resolve`).
    #[serde(default)]
    pub downloaders: Vec<String>,
}

/// A kind of mount, for "New mount…" and its settings.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MountInfo {
    /// `[a-z0-9-]+`, unique among mount providers.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// A `.mount` file to start from (TOML, `provider = "<id>"` added).
    #[serde(default)]
    pub example: String,
    /// What the folder holds, for the media UI: `music`, `videos`, `tv`, `movies`.
    #[serde(default)]
    pub media_kind: Option<String>,
}

/// `mount.list` input: the mount's settings and a path inside it (`""` is its top).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MountRequest {
    pub config: serde_json::Value,
    pub path: String,
}

/// One entry of a mounted folder.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct MountEntry {
    /// A file or folder name (no `/`).
    pub name: String,
    #[serde(default)]
    pub dir: bool,
    #[serde(default)]
    pub size: Option<u64>,
    /// Milliseconds since the Unix epoch.
    #[serde(default)]
    pub mtime: Option<i64>,
    #[serde(default)]
    pub mime: Option<String>,
    /// Title, duration, thumbnail URL, artist, published date…
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub extra: serde_json::Value,
}

/// `mount.open` output: how to get a mounted file's bytes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "via", rename_all = "snake_case")]
pub enum MountFile {
    /// The server fetches this URL and passes it on (with ranges).
    Proxy {
        url: String,
        #[serde(default)]
        mime: Option<String>,
        #[serde(default)]
        headers: Vec<(String, String)>,
    },
    /// Small content made by the plugin (base64 is not needed: text only).
    Text { text: String, mime: String },
}
