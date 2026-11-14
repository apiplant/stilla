//! Full-text search (doc 04): one Tantivy index per workspace under
//! `<data_dir>/index/<dir>/`. Rebuildable from the files at any time.
//!
//! Every document carries `ancestors` (each folder above it), so a folder
//! and everything under it is removed or scoped with one term.
//!
//! Queries: free text over name (boosted), path and contents, plus filters:
//! `type:pdf` (extension or MIME part), `kind:dir`, `in:/Work`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use stilla_core::{Error, Result, VfsPath};
use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, Occur, Query, TermQuery};
use tantivy::schema::{
    FAST, Field, INDEXED, IndexRecordOption, STORED, STRING, Schema, TEXT, TantivyDocument, Value,
};
use tantivy::snippet::SnippetGenerator;
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, Term, doc};

/// Largest amount of text indexed per file.
pub const MAX_BODY: usize = 1024 * 1024;
const WRITER_HEAP: usize = 32 * 1024 * 1024;
/// How long writes may sit uncommitted (doc 13 DoD: found "within seconds").
const COMMIT_EVERY: Duration = Duration::from_millis(700);

fn err(e: impl std::fmt::Display) -> Error {
    Error::Io(std::io::Error::other(format!("search index: {e}")))
}

#[derive(Clone, Copy)]
struct Fields {
    path: Field,
    ancestors: Field,
    name: Field,
    path_text: Field,
    body: Field,
    mime: Field,
    ext: Field,
    kind: Field,
    size: Field,
    mtime: Field,
}

fn schema() -> (Schema, Fields) {
    let mut b = Schema::builder();
    let f = Fields {
        path: b.add_text_field("path", STRING | STORED),
        ancestors: b.add_text_field("ancestors", STRING),
        name: b.add_text_field("name", TEXT | STORED),
        path_text: b.add_text_field("path_text", TEXT),
        body: b.add_text_field("body", TEXT | STORED),
        mime: b.add_text_field("mime", STRING | STORED),
        ext: b.add_text_field("ext", STRING),
        kind: b.add_text_field("kind", STRING | STORED),
        size: b.add_u64_field("size", STORED | FAST),
        mtime: b.add_i64_field("mtime", STORED | FAST | INDEXED),
    };
    (b.build(), f)
}

/// What is indexed for one file or folder.
#[derive(Debug, Clone)]
pub struct Entry {
    pub path: VfsPath,
    pub kind: stilla_core::FileKind,
    pub mime: String,
    pub size: u64,
    pub mtime: i64,
    /// Extracted text (at most [`MAX_BODY`]), for files that have any.
    pub body: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Hit {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub mime: String,
    pub size: u64,
    pub mtime: i64,
    pub score: f32,
    /// HTML: escaped text with `<b>` around matches. Empty when the match
    /// was in the name or path only.
    pub snippet: String,
}

struct Workspace {
    reader: IndexReader,
    writer: Mutex<IndexWriter>,
    fields: Fields,
    dirty_since: Mutex<Option<Instant>>,
}

/// Every workspace's index, opened on first use.
#[derive(Clone)]
pub struct Search {
    base: PathBuf,
    open: Arc<Mutex<HashMap<String, Arc<Workspace>>>>,
}

impl Search {
    /// `base` is `<data_dir>/index`.
    pub fn new(base: impl Into<PathBuf>) -> Search {
        Search {
            base: base.into(),
            open: Arc::default(),
        }
    }

    fn workspace(&self, dir: &str) -> Result<Arc<Workspace>> {
        let mut open = self.open.lock().map_err(err)?;
        if let Some(ws) = open.get(dir) {
            return Ok(ws.clone());
        }
        let path = self.base.join(dir);
        std::fs::create_dir_all(&path)?;
        let (schema, fields) = schema();
        let index = match Index::open_in_dir(&path) {
            Ok(index) if index.schema() == schema => index,
            // A different schema (an upgrade): start over, it is rebuildable.
            Ok(_) | Err(_) => {
                std::fs::remove_dir_all(&path)?;
                std::fs::create_dir_all(&path)?;
                Index::create_in_dir(&path, schema).map_err(err)?
            }
        };
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::OnCommitWithDelay)
            .try_into()
            .map_err(err)?;
        let writer = index.writer(WRITER_HEAP).map_err(err)?;
        let ws = Arc::new(Workspace {
            reader,
            writer: Mutex::new(writer),
            fields,
            dirty_since: Mutex::new(None),
        });
        open.insert(dir.to_string(), ws.clone());
        Ok(ws)
    }

