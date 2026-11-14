//! Markdown ⇄ ProseMirror JSON (doc 07).
//!
//! The node and mark names are TipTap's (StarterKit, task lists, tables,
//! inline images), plus two of Stilla's own for anything the editor has no
//! node for: `rawBlock` and `rawInline` keep the Markdown source verbatim
//! (frontmatter, footnotes, HTML, definition lists, …), so a file survives a
//! round trip through the editor unchanged where the editor cannot help.
//!
//! The writer has one canonical style (`-` bullets, `*` emphasis, `**`
//! strong, fenced code, `---` rules); Markdown already in that style
//! round-trips byte for byte, anything else is normalised to it once.

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use serde_json::{Map, Value, json};

fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_DEFINITION_LIST
        | Options::ENABLE_GFM
        | Options::ENABLE_MATH
}

/// A node under construction.
struct Open {
    node: Map<String, Value>,
    content: Vec<Value>,
}

impl Open {
    fn new(ty: &str, attrs: Option<Value>) -> Open {
        let mut node = Map::new();
        node.insert("type".into(), json!(ty));
        if let Some(a) = attrs {
            node.insert("attrs".into(), a);
        }
        Open {
            node,
            content: Vec::new(),
        }
    }

    fn finish(mut self) -> Value {
        if !self.content.is_empty() {
            self.node
                .insert("content".into(), Value::Array(self.content));
        }
        Value::Object(self.node)
    }
}

