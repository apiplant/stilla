//! ProseMirror JSON ⇄ Yjs, laid out as `y-prosemirror` lays it out, so the
//! server and the editors read and write the same structure:
//!
//! - a node is an `XmlElement` named after its type, its non-null attrs as
//!   attributes (any JSON value);
//! - a run of text nodes is one `XmlText` whose chunks carry their marks as
//!   formatting attributes `{ markType: markAttrs }`.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use yrs::types::Attrs;
use yrs::types::text::YChange;
use yrs::types::xml::{XmlElementPrelim, XmlFragment, XmlOut, XmlTextPrelim};
use yrs::{Any, Doc, GetString, Out, ReadTxn, Text, Transact, TransactionMut, Xml, XmlFragmentRef};

use crate::FRAGMENT;

fn to_any(v: &Value) -> Any {
    serde_json::from_value(v.clone()).unwrap_or(Any::Null)
}

fn to_value(a: &Any) -> Value {
    let v = serde_json::to_value(a).unwrap_or(Value::Null);
    integral(v)
}

/// Yjs numbers are doubles: `2.0` back as `2`.
fn integral(v: Value) -> Value {
    match v {
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 9e15 => json!(f as i64),
            _ => Value::Number(n),
        },
        Value::Array(a) => Value::Array(a.into_iter().map(integral).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, integral(v))).collect()),
        other => other,
    }
}

/// A Yjs document that counts text positions in UTF-16 units, as Yjs in
/// the browser does (yrs counts bytes by default: a document with an `—` in
/// it would disagree with every editor about where things are).
pub fn new_doc() -> Doc {
    Doc::with_options(yrs::Options {
        offset_kind: yrs::OffsetKind::Utf16,
        ..Default::default()
    })
}

/// Replace the document's content with `doc`, in one transaction.
pub fn write(ydoc: &Doc, doc: &Value) {
    let fragment = ydoc.get_or_insert_xml_fragment(FRAGMENT);
    let mut txn = ydoc.transact_mut();
    let len = fragment.len(&txn);
    if len > 0 {
        fragment.remove_range(&mut txn, 0, len);
    }
    write_children(&mut txn, &fragment, doc);
}