    /// Forget an index (the workspace was renamed or deleted).
    pub fn close(&self, dir: &str) {
        if let Ok(mut open) = self.open.lock() {
            open.remove(dir);
        }
    }

    pub fn index_path(&self, dir: &str) -> PathBuf {
        self.base.join(dir)
    }

    /// Add or replace one entry. Not visible until [`Search::commit_due`].
    pub fn upsert(&self, dir: &str, entry: &Entry) -> Result<()> {
        let ws = self.workspace(dir)?;
        let f = ws.fields;
        let name = entry.path.name().to_string();
        let mut d = doc!(
            f.path => entry.path.as_str(),
            f.name => name.clone(),
            f.path_text => entry.path.as_str().replace('/', " "),
            f.mime => entry.mime.clone(),
            f.kind => match entry.kind { stilla_core::FileKind::Dir => "dir", stilla_core::FileKind::File => "file" },
            f.size => entry.size,
            f.mtime => entry.mtime,
        );
        if let Some(ext) = entry.path.extension() {
            d.add_text(f.ext, ext);
        }
        let mut parent = entry.path.parent();
        while let Some(p) = parent {
            d.add_text(f.ancestors, p.as_str());
            parent = p.parent();
        }
        if let Some(body) = &entry.body {
            let mut end = body.len().min(MAX_BODY);
            while !body.is_char_boundary(end) {
                end -= 1;
            }
            d.add_text(f.body, &body[..end]);
        }
        let writer = ws.writer.lock().map_err(err)?;
        writer.delete_term(Term::from_field_text(f.path, entry.path.as_str()));
        writer.add_document(d).map_err(err)?;
        drop(writer);
        mark_dirty(&ws);
        Ok(())
    }

    /// Remove `path` and everything under it.
    pub fn remove(&self, dir: &str, path: &VfsPath) -> Result<()> {
        let ws = self.workspace(dir)?;
        let f = ws.fields;
        let writer = ws.writer.lock().map_err(err)?;
        writer.delete_term(Term::from_field_text(f.path, path.as_str()));
        writer.delete_term(Term::from_field_text(f.ancestors, path.as_str()));
        drop(writer);
        mark_dirty(&ws);
        Ok(())
    }