/// Parse Markdown into a ProseMirror `doc`.
pub fn to_prosemirror(md: &str) -> Value {
    let mut stack: Vec<Open> = vec![Open::new("doc", None)];
    let mut marks: Vec<Value> = Vec::new();
    // Inside a table head, cells are headers.
    let mut in_head = false;
    let mut events = Events {
        v: Parser::new_ext(md, options()).into_offset_iter().collect(),
        i: 0,
    };

    let push = |stack: &mut Vec<Open>, v: Value| stack.last_mut().expect("doc").content.push(v);
    fn close_implicit(stack: &mut Vec<Open>) {
        // A paragraph opened by `ensure_textblock` ends with its container.
        if let Some(mut p) =
            stack.pop_if(|o| o.node["type"] == "paragraph" && o.node.contains_key("implicit"))
        {
            p.node.remove("implicit");
            let v = p.finish();
            stack.last_mut().expect("parent").content.push(v);
        }
    }

    while let Some((event, range)) = events.next() {
        match event {
            // --- toggles: <details><summary>…</summary> … </details> ----
            Event::Start(Tag::HtmlBlock) if is_details_open(&md[range.clone()]) => {
                let source = md[range.clone()].to_string();
                // Skip to the end of this HTML block.
                while let Some((e, _)) = events.next() {
                    if matches!(e, Event::End(TagEnd::HtmlBlock)) {
                        break;
                    }
                }
                close_implicit(&mut stack);
                let summary = summary_of(&source);
                let open = source.trim_start().starts_with("<details open");
                let mut details = Open::new("details", open.then(|| json!({ "open": true })));
                let mut sum = Open::new("detailsSummary", None);
                if !summary.is_empty() {
                    sum.content.push(json!({ "type": "text", "text": summary }));
                }
                details.content.push(sum.finish());
                stack.push(details);
                stack.push(Open::new("detailsContent", None));
            }
            Event::Start(Tag::HtmlBlock)
                if md[range.clone()].trim() == "</details>"
                    && stack.iter().any(|o| o.node["type"] == "detailsContent") =>
            {
                while let Some((e, _)) = events.next() {
                    if matches!(e, Event::End(TagEnd::HtmlBlock)) {
                        break;
                    }
                }
                close_implicit(&mut stack);
                while stack
                    .last()
                    .map(|o| o.node["type"] != "detailsContent")
                    .unwrap_or(false)
                {
                    close_into_parent(&mut stack);
                }
                let content = stack.last_mut().expect("detailsContent");
                if content.content.is_empty() {
                    content.content.push(json!({ "type": "paragraph" }));
                }
                close_into_parent(&mut stack); // detailsContent
                close_into_parent(&mut stack); // details
            }

            // --- embeds and columns (our own raw HTML) ------------------
            Event::Start(Tag::HtmlBlock) if is_media_embed(&md[range.clone()]) => {
                let source = md[range.clone()].to_string();
                while let Some((e, _)) = events.next() {
                    if matches!(e, Event::End(TagEnd::HtmlBlock)) {
                        break;
                    }
                }
                close_implicit(&mut stack);
                if let Some(node) = media_node(&source) {
                    push(&mut stack, node);
                }
            }
            Event::Start(Tag::HtmlBlock)
                if has_column_marker(&md[range.clone()])
                    || (md[range.clone()].trim_start().starts_with("</div>")
                        && in_columns(&stack)) =>
            {
                let source = md[range.clone()].to_string();
                while let Some((e, _)) = events.next() {
                    if matches!(e, Event::End(TagEnd::HtmlBlock)) {
                        break;
                    }
                }
                for line in source.lines() {
                    let line = line.trim();
                    if line.starts_with("<div data-columns") {
                        close_implicit(&mut stack);
                        stack.push(Open::new("columns", None));
                    } else if line.starts_with("<div data-column") {
                        close_implicit(&mut stack);
                        stack.push(Open::new("column", None));
                    } else {
                        for _ in 0..line.matches("</div>").count() {
                            close_implicit(&mut stack);
                            let ty = stack
                                .last()
                                .and_then(|o| o.node["type"].as_str())
                                .unwrap_or_default()
                                .to_string();
                            if ty == "column" || ty == "columns" {
                                close_into_parent(&mut stack);
                            }
                        }
                    }
                }
            }

            // --- blocks kept verbatim -----------------------------------
            Event::Start(
                tag @ (Tag::MetadataBlock(_)
                | Tag::FootnoteDefinition(_)
                | Tag::HtmlBlock
                | Tag::DefinitionList),
            ) => {
                let depth_end = match tag {
                    Tag::MetadataBlock(k) => TagEnd::MetadataBlock(k),
                    Tag::FootnoteDefinition(_) => TagEnd::FootnoteDefinition,
                    Tag::HtmlBlock => TagEnd::HtmlBlock,
                    _ => TagEnd::DefinitionList,
                };
                let mut depth = 1;
                while let Some((e, _)) = events.next() {
                    match e {
                        Event::Start(t) if t.to_end() == depth_end => depth += 1,
                        Event::End(t) if t == depth_end => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                close_implicit(&mut stack);
                let source = md[range].trim_end_matches('\n').to_string();
                push(
                    &mut stack,
                    json!({ "type": "rawBlock", "attrs": { "source": source } }),
                );
            }

            Event::Start(Tag::Paragraph) => stack.push(Open::new("paragraph", None)),
            Event::Start(Tag::Heading { level, .. }) => {
                let n = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    HeadingLevel::H4 => 4,
                    HeadingLevel::H5 => 5,
                    HeadingLevel::H6 => 6,
                };
                stack.push(Open::new("heading", Some(json!({ "level": n }))));
            }
            Event::Start(Tag::BlockQuote(kind)) => {
                close_implicit(&mut stack);
                stack.push(match kind {
                    // GFM alerts are callouts (`> [!NOTE]`).
                    Some(k) => {
                        let k = format!("{k:?}").to_lowercase();
                        Open::new("callout", Some(json!({ "kind": k })))
                    }
                    None => Open::new("blockquote", None),
                });
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(l) if !l.is_empty() => Value::String(l.to_string()),
                    _ => Value::Null,
                };
                stack.push(Open::new("codeBlock", Some(json!({ "language": lang }))));
            }
            Event::Start(Tag::List(start)) => {
                close_implicit(&mut stack);
                // Whether it is a task list is known at its first item.
                let task = matches!(events.peek(0), Some(Event::Start(Tag::Item)))
                    && (matches!(events.peek(1), Some(Event::TaskListMarker(_)))
                        || matches!(events.peek(2), Some(Event::TaskListMarker(_))));
                stack.push(match (task, start) {
                    (true, _) => Open::new("taskList", None),
                    (false, Some(n)) => Open::new("orderedList", Some(json!({ "start": n }))),
                    (false, None) => Open::new("bulletList", None),
                });
            }
            Event::Start(Tag::Item) => {
                close_implicit(&mut stack);
                let task = stack
                    .last()
                    .map(|o| o.node["type"] == "taskList")
                    .unwrap_or(false);
                stack.push(if task {
                    Open::new("taskItem", Some(json!({ "checked": false })))
                } else {
                    Open::new("listItem", None)
                });
            }
            Event::TaskListMarker(checked) => {
                if let Some(item) = stack
                    .iter_mut()
                    .rev()
                    .find(|o| o.node["type"] == "taskItem")
                {
                    item.node
                        .insert("attrs".into(), json!({ "checked": checked }));
                }
            }
            Event::Start(Tag::Table(_)) => stack.push(Open::new("table", None)),
            Event::Start(Tag::TableHead) => {
                in_head = true;
                stack.push(Open::new("tableRow", None));
            }
            Event::Start(Tag::TableRow) => stack.push(Open::new("tableRow", None)),
            Event::Start(Tag::TableCell) => {
                stack.push(Open::new(
                    if in_head { "tableHeader" } else { "tableCell" },
                    None,
                ));
                let mut p = Open::new("paragraph", None);
                p.node.insert("implicit".into(), json!(true));
                stack.push(p);
            }

            // --- marks --------------------------------------------------
            Event::Start(Tag::Emphasis) => marks.push(json!({ "type": "italic" })),
            Event::Start(Tag::Strong) => marks.push(json!({ "type": "bold" })),
            Event::Start(Tag::Strikethrough) => marks.push(json!({ "type": "strike" })),
            Event::Start(Tag::Link {
                dest_url, title, ..
            }) => {
                // Mentions and dates are links with our own schemes, so the
                // Markdown stays ordinary links and any reader shows a link.
                if let Some(id) = dest_url.strip_prefix("mention:") {
                    marks.push(json!({ "type": "mention", "attrs": { "id": id } }));
                } else if let Some(date) = dest_url.strip_prefix("date:") {
                    marks.push(json!({ "type": "date", "attrs": { "date": date } }));
                } else {
                    let mut attrs = json!({ "href": dest_url.to_string() });
                    if !title.is_empty() {
                        attrs["title"] = json!(title.to_string());
                    }
                    marks.push(json!({ "type": "link", "attrs": attrs }));
                }
            }
            Event::End(
                TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link,
            ) => {
                marks.pop();
            }

            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => {
                // The alt text arrives as the image's children.
                let mut alt = String::new();
                while let Some((e, _)) = events.next() {
                    match e {
                        Event::End(TagEnd::Image) => break,
                        Event::Text(t) | Event::Code(t) => alt.push_str(&t),
                        _ => {}
                    }
                }
                ensure_textblock_implicit(&mut stack);
                let mut attrs = json!({ "src": dest_url.to_string(), "alt": alt });
                if !title.is_empty() {
                    attrs["title"] = json!(title.to_string());
                }
                let mut node = json!({ "type": "image", "attrs": attrs });
                if !marks.is_empty() {
                    node["marks"] = Value::Array(marks.clone());
                }
                push(&mut stack, node);
            }

            // --- inline -------------------------------------------------
            Event::Text(text) => {
                if stack
                    .last()
                    .map(|o| o.node["type"] == "codeBlock")
                    .unwrap_or(false)
                {
                    push(
                        &mut stack,
                        json!({ "type": "text", "text": text.to_string() }),
                    );
                } else {
                    ensure_textblock_implicit(&mut stack);
                    push(&mut stack, text_node(&text, &marks));
                }
            }
            Event::Code(text) => {
                ensure_textblock_implicit(&mut stack);
                let mut m = marks.clone();
                m.push(json!({ "type": "code" }));
                push(&mut stack, text_node(&text, &m));
            }
            Event::SoftBreak => {
                ensure_textblock_implicit(&mut stack);
                push(&mut stack, text_node(" ", &marks));
            }
            Event::HardBreak => {
                ensure_textblock_implicit(&mut stack);
                push(&mut stack, json!({ "type": "hardBreak" }));
            }
            Event::Rule => {
                close_implicit(&mut stack);
                push(&mut stack, json!({ "type": "horizontalRule" }));
            }
            Event::InlineHtml(html) if matches!(html.as_ref(), "<mark>" | "<u>") => {
                marks.push(json!({ "type": if html.as_ref() == "<mark>" { "highlight" } else { "underline" } }));
            }
            Event::InlineHtml(html) if matches!(html.as_ref(), "</mark>" | "</u>") => {
                let ty = if html.as_ref() == "</mark>" {
                    "highlight"
                } else {
                    "underline"
                };
                if let Some(i) = marks.iter().rposition(|m| m["type"] == ty) {
                    marks.remove(i);
                }
            }
            Event::InlineHtml(html) | Event::Html(html) => {
                ensure_textblock_implicit(&mut stack);
                push(
                    &mut stack,
                    json!({ "type": "rawInline", "attrs": { "source": html.to_string() } }),
                );
            }
            Event::FootnoteReference(label) => {
                ensure_textblock_implicit(&mut stack);
                push(
                    &mut stack,
                    json!({ "type": "rawInline", "attrs": { "source": format!("[^{label}]") } }),
                );
            }
            Event::InlineMath(m) => {
                ensure_textblock_implicit(&mut stack);
                let mut node = json!({ "type": "mathInline", "attrs": { "latex": m.to_string() } });
                if !marks.is_empty() {
                    node["marks"] = Value::Array(marks.clone());
                }
                push(&mut stack, node);
            }
            Event::DisplayMath(m) => {
                // Display math is a block of its own, even when the parser
                // wrapped it in a paragraph.
                if let Some(last) = stack.last()
                    && last.node["type"] == "paragraph"
                {
                    if last.content.is_empty() {
                        stack.pop();
                    } else {
                        close_into_parent(&mut stack);
                    }
                }
                push(
                    &mut stack,
                    json!({ "type": "mathBlock", "attrs": { "latex": m.trim().to_string() } }),
                );
            }

            // --- closing blocks ---------------------------------------------
            Event::End(TagEnd::TableHead) => {
                in_head = false;
                close_into_parent(&mut stack);
            }
            Event::End(TagEnd::TableCell) => {
                close_into_parent(&mut stack); // the implicit paragraph
                close_into_parent(&mut stack); // the cell
            }
            Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::BlockQuote(_)
                | TagEnd::CodeBlock
                | TagEnd::List(_)
                | TagEnd::Item
                | TagEnd::Table
                | TagEnd::TableRow,
            ) => {
                close_implicit(&mut stack);
                close_into_parent(&mut stack);
            }
            _ => {}
        }
    }
    while stack.len() > 1 {
        close_into_parent(&mut stack);
    }
    let mut doc = stack.pop().expect("doc").finish();
    normalize(&mut doc);
    doc
}