fn children(node: &Value) -> &[Value] {
    node.get("content")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn write_children<P: XmlFragment>(txn: &mut TransactionMut, parent: &P, node: &Value) {
    let mut index = parent.len(txn);
    let kids = children(node);
    let mut i = 0;
    while i < kids.len() {
        if kids[i]["type"] == "text" {
            let text = parent.insert(txn, index, XmlTextPrelim::new(""));
            let mut at = 0u32;
            while i < kids.len() && kids[i]["type"] == "text" {
                let s = kids[i]["text"].as_str().unwrap_or("");
                let attrs = marks_to_attrs(&kids[i]);
                text.insert_with_attributes(txn, at, s, attrs);
                at += s.encode_utf16().count() as u32;
                i += 1;
            }
        } else {
            let el = parent.insert(
                txn,
                index,
                XmlElementPrelim::empty(kids[i]["type"].as_str().unwrap_or("paragraph")),
            );
            if let Some(attrs) = kids[i].get("attrs").and_then(Value::as_object) {
                for (k, v) in attrs {
                    if !v.is_null() {
                        el.insert_attribute(txn, k.as_str(), to_any(v));
                    }
                }
            }
            // Marks on a non-text inline node (an image inside a link) are
            // y-prosemirror's `marks` attribute.
            if let Some(marks) = kids[i]
                .get("marks")
                .filter(|m| m.as_array().is_some_and(|a| !a.is_empty()))
            {
                el.insert_attribute(txn, "marks", to_any(marks));
            }
            write_children(txn, &el, &kids[i]);
            i += 1;
        }
        index += 1;
    }
}

fn marks_to_attrs(text: &Value) -> Attrs {
    let mut attrs: Attrs = HashMap::new();
    for m in text
        .get("marks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name: Arc<str> = m["type"].as_str().unwrap_or("").into();
        let value = m
            .get("attrs")
            .filter(|a| a.is_object())
            .cloned()
            .unwrap_or_else(|| json!({}));
        attrs.insert(name, to_any(&value));
    }
    attrs
}

/// The document's content as a ProseMirror `doc`.
pub fn read(ydoc: &Doc) -> Value {
    let fragment = ydoc.get_or_insert_xml_fragment(FRAGMENT);
    let txn = ydoc.transact();
    let content = read_children(&txn, &fragment);
    let mut doc = json!({ "type": "doc" });
    if !content.is_empty() {
        doc["content"] = Value::Array(content);
    }
    doc
}

fn read_children<T: ReadTxn, P: XmlFragment>(txn: &T, parent: &P) -> Vec<Value> {
    let mut out = Vec::new();
    for child in parent.children(txn) {
        match child {
            XmlOut::Element(el) => {
                let mut node = Map::new();
                node.insert("type".into(), json!(el.tag().to_string()));
                let mut attrs = Map::new();
                let mut marks = None;
                for (k, v) in el.attributes(txn) {
                    let value = match v {
                        Out::Any(a) => to_value(&a),
                        other => json!(other.to_string(txn)),
                    };
                    if k == "marks" {
                        marks = Some(value);
                    } else {
                        attrs.insert(k.to_string(), value);
                    }
                }
                if !attrs.is_empty() {
                    node.insert("attrs".into(), Value::Object(attrs));
                }
                if let Some(m) = marks {
                    node.insert("marks".into(), m);
                }
                let content = read_children(txn, &el);
                if !content.is_empty() {
                    node.insert("content".into(), Value::Array(content));
                }
                out.push(Value::Object(node));
            }
            XmlOut::Text(text) => {
                for chunk in text.diff(txn, YChange::identity) {
                    let s = match chunk.insert {
                        Out::Any(Any::String(s)) => s.to_string(),
                        other => other.to_string(txn),
                    };
                    if s.is_empty() {
                        continue;
                    }
                    let mut node = json!({ "type": "text", "text": s });
                    if let Some(attrs) = chunk.attributes {
                        let mut marks: Vec<Value> = attrs
                            .iter()
                            .map(|(name, value)| {
                                let a = to_value(value);
                                if a.as_object().is_some_and(|o| !o.is_empty()) {
                                    json!({ "type": name.to_string(), "attrs": a })
                                } else {
                                    json!({ "type": name.to_string() })
                                }
                            })
                            .collect();
                        marks.sort_by(|a, b| a["type"].as_str().cmp(&b["type"].as_str()));
                        if !marks.is_empty() {
                            node["marks"] = Value::Array(marks);
                        }
                    }
                    out.push(node);
                }
            }
            XmlOut::Fragment(f) => out.extend(read_children(txn, &f)),
        }
    }
    out
}

/// Plain text documents (`.txt`): one `Y.Text` named `text`, as
/// `y-codemirror.next` binds it.
pub const TEXT: &str = "text";

pub fn write_text(ydoc: &Doc, content: &str) {
    let text = ydoc.get_or_insert_text(TEXT);
    let mut txn = ydoc.transact_mut();
    let len = text.len(&txn);
    if len > 0 {
        text.remove_range(&mut txn, 0, len);
    }
    text.insert(&mut txn, 0, content);
}

pub fn read_text(ydoc: &Doc) -> String {
    let text = ydoc.get_or_insert_text(TEXT);
    let txn = ydoc.transact();
    text.get_string(&txn)
}

/// For tests and tools: the fragment, to inspect.
pub fn fragment(ydoc: &Doc) -> XmlFragmentRef {
    ydoc.get_or_insert_xml_fragment(FRAGMENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prosemirror_survives_yjs() {
        let doc = crate::markdown::to_prosemirror(
            "# Title\n\nSome **bold *both*** and [a link](https://x.y \"T\") and `code`.\n\n- [x] done\n- [ ] todo\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n\n```rust\nfn x() {}\n```\n",
        );
        let y = new_doc();
        write(&y, &doc);
        let back = read(&y);
        assert_eq!(
            crate::markdown::from_prosemirror(&back),
            crate::markdown::from_prosemirror(&doc)
        );
        // Writing again replaces, not appends.
        write(&y, &doc);
        assert_eq!(
            read(&y)["content"].as_array().unwrap().len(),
            doc["content"].as_array().unwrap().len()
        );
    }

    #[test]
    fn non_ascii_text() {
        let doc = crate::markdown::to_prosemirror(
            "# Weekly sync — 14 Nov\n\nCafé **naïve** 日本語 😀 done\n",
        );
        let y = new_doc();
        write(&y, &doc);
        assert_eq!(
            crate::markdown::from_prosemirror(&read(&y)),
            crate::markdown::from_prosemirror(&doc)
        );
    }

    #[test]
    fn text_documents() {
        let y = new_doc();
        write_text(&y, "hello\nworld");
        assert_eq!(read_text(&y), "hello\nworld");
        write_text(&y, "again");
        assert_eq!(read_text(&y), "again");
    }
}