    /// Commit a workspace's pending writes if they have waited long enough
    /// (or `force`). Blocking: call from a blocking task.
    pub fn commit_due(&self, dir: &str, force: bool) -> Result<bool> {
        let ws = self.workspace(dir)?;
        let mut dirty = ws.dirty_since.lock().map_err(err)?;
        match *dirty {
            Some(since) if force || since.elapsed() >= COMMIT_EVERY => {
                ws.writer.lock().map_err(err)?.commit().map_err(err)?;
                ws.reader.reload().map_err(err)?;
                *dirty = None;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Commit every open workspace that is due.
    pub fn commit_all_due(&self) {
        let dirs: Vec<String> = match self.open.lock() {
            Ok(open) => open.keys().cloned().collect(),
            Err(_) => return,
        };
        for dir in dirs {
            if let Err(e) = self.commit_due(&dir, false) {
                tracing::error!(dir, error = %e, "could not commit the search index");
            }
        }
    }

    /// Every indexed path with its mtime (for the scanner's comparison).
    pub fn indexed(&self, dir: &str) -> Result<HashMap<String, i64>> {
        let ws = self.workspace(dir)?;
        let searcher = ws.reader.searcher();
        let mut out = HashMap::new();
        for segment in searcher.segment_readers() {
            let store = segment.get_store_reader(64).map_err(err)?;
            let alive = segment.alive_bitset();
            for doc_id in 0..segment.max_doc() {
                if alive.is_some_and(|a| !a.is_alive(doc_id)) {
                    continue;
                }
                let d: TantivyDocument = store.get(doc_id).map_err(err)?;
                if let (Some(p), Some(m)) = (
                    d.get_first(ws.fields.path).and_then(|v| v.as_str()),
                    d.get_first(ws.fields.mtime).and_then(|v| v.as_i64()),
                ) {
                    out.insert(p.to_string(), m);
                }
            }
        }
        Ok(out)
    }

    /// Search one workspace.
    pub fn search(&self, dir: &str, q: &str, limit: usize) -> Result<Vec<Hit>> {
        let ws = self.workspace(dir)?;
        let f = ws.fields;
        let parsed = parse_query(q);
        let mut clauses: Vec<(Occur, Box<dyn Query>)> = Vec::new();

        // Every word must appear (in the name, path or contents; the name
        // counts most). The last word also matches as a prefix, so results
        // come while typing.
        let words = words(&parsed.text);
        let typing = !parsed.text.ends_with(' ');
        for (i, word) in words.iter().enumerate() {
            let prefix = typing && i + 1 == words.len();
            let mut any: Vec<(Occur, Box<dyn Query>)> = Vec::new();
            for (field, boost) in [(f.name, 4.0), (f.path_text, 1.5), (f.body, 1.0)] {
                let q: Box<dyn Query> = if prefix {
                    // The exact word too: it ranks a whole-word match higher,
                    // and snippets are made from exact terms.
                    Box::new(BooleanQuery::new(vec![
                        (Occur::Should, term_freq(field, word)),
                        (
                            Occur::Should,
                            Box::new(
                                tantivy::query::RegexQuery::from_pattern(
                                    &format!("{}.*", regex_escape(word)),
                                    field,
                                )
                                .map_err(err)?,
                            ),
                        ),
                    ]))
                } else {
                    term_freq(field, word)
                };
                any.push((
                    Occur::Should,
                    Box::new(tantivy::query::BoostQuery::new(q, boost)),
                ));
            }
            clauses.push((Occur::Must, Box::new(BooleanQuery::new(any))));
        }
        if let Some(t) = &parsed.kind {
            clauses.push((Occur::Must, term(f.kind, t)));
        }
        if let Some(t) = &parsed.ty {
            // An extension (`pdf`) or a MIME family/type (`image`, `text/markdown`).
            let t = t.to_ascii_lowercase();
            let any: Vec<(Occur, Box<dyn Query>)> = vec![
                (Occur::Should, term(f.ext, &t)),
                (Occur::Should, term(f.mime, &t)),
                (
                    Occur::Should,
                    Box::new(
                        tantivy::query::RegexQuery::from_pattern(
                            &format!("{}/.*", regex_escape(&t)),
                            f.mime,
                        )
                        .map_err(err)?,
                    ),
                ),
            ];
            clauses.push((Occur::Must, Box::new(BooleanQuery::new(any))));
        }
        if let Some(prefix) = &parsed.within {
            let prefix = VfsPath::parse(prefix)?;
            if !prefix.is_root() {
                clauses.push((Occur::Must, term(f.ancestors, prefix.as_str())));
            }
        }
        if clauses.is_empty() {
            return Ok(Vec::new());
        }
        let query = BooleanQuery::new(clauses);
        let searcher = ws.reader.searcher();
        let top = searcher
            .search(
                &query,
                &TopDocs::with_limit(limit.clamp(1, 200)).order_by_score(),
            )
            .map_err(err)?;
        let snippets = SnippetGenerator::create(&searcher, &query, f.body).ok();
        let mut hits = Vec::with_capacity(top.len());
        for (score, address) in top {
            let d: TantivyDocument = searcher.doc(address).map_err(err)?;
            let s = |field| {
                d.get_first(field)
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string()
            };
            let snippet = snippets
                .as_ref()
                .map(|g| g.snippet_from_doc(&d).to_html())
                .unwrap_or_default();
            hits.push(Hit {
                path: s(f.path),
                name: s(f.name),
                kind: s(f.kind),
                mime: s(f.mime),
                size: d.get_first(f.size).and_then(|v| v.as_u64()).unwrap_or(0),
                mtime: d.get_first(f.mtime).and_then(|v| v.as_i64()).unwrap_or(0),
                score,
                snippet,
            });
        }
        Ok(hits)
    }

    /// Delete a workspace's index from disk.
    pub fn destroy(&self, dir: &str) -> Result<()> {
        self.close(dir);
        let path = self.index_path(dir);
        if path.exists() {
            std::fs::remove_dir_all(path)?;
        }
        Ok(())
    }

    pub fn base(&self) -> &Path {
        &self.base
    }
}

fn mark_dirty(ws: &Workspace) {
    if let Ok(mut d) = ws.dirty_since.lock() {
        d.get_or_insert_with(Instant::now);
    }
}

fn term(field: Field, value: &str) -> Box<dyn Query> {
    Box::new(TermQuery::new(
        Term::from_field_text(field, value),
        IndexRecordOption::Basic,
    ))
}

fn regex_escape(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            if c.is_ascii_alphanumeric() {
                vec![c]
            } else {
                vec!['\\', c]
            }
        })
        .collect()
}

/// Words as the default tokenizer makes them: alphanumeric runs, lower case.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn term_freq(field: Field, value: &str) -> Box<dyn Query> {
    Box::new(TermQuery::new(
        Term::from_field_text(field, value),
        IndexRecordOption::WithFreqs,
    ))
}