fn is_details_open(source: &str) -> bool {
    let t = source.trim();
    (t.starts_with("<details>") || t.starts_with("<details open")) && !t.contains("</details>")
}

/// `<video …>` and `<audio …>` blocks are embeds, not raw HTML.
fn is_media_embed(source: &str) -> bool {
    let t = source.trim_start();
    t.starts_with("<video") || t.starts_with("<audio")
}

fn media_node(source: &str) -> Option<Value> {
    let kind = if source.trim_start().starts_with("<video") {
        "video"
    } else {
        "audio"
    };
    let src = html_attr(source, "src")?;
    let mut attrs = json!({ "kind": kind, "src": src });
    if let Some(title) = html_attr(source, "title") {
        attrs["title"] = json!(title);
    }
    Some(json!({ "type": "embed", "attrs": attrs }))
}

fn has_column_marker(source: &str) -> bool {
    source.contains("<div data-columns") || source.contains("<div data-column")
}

fn in_columns(stack: &[Open]) -> bool {
    stack
        .iter()
        .any(|o| matches!(o.node["type"].as_str(), Some("columns" | "column")))
}

/// The value of `name="…"` in a fragment of HTML (undone entities).
fn html_attr(source: &str, name: &str) -> Option<String> {
    let bytes = source.as_bytes();
    let mut from = 0;
    while let Some(offset) = source[from..].find(name) {
        let at = from + offset;
        let before_ok = at == 0 || !bytes[at - 1].is_ascii_alphanumeric();
        let mut i = at + name.len();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if before_ok && i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let quote = match bytes.get(i) {
                Some(b'"') => Some('"'),
                Some(b'\'') => Some('\''),
                _ => None,
            };
            if quote.is_some() {
                i += 1;
            }
            let start = i;
            let end = match quote {
                Some(q) => source[i..].find(q).map(|e| i + e).unwrap_or(source.len()),
                None => source[i..]
                    .find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
                    .map(|e| i + e)
                    .unwrap_or(source.len()),
            };
            return Some(unescape_html(&source[start..end]));
        }
        from = at + name.len();
    }
    None
}

