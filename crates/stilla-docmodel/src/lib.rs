//! Stilla's document model (doc 07).
//!
//! A document is ProseMirror JSON (TipTap's node names). It is stored as a
//! plain file — `.md` (Markdown) or `.sdoc` (JSON with an id and a title) —
//! and edited live as a Yjs document laid out the way `y-prosemirror` lays
//! it out, so the server can load a file into a collaboration room and save
//! the room back to the file without a browser involved:
//!
//! ```text
//!   .md  ⇄ markdown ⇄ ProseMirror JSON ⇄ yjs (y-prosemirror) ⇄ editors
//!   .sdoc ⇄ sdoc    ⇄ ProseMirror JSON
//! ```

pub mod markdown;
pub mod ydoc;

use serde_json::{Value, json};

/// The Yjs XML fragment the editor binds to (TipTap Collaboration's
/// `field`).
pub const FRAGMENT: &str = "default";

/// Which document format a file is, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Markdown,
    Sdoc,
}

impl Format {
    pub fn of(name: &str) -> Option<Format> {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".sdoc") {
            Some(Format::Sdoc)
        } else if lower.ends_with(".md") || lower.ends_with(".markdown") {
            Some(Format::Markdown)
        } else {
            None
        }
    }
}

/// An empty document (TipTap needs at least one block).
pub fn empty_doc() -> Value {
    json!({ "type": "doc", "content": [{ "type": "paragraph" }] })
}

/// File bytes → ProseMirror `doc`.
pub fn parse(format: Format, bytes: &[u8]) -> Value {
    let text = String::from_utf8_lossy(bytes);
    let doc = match format {
        Format::Markdown => markdown::to_prosemirror(&text),
        // `{ stilla, content: doc }`, or a bare ProseMirror doc (what a
        // hand-written or exported file often is).
        Format::Sdoc => serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| match v.get("content") {
                Some(c) if c["type"] == "doc" => Some(c.clone()),
                Some(Value::Array(_)) if v["type"] == "doc" => Some(v),
                _ => None,
            })
            .unwrap_or_else(empty_doc),
    };
    if doc
        .get("content")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty)
    {
        return empty_doc();
    }
    let mut doc = doc;
    ensure_trailing_paragraph(&mut doc);
    doc
}

/// End the document with a paragraph, as the editor's trailing-node rule
/// wants it: loaded that way, no editor has to change the shared document
/// just by opening it (which raced with whoever was already typing).
pub fn ensure_trailing_paragraph(doc: &mut Value) {
    let Some(blocks) = doc.get_mut("content").and_then(Value::as_array_mut) else {
        return;
    };
    if blocks.last().is_none_or(|b| b["type"] != "paragraph") {
        blocks.push(json!({ "type": "paragraph" }));
    }
}

/// ProseMirror `doc` → file bytes. For `.sdoc`, `previous` (the file as it
/// was) keeps its id and properties.
pub fn serialize(format: Format, doc: &Value, previous: Option<&[u8]>) -> Vec<u8> {
    match format {
        Format::Markdown => markdown::from_prosemirror(doc).into_bytes(),
        Format::Sdoc => {
            let mut file = previous
                .and_then(|b| serde_json::from_slice::<Value>(b).ok())
                .filter(Value::is_object)
                .unwrap_or_else(|| json!({}));
            file["stilla"] = json!("doc/1");
            if file.get("id").and_then(Value::as_str).is_none() {
                file["id"] = json!(uuid::Uuid::new_v4().to_string());
            }
            file["title"] = json!(title(doc));
            file["content"] = doc.clone();
            let mut bytes = serde_json::to_vec_pretty(&file).unwrap_or_default();
            bytes.push(b'\n');
            bytes
        }
    }
}

/// A new `.sdoc` file.
pub fn new_sdoc(title_text: &str) -> Vec<u8> {
    let doc = json!({
        "type": "doc",
        "content": [
            { "type": "heading", "attrs": { "level": 1 }, "content": [{ "type": "text", "text": title_text }] },
            { "type": "paragraph" }
        ]
    });
    serialize(Format::Sdoc, &doc, None)
}

/// The first heading's text (or the first line).
pub fn title(doc: &Value) -> String {
    let blocks = doc.get("content").and_then(Value::as_array);
    let first = blocks
        .and_then(|b| b.iter().find(|n| n["type"] == "heading"))
        .or_else(|| blocks.and_then(|b| b.first()));
    first
        .map(markdown::plain_text_of)
        .unwrap_or_default()
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

/// The searchable text of a document.
pub fn plain_text(doc: &Value) -> String {
    markdown::plain_text_of(doc)
}

/// Prefix of a link to a file by its stable id (doc 07: links survive
/// renames).
pub const FILE_LINK: &str = "stilla://f/";

/// Every file a document links to, by id.
pub fn file_links(doc: &Value) -> Vec<uuid::Uuid> {
    let mut out = Vec::new();
    collect_links(doc, &mut out);
    out.sort();
    out.dedup();
    out
}

fn collect_links(node: &Value, out: &mut Vec<uuid::Uuid>) {
    let hrefs = node
        .get("marks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|m| m["type"] == "link")
        .filter_map(|m| m["attrs"]["href"].as_str())
        .chain(node["attrs"]["src"].as_str());
    for href in hrefs {
        if let Some(id) = href.strip_prefix(FILE_LINK).and_then(|rest| {
            uuid::Uuid::parse_str(rest.split(['?', '#']).next().unwrap_or("")).ok()
        }) {
            out.push(id);
        }
    }
    // A preview of another Stilla file holds its id as an attribute.
    if node["type"] == "stillaFile"
        && let Some(id) = node["attrs"]["id"]
            .as_str()
            .and_then(|s| uuid::Uuid::parse_str(s).ok())
    {
        out.push(id);
    }
    for child in node
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        collect_links(child, out);
    }
}

#[cfg(test)]
mod bare_sdoc {
    use super::*;

    #[test]
    fn a_bare_prosemirror_doc_is_read() {
        let doc = parse(
            Format::Sdoc,
            br#"{"type":"doc","version":1,"content":[{"type":"heading","attrs":{"level":1},"content":[{"type":"text","text":"Spec"}]}]}"#,
        );
        assert_eq!(doc["content"][0]["content"][0]["text"], "Spec");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sdoc_keeps_its_id_and_takes_its_title() {
        let first = new_sdoc("Spec");
        let file: Value = serde_json::from_slice(&first).unwrap();
        let id = file["id"].as_str().unwrap().to_string();
        assert_eq!(file["title"], "Spec");
        let mut doc = parse(Format::Sdoc, &first);
        doc["content"][0]["content"][0]["text"] = json!("Spec v2");
        let again: Value =
            serde_json::from_slice(&serialize(Format::Sdoc, &doc, Some(&first))).unwrap();
        assert_eq!(again["id"], id);
        assert_eq!(again["title"], "Spec v2");
        assert_eq!(plain_text(&doc), "Spec v2\n");
        // Ends with a paragraph, so editors have nothing to add on opening.
        let code = parse(Format::Markdown, b"```\nx\n```\n");
        assert_eq!(
            code["content"].as_array().unwrap().last().unwrap()["type"],
            "paragraph"
        );
    }

    #[test]
    fn finds_file_links() {
        let id = uuid::Uuid::new_v4();
        let doc = markdown::to_prosemirror(&format!(
            "See [the plan](stilla://f/{id}) and [web](https://x.y)."
        ));
        assert_eq!(file_links(&doc), [id]);
    }
}
