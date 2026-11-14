//! Provider contract for streaming media galleries. IDs belong to a provider,
//! and playback URLs describe how clients can play an item without a VFS file.

use serde::Serialize;
use stilla_core::Result;

use crate::services::{BoxFut, ServiceCtx, ServiceInfo};

#[derive(Clone, Serialize)]
pub struct Category {
    pub id: &'static str,
    pub title: &'static str,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Video,
    Series,
}

#[derive(Clone, Serialize)]
pub struct Title {
    pub id: String,
    pub title: String,
    pub kind: Kind,
    pub summary: String,
    pub byline: String,
    pub artwork: Option<String>,
}

#[derive(Serialize)]
pub struct Page {
    pub items: Vec<Title>,
    pub next: Option<String>,
}

pub struct Browse {
    pub query: String,
    pub category: Option<String>,
    pub cursor: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Playback {
    /// An HTTPS media stream usable by the web and desktop players.
    Direct { url: String },
    /// A provider's browser player and its public watch page.
    Embed { url: String, page: String },
    /// A provider watch page to open in the browser.
    External { page: String },
}

#[derive(Clone, Serialize)]
pub struct Detail {
    pub title: Title,
    pub playback: Option<Playback>,
    pub seasons: Vec<Season>,
    pub source: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct Season {
    pub number: u32,
    pub title: String,
    pub episodes: Vec<Episode>,
}

#[derive(Clone, Serialize)]
pub struct Episode {
    pub number: u32,
    pub title: String,
    pub playback: Playback,
}

pub trait StreamingProvider: Send + Sync {
    fn info(&self) -> ServiceInfo;
    fn categories(&self) -> Vec<Category>;
    fn browse(&self, ctx: ServiceCtx, browse: Browse) -> BoxFut<'_, Result<Page>>;
    fn detail(&self, ctx: ServiceCtx, id: String) -> BoxFut<'_, Result<Detail>>;
}