fn unescape_html(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The text of `<summary>…</summary>` (entities for `<`, `>`, `&` undone).
fn summary_of(source: &str) -> String {
    let Some(start) = source.find("<summary>") else {
        return String::new();
    };
    let rest = &source[start + "<summary>".len()..];
    let end = rest.find("</summary>").unwrap_or(rest.len());
    rest[..end]
        .trim()
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

struct Events<'a> {
    v: Vec<(Event<'a>, std::ops::Range<usize>)>,
    i: usize,
}

impl<'a> Events<'a> {
    fn next(&mut self) -> Option<(Event<'a>, std::ops::Range<usize>)> {
        let item = self.v.get(self.i).cloned();
        self.i += 1;
        item
    }

    fn peek(&self, k: usize) -> Option<&Event<'a>> {
        self.v.get(self.i + k).map(|(e, _)| e)
    }
}

fn ensure_textblock_implicit(stack: &mut Vec<Open>) {
    let ty = stack
        .last()
        .and_then(|o| o.node["type"].as_str().map(str::to_owned));
    if matches!(
        ty.as_deref(),
        Some("listItem" | "taskItem" | "blockquote" | "tableCell" | "tableHeader" | "doc")
    ) {
        let mut p = Open::new("paragraph", None);
        p.node.insert("implicit".into(), json!(true));
        stack.push(p);
    }
}

fn close_into_parent(stack: &mut Vec<Open>) {
    if stack.len() < 2 {
        return;
    }
    let mut open = stack.pop().expect("node");
    open.node.remove("implicit");
    let v = open.finish();
    stack.last_mut().expect("parent").content.push(v);
}

fn text_node(text: &str, marks: &[Value]) -> Value {
    let mut node = json!({ "type": "text", "text": text });
    if !marks.is_empty() {
        node["marks"] = Value::Array(marks.to_vec());
    }
    node
}

/// Merge adjacent text nodes with the same marks; give a code block's text
/// no trailing newline; drop empty text.
fn normalize(node: &mut Value) {
    let ty = node["type"].as_str().unwrap_or_default().to_string();
    let Some(content) = node.get_mut("content").and_then(Value::as_array_mut) else {
        return;
    };
    let mut merged: Vec<Value> = Vec::with_capacity(content.len());
    for mut child in content.drain(..) {
        normalize(&mut child);
        if let Some(embed) = as_embed(&child).or_else(|| as_media_paragraph(&child)) {
            merged.push(embed);
            continue;
        }
        if child["type"] == "text" {
            if child["text"].as_str().map(str::is_empty).unwrap_or(true) {
                continue;
            }
            if let Some(last) = merged.last_mut()
                && last["type"] == "text"
                && last.get("marks") == child.get("marks")
            {
                let joined = format!(
                    "{}{}",
                    last["text"].as_str().unwrap_or(""),
                    child["text"].as_str().unwrap_or("")
                );
                last["text"] = json!(joined);
                continue;
            }
        }
        merged.push(child);
    }
    if ty == "codeBlock"
        && let Some(last) = merged.last_mut()
        && let Some(t) = last["text"].as_str()
    {
        let trimmed = t.strip_suffix('\n').unwrap_or(t).to_string();
        last["text"] = json!(trimmed);
        if trimmed.is_empty() {
            merged.pop();
        }
    }
    *content = merged;
    if content.is_empty() {
        node.as_object_mut().expect("node").remove("content");
    }
}

/// A paragraph holding nothing but a link titled `stilla:…` is one of our
/// embeds (bookmark, attachment, Stilla-file preview). Keeping the Markdown
/// an ordinary link means every other reader still sees something useful.
fn as_embed(block: &Value) -> Option<Value> {
    if block["type"] != "paragraph" {
        return None;
    }
    let kids = children(block);
    if kids.len() != 1 || kids[0]["type"] != "text" {
        return None;
    }
    let text = kids[0]["text"].as_str()?;
    let link = kids[0]["marks"]
        .as_array()?
        .iter()
        .find(|m| m["type"] == "link")?;
    let href = link["attrs"]["href"].as_str()?;
    let title = link["attrs"]["title"].as_str()?;
    match title {
        "stilla:bookmark" => Some(json!({
            "type": "bookmark",
            "attrs": { "url": href, "title": text }
        })),
        "stilla:file" => Some(json!({
            "type": "fileAttachment",
            "attrs": { "src": href, "name": text }
        })),
        "stilla:embed" => Some(json!({
            "type": "stillaFile",
            "attrs": {
                "id": href.strip_prefix(crate::FILE_LINK).unwrap_or(href),
                "title": text
            }
        })),
        _ => None,
    }
}

/// `<video>`/`<audio>` are inline HTML to CommonMark (they are not block
/// tags), so a paragraph holding only those tags becomes the embed instead.
fn as_media_paragraph(block: &Value) -> Option<Value> {
    if block["type"] != "paragraph" {
        return None;
    }
    let kids = children(block);
    if kids.is_empty() || !kids.iter().all(|k| k["type"] == "rawInline") {
        return None;
    }
    let source: String = kids
        .iter()
        .filter_map(|k| attr(k, "source").and_then(Value::as_str))
        .collect();
    if !is_media_embed(&source) {
        return None;
    }
    media_node(&source)
}

// ============================================================================
// ProseMirror → Markdown
// ============================================================================

/// Write a ProseMirror `doc` as Markdown in Stilla's canonical style.
pub fn from_prosemirror(doc: &Value) -> String {
    let mut out = String::new();
    write_blocks(&mut out, children(doc), "", "");
    let trimmed = out.trim_end_matches('\n');
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("{trimmed}\n")
    }
}

