//! What plugins teach indexing about their formats (doc 04: `Indexer`): the
//! searchable text of a file and the files it links to.

/// The output of an extractor.
#[derive(Debug, Clone, Default)]
pub struct Extracted {
    pub text: String,
    /// Files linked to, by their stable id (`stilla://f/<id>`).
    pub links: Vec<uuid::Uuid>,
}

pub trait Extractor: Send + Sync {
    /// Whether this extractor reads files with this name and type.
    fn matches(&self, name: &str, mime: &str) -> bool;
    /// Extract from the file's bytes. `None` falls back to plain text.
    fn extract(&self, name: &str, bytes: &[u8]) -> Option<Extracted>;
}