/// `invoice type:pdf in:/Work kind:file`
#[derive(Debug, Default, PartialEq)]
pub struct ParsedQuery {
    pub text: String,
    pub ty: Option<String>,
    pub kind: Option<String>,
    pub within: Option<String>,
}

pub fn parse_query(q: &str) -> ParsedQuery {
    let mut out = ParsedQuery::default();
    let mut words = Vec::new();
    for word in q.split_whitespace() {
        match word.split_once(':') {
            Some(("type", v)) if !v.is_empty() => out.ty = Some(v.to_string()),
            Some(("kind" | "is", v)) if v == "dir" || v == "file" || v == "folder" => {
                out.kind = Some(if v == "folder" { "dir" } else { v }.to_string())
            }
            Some(("in", v)) if !v.is_empty() => out.within = Some(v.to_string()),
            _ => words.push(word),
        }
    }
    out.text = words.join(" ");
    if q.ends_with(' ') && !out.text.is_empty() {
        out.text.push(' ');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use stilla_core::FileKind;

    fn entry(path: &str, body: Option<&str>) -> Entry {
        Entry {
            path: VfsPath::parse(path).unwrap(),
            kind: FileKind::File,
            mime: stilla_mime(path),
            size: 1,
            mtime: 1,
            body: body.map(str::to_owned),
        }
    }

    fn stilla_mime(path: &str) -> String {
        if path.ends_with(".md") {
            "text/markdown"
        } else if path.ends_with(".pdf") {
            "application/pdf"
        } else {
            "text/plain"
        }
        .into()
    }

    #[test]
    fn query_language() {
        let q = parse_query("invoice type:pdf in:/Work kind:file 2026");
        assert_eq!(q.text, "invoice 2026");
        assert_eq!(q.ty.as_deref(), Some("pdf"));
        assert_eq!(q.within.as_deref(), Some("/Work"));
        assert_eq!(q.kind.as_deref(), Some("file"));
    }

    #[test]
    fn index_search_scope_and_remove() {
        let dir = tempfile::tempdir().unwrap();
        let s = Search::new(dir.path());
        s.upsert(
            "ws",
            &entry("/Work/notes.md", Some("The quarterly invoice is overdue")),
        )
        .unwrap();
        s.upsert("ws", &entry("/Work/invoice.pdf", None)).unwrap();
        s.upsert(
            "ws",
            &entry("/Home/recipe.txt", Some("tomato basil invoice-free")),
        )
        .unwrap();
        s.commit_due("ws", true).unwrap();

        let names = |q: &str| -> Vec<String> {
            let mut v: Vec<_> = s
                .search("ws", q, 10)
                .unwrap()
                .into_iter()
                .map(|h| h.name)
                .collect();
            v.sort();
            v
        };
        assert_eq!(names("invoice in:/Work"), ["invoice.pdf", "notes.md"]);
        assert_eq!(names("invoice type:pdf"), ["invoice.pdf"]);
        assert_eq!(names("quarter"), ["notes.md"], "the last word is a prefix");
        assert_eq!(names("type:text"), ["notes.md", "recipe.txt"]);
        let hit = &s.search("ws", "overdue", 10).unwrap()[0];
        assert!(hit.snippet.contains("<b>overdue</b>"), "{}", hit.snippet);

        s.remove("ws", &VfsPath::parse("/Work").unwrap()).unwrap();
        s.commit_due("ws", true).unwrap();
        assert!(names("invoice in:/Work").is_empty());
        assert_eq!(s.indexed("ws").unwrap().len(), 1);
    }
}