fn children(node: &Value) -> &[Value] {
    node.get("content")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn attr<'a>(node: &'a Value, key: &str) -> Option<&'a Value> {
    node.get("attrs")
        .and_then(|a| a.get(key))
        .filter(|v| !v.is_null())
}

/// Blocks separated by blank lines. `first` prefixes the first line,
/// `rest` every other line (list markers, quote markers, indentation).
fn write_blocks(out: &mut String, blocks: &[Value], first: &str, rest: &str) {
    let mut prefix = first.to_string();
    // Markdown has no empty paragraphs: leave them out rather than write
    // blank lines that vanish on the next read anyway.
    let kept: Vec<&Value> = blocks
        .iter()
        .filter(|b| !(b["type"] == "paragraph" && children(b).is_empty()))
        .collect();
    let blocks: Vec<Value> = if kept.is_empty() && !blocks.is_empty() {
        Vec::new()
    } else {
        kept.into_iter().cloned().collect()
    };
    let blocks = blocks.as_slice();
    // Position in a run of adjacent lists of one family.
    let mut run = 0usize;
    for (i, block) in blocks.iter().enumerate() {
        if i > 0 {
            push_line(out, rest.trim_end(), "");
        }
        let same = i > 0
            && list_family(block).is_some()
            && list_family(&blocks[i - 1]) == list_family(block);
        run = if same { run + 1 } else { 0 };
        let mut text = String::new();
        if list_family(block).is_some() {
            write_list(&mut text, block, run % 2 == 1);
        } else {
            write_block(&mut text, block);
        }
        for (j, line) in text.trim_end_matches('\n').split('\n').enumerate() {
            let p = if i == 0 && j == 0 {
                prefix.as_str()
            } else {
                rest
            };
            push_line(out, p, line);
        }
        prefix = rest.to_string();
    }
}

fn push_line(out: &mut String, prefix: &str, line: &str) {
    if line.is_empty() {
        out.push_str(prefix.trim_end());
    } else {
        out.push_str(prefix);
        out.push_str(line);
    }
    out.push('\n');
}

fn list_family(node: &Value) -> Option<&'static str> {
    match node["type"].as_str() {
        Some("bulletList" | "taskList") => Some("bullet"),
        Some("orderedList") => Some("ordered"),
        _ => None,
    }
}

// A list right after a list of the same family would merge with it when
// read back; Markdown keeps them apart by a different marker (`*`, `)`).

fn write_block(out: &mut String, node: &Value) {
    match node["type"].as_str().unwrap_or_default() {
        "paragraph" => out.push_str(&inline(children(node), false)),
        "heading" => {
            let level = attr(node, "level")
                .and_then(Value::as_u64)
                .unwrap_or(1)
                .clamp(1, 6);
            out.push_str(&"#".repeat(level as usize));
            out.push(' ');
            out.push_str(&inline(children(node), false));
        }
        "blockquote" => write_blocks(out, children(node), "> ", "> "),
        "callout" => {
            let kind = attr(node, "kind")
                .and_then(Value::as_str)
                .unwrap_or("note")
                .to_uppercase();
            out.push_str(&format!("> [!{kind}]\n"));
            write_blocks(out, children(node), "> ", "> ");
        }
        "details" => {
            let kids = children(node);
            let summary = kids
                .iter()
                .find(|k| k["type"] == "detailsSummary")
                .map(plain_text_of)
                .unwrap_or_default()
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            let open = if attr(node, "open").and_then(Value::as_bool).unwrap_or(false) {
                " open"
            } else {
                ""
            };
            out.push_str(&format!(
                "<details{open}>\n<summary>{summary}</summary>\n\n"
            ));
            let body: Vec<Value> = kids
                .iter()
                .filter(|k| k["type"] == "detailsContent")
                .flat_map(|k| children(k).to_vec())
                .collect();
            let mut inner = String::new();
            write_blocks(&mut inner, &body, "", "");
            let inner = inner.trim_end_matches('\n');
            if !inner.is_empty() {
                out.push_str(inner);
                out.push_str("\n\n");
            }
            out.push_str("</details>");
        }
        "codeBlock" => {
            let code: String = children(node)
                .iter()
                .filter_map(|t| t["text"].as_str())
                .collect();
            let mut fence = "```".to_string();
            while code.contains(&fence) {
                fence.push('`');
            }
            let lang = attr(node, "language").and_then(Value::as_str).unwrap_or("");
            out.push_str(&format!("{fence}{lang}\n"));
            if !code.is_empty() {
                out.push_str(&code);
                out.push('\n');
            }
            out.push_str(&fence);
        }
        "horizontalRule" => out.push_str("---"),
        "bulletList" | "orderedList" | "taskList" => write_list(out, node, false),
        "table" => write_table(out, node),
        "rawBlock" => out.push_str(attr(node, "source").and_then(Value::as_str).unwrap_or("")),
        "image" => out.push_str(&inline(std::slice::from_ref(node), false)),
        "mathBlock" => {
            let latex = attr(node, "latex").and_then(Value::as_str).unwrap_or("");
            out.push_str("$$\n");
            if !latex.is_empty() {
                out.push_str(latex);
                out.push('\n');
            }
            out.push_str("$$");
        }
        "bookmark" => {
            let url = attr(node, "url").and_then(Value::as_str).unwrap_or("");
            let title = attr(node, "title").and_then(Value::as_str).unwrap_or(url);
            out.push_str(&format!(
                "[{}]({} \"stilla:bookmark\")",
                escape(title, false, false),
                link_dest(url)
            ));
        }
        "fileAttachment" => {
            let src = attr(node, "src").and_then(Value::as_str).unwrap_or("");
            let name = attr(node, "name").and_then(Value::as_str).unwrap_or(src);
            out.push_str(&format!(
                "[{}]({} \"stilla:file\")",
                escape(name, false, false),
                link_dest(src)
            ));
        }
        "stillaFile" => {
            let id = attr(node, "id").and_then(Value::as_str).unwrap_or("");
            let title = attr(node, "title")
                .and_then(Value::as_str)
                .unwrap_or("A Stilla file");
            out.push_str(&format!(
                "[{}]({}{id} \"stilla:embed\")",
                escape(title, false, false),
                crate::FILE_LINK
            ));
        }
        "embed" => {
            let kind = attr(node, "kind").and_then(Value::as_str).unwrap_or("file");
            let src = attr(node, "src").and_then(Value::as_str).unwrap_or("");
            let title = attr(node, "title").and_then(Value::as_str);
            out.push_str(&format!("<{kind} src=\"{}\"", html_escape(src)));
            if let Some(t) = title {
                out.push_str(&format!(" title=\"{}\"", html_escape(t)));
            }
            if kind == "video" || kind == "audio" {
                out.push_str(" controls");
            }
            out.push_str(&format!("></{kind}>"));
        }
        "columns" => write_columns(out, node),
        "column" => write_blocks(out, children(node), "", ""),
        // Anything unknown: its text, so nothing is lost silently.
        _ => out.push_str(&plain_text_of(node)),
    }
}

fn write_list(out: &mut String, list: &Value, alt: bool) {
    let (bullet, delim) = if alt { ("* ", ")") } else { ("- ", ".") };
    let ty = list["type"].as_str().unwrap_or_default();
    let start = attr(list, "start").and_then(Value::as_u64).unwrap_or(1);
    let items = children(list);
    // Tight unless an item holds more than one paragraph-like block.
    let loose = items.iter().any(|item| {
        children(item)
            .iter()
            .filter(|b| {
                !matches!(
                    b["type"].as_str(),
                    Some("bulletList" | "orderedList" | "taskList")
                )
            })
            .count()
            > 1
    });
    for (i, item) in items.iter().enumerate() {
        if i > 0 && loose {
            out.push('\n');
        }
        let marker = match ty {
            "orderedList" => format!("{}{delim} ", start + i as u64),
            "taskList" => {
                let checked = attr(item, "checked")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                format!("{bullet}[{}] ", if checked { "x" } else { " " })
            }
            _ => bullet.to_string(),
        };
        let indent = " ".repeat(if ty == "taskList" { 2 } else { marker.len() });
        let mut text = String::new();
        if loose {
            write_blocks(&mut text, children(item), &marker, &indent);
        } else {
            // Tight: nested lists directly under the item's text.
            for (j, block) in children(item).iter().enumerate() {
                let mut b = String::new();
                write_block(&mut b, block);
                for (k, line) in b.trim_end_matches('\n').split('\n').enumerate() {
                    let p = if j == 0 && k == 0 {
                        marker.as_str()
                    } else {
                        indent.as_str()
                    };
                    push_line(&mut text, p, line);
                }
            }
            if children(item).is_empty() {
                push_line(&mut text, marker.trim_end(), "");
            }
        }
        out.push_str(&text);
    }
    while out.ends_with('\n') {
        out.pop();
    }
}

fn write_table(out: &mut String, table: &Value) {
    let rows = children(table);
    let cell_text = |cell: &Value| -> String {
        let blocks = children(cell);
        let text: Vec<String> = blocks.iter().map(|b| inline(children(b), true)).collect();
        text.join(" ")
    };
    let mut lines: Vec<Vec<String>> = rows
        .iter()
        .map(|r| children(r).iter().map(cell_text).collect())
        .collect();
    if lines.is_empty() {
        return;
    }
    let width = lines.iter().map(Vec::len).max().unwrap_or(0).max(1);
    for line in &mut lines {
        line.resize(width, String::new());
    }
    let row = |cells: &[String]| format!("| {} |", cells.join(" | "));
    out.push_str(&row(&lines[0]));
    out.push('\n');
    out.push_str(&row(&vec!["---".to_string(); width]));
    for line in &lines[1..] {
        out.push('\n');
        out.push_str(&row(line));
    }
}

fn write_columns(out: &mut String, node: &Value) {
    out.push_str("<div data-columns>");
    for column in children(node) {
        out.push_str("\n<div data-column>");
        let mut inner = String::new();
        write_blocks(&mut inner, children(column), "", "");
        let inner = inner.trim_end_matches('\n');
        if !inner.is_empty() {
            out.push_str("\n\n");
            out.push_str(inner);
            out.push_str("\n\n</div>");
        } else {
            out.push_str("\n</div>");
        }
    }
    out.push_str("\n</div>");
}

fn link_dest(href: &str) -> String {
    if href.contains(' ') || href.contains(')') || href.contains('"') {
        format!("<{}>", href.replace('<', "%3C").replace('>', "%3E"))
    } else {
        href.to_string()
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const MARK_ORDER: [&str; 9] = [
    "link",
    "mention",
    "date",
    "bold",
    "italic",
    "underline",
    "strike",
    "highlight",
    "code",
];

fn mark_key(m: &Value) -> String {
    m.to_string()
}

/// Inline content as Markdown.
fn inline(nodes: &[Value], in_table: bool) -> String {
    let mut out = String::new();
    let mut open: Vec<Value> = Vec::new();
    let close_all = |out: &mut String, open: &mut Vec<Value>, keep: usize| {
        while open.len() > keep {
            let m = open.pop().expect("mark");
            out.push_str(&closing(&m));
        }
    };
    for (idx, node) in nodes.iter().enumerate() {
        let mut marks: Vec<Value> = node
            .get("marks")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        marks.sort_by_key(|m| MARK_ORDER.iter().position(|o| *o == m["type"]).unwrap_or(9));
        // Keep the longest common prefix of open marks.
        let common = open
            .iter()
            .zip(&marks)
            .take_while(|(a, b)| mark_key(a) == mark_key(b))
            .count();
        close_all(&mut out, &mut open, common);

        let is_code = marks.iter().any(|m| m["type"] == "code");
        let (text, lead, trail) = match node["type"].as_str() {
            Some("text") => {
                let t = node["text"].as_str().unwrap_or("");
                if is_code {
                    (t.to_string(), String::new(), String::new())
                } else {
                    // Whitespace cannot sit just inside a delimiter.
                    let core = t.trim_matches(' ');
                    let lead = &t[..t.len() - t.trim_start_matches(' ').len()];
                    let trail = &t[t.trim_end_matches(' ').len()..];
                    let at_line_start = idx == 0 && out.is_empty();
                    (
                        escape(core, at_line_start && lead.is_empty(), in_table),
                        lead.to_string(),
                        trail.to_string(),
                    )
                }
            }
            Some("hardBreak") => ("\\\n".to_string(), String::new(), String::new()),
            Some("image") => {
                let src = attr(node, "src").and_then(Value::as_str).unwrap_or("");
                let alt = attr(node, "alt").and_then(Value::as_str).unwrap_or("");
                let title = attr(node, "title").and_then(Value::as_str);
                let t = match title {
                    Some(t) => format!(
                        "![{}]({} \"{}\")",
                        escape(alt, false, in_table),
                        src,
                        t.replace('"', "\\\"")
                    ),
                    None => format!("![{}]({})", escape(alt, false, in_table), src),
                };
                (t, String::new(), String::new())
            }
            Some("rawInline") => (
                attr(node, "source")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                String::new(),
                String::new(),
            ),
            Some("mathInline") => (
                format!(
                    "${}$",
                    attr(node, "latex").and_then(Value::as_str).unwrap_or("")
                ),
                String::new(),
                String::new(),
            ),
            _ => (
                escape(&plain_text_of(node), false, in_table),
                String::new(),
                String::new(),
            ),
        };
        if !lead.is_empty() {
            close_all(&mut out, &mut open, 0);
            out.push_str(&lead);
        }
        for m in &marks[open.len()..] {
            if is_code && m["type"] == "code" {
                let fence = if text.contains('`') { "`` " } else { "`" };
                out.push_str(fence);
            } else {
                out.push_str(&opening(m));
            }
            open.push(m.clone());
        }
        if is_code {
            out.push_str(&text);
            // Code closes with the node: its text is literal.
            let fence = if text.contains('`') { " ``" } else { "`" };
            if let Some(pos) = open.iter().position(|m| m["type"] == "code") {
                while open.len() > pos + 1 {
                    let m = open.pop().expect("mark");
                    out.push_str(&closing(&m));
                }
                open.pop();
                out.push_str(fence);
            }
        } else {
            out.push_str(&text);
        }
        if !trail.is_empty() {
            close_all(&mut out, &mut open, 0);
            out.push_str(&trail);
        }
    }
    close_all(&mut out, &mut open, 0);
    out
}

fn opening(m: &Value) -> String {
    match m["type"].as_str().unwrap_or_default() {
        "bold" => "**".into(),
        "italic" => "*".into(),
        "strike" => "~~".into(),
        "underline" => "<u>".into(),
        "highlight" => "<mark>".into(),
        "link" | "mention" | "date" => "[".into(),
        _ => String::new(),
    }
}

fn closing(m: &Value) -> String {
    match m["type"].as_str().unwrap_or_default() {
        "bold" => "**".into(),
        "italic" => "*".into(),
        "strike" => "~~".into(),
        "underline" => "</u>".into(),
        "highlight" => "</mark>".into(),
        "mention" => {
            let id = m["attrs"]["id"].as_str().unwrap_or("");
            format!("](mention:{})", link_dest(id))
        }
        "date" => {
            let date = m["attrs"]["date"].as_str().unwrap_or("");
            format!("](date:{})", link_dest(date))
        }
        "link" => {
            let href = m["attrs"]["href"].as_str().unwrap_or("");
            let href = if href.contains(' ') || href.contains(')') {
                format!("<{href}>")
            } else {
                href.to_string()
            };
            match m["attrs"]["title"].as_str() {
                Some(t) if !t.is_empty() => format!("]({href} \"{}\")", t.replace('"', "\\\"")),
                _ => format!("]({href})"),
            }
        }
        _ => String::new(),
    }
}

/// Escape what Markdown would read as syntax.
fn escape(text: &str, line_start: bool, in_table: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '*' | '_' | '[' | ']' | '`' | '<')
            || (in_table && c == '|')
            || (c == '~' && text.contains("~~"))
        {
            out.push('\\');
        }
        out.push(c);
    }
    if line_start {
        let needs = out.starts_with('#')
            || out.starts_with('>')
            || out.starts_with("- ")
            || out.starts_with("+ ")
            || out == "-"
            || out.starts_with("---")
            || out.starts_with("===")
            || {
                let digits = out.chars().take_while(char::is_ascii_digit).count();
                digits > 0
                    && (out[digits..].starts_with(". ")
                        || out[digits..].starts_with(") ")
                        || &out[digits..] == ".")
            };
        if needs {
            if let Some(d) = out.find(|c: char| !c.is_ascii_digit()).filter(|&i| i > 0) {
                out.insert(d, '\\');
            } else {
                out.insert(0, '\\');
            }
        }
    }
    out
}

/// The text of any node, blocks separated by newlines.
pub fn plain_text_of(node: &Value) -> String {
    match node["type"].as_str() {
        Some("text") => node["text"].as_str().unwrap_or("").to_string(),
        Some("hardBreak") => "\n".to_string(),
        Some("image") => attr(node, "alt")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        Some("rawBlock" | "rawInline") => attr(node, "source")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        Some("mathInline" | "mathBlock") => attr(node, "latex")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        Some("bookmark" | "stillaFile") => attr(node, "title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        Some("fileAttachment") => attr(node, "name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        Some("embed") => attr(node, "title")
            .and_then(Value::as_str)
            .or_else(|| attr(node, "src").and_then(Value::as_str))
            .unwrap_or("")
            .to_string(),
        _ => {
            let inline_container = children(node).iter().all(|c| {
                matches!(
                    c["type"].as_str(),
                    Some("text" | "hardBreak" | "image" | "rawInline")
                )
            });
            let parts: Vec<String> = children(node).iter().map(plain_text_of).collect();
            parts.join(if inline_container { "" } else { "\n" })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(md: &str) -> String {
        from_prosemirror(&to_prosemirror(md))
    }

    #[test]
    fn mentions_and_dates_are_links() {
        let id = "0b7c2f0e-3a4d-4e5f-8a9b-0c1d2e3f4a5b";
        let md = format!("Ping [Ada](mention:{id}) on [today](date:2026-11-15).\n");
        assert_eq!(round(&md), md);
        let doc = to_prosemirror(&md);
        let mention = doc["content"][0]["content"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| {
                n["marks"]
                    .as_array()
                    .is_some_and(|m| m.iter().any(|m| m["type"] == "mention"))
            })
            .unwrap();
        assert_eq!(mention["marks"][0]["attrs"]["id"], id);
    }

    #[test]
    fn math_round_trips() {
        for md in ["Inline $x^2 + y^2$ here.\n", "$$\nE = mc^2\n$$\n"] {
            assert_eq!(round(md), md);
        }
        let doc = to_prosemirror("$$\nE = mc^2\n$$\n");
        assert_eq!(doc["content"][0]["type"], "mathBlock");
    }

    #[test]
    fn embeds_are_marked_links() {
        let id = "0b7c2f0e-3a4d-4e5f-8a9b-0c1d2e3f4a5b";
        let cases = [
            (
                "[Example](https://example.com \"stilla:bookmark\")\n",
                "bookmark",
            ),
            (
                "[notes.pdf](attachments/notes.pdf \"stilla:file\")\n",
                "fileAttachment",
            ),
            (
                &format!("[Spec](stilla://f/{id} \"stilla:embed\")\n"),
                "stillaFile",
            ),
        ];
        for (md, kind) in cases {
            assert_eq!(round(md), md);
            assert_eq!(to_prosemirror(md)["content"][0]["type"], kind);
        }
    }

    #[test]
    fn video_and_audio_are_html_blocks() {
        for md in [
            "<video src=\"clips/a.mp4\" controls></video>\n",
            "<audio src=\"clips/a.mp3\" title=\"Intro\" controls></audio>\n",
        ] {
            assert_eq!(round(md), md);
        }
        let doc = to_prosemirror("<video src=\"clips/a.mp4\" controls></video>\n");
        assert_eq!(doc["content"][0]["attrs"]["kind"], "video");
    }

    #[test]
    fn columns_round_trip() {
        let md = "<div data-columns>\n<div data-column>\n\nLeft **bold**\n\n</div>\n<div data-column>\n\n- right\n\n</div>\n</div>\n";
        assert_eq!(round(md), md);
        let doc = to_prosemirror(md);
        assert_eq!(doc["content"][0]["type"], "columns");
        assert_eq!(doc["content"][0]["content"].as_array().unwrap().len(), 2);
    }
}
