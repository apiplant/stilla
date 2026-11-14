//! What changed in a document between two versions (doc 16: a structural
//! block diff): blocks added, removed and edited, located by the heading
//! they sit under.

use stilla_docmodel::Format;
use stilla_plugin_api::{Change, Differ};

pub struct DocDiffer;

/// A document's blocks: Markdown split at blank lines, a fenced block kept
/// whole.
pub fn blocks(markdown: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut fence: Option<&str> = None;
    for line in markdown.lines() {
        let t = line.trim_start();
        match fence {
            Some(f) => {
                cur.push_str(line);
                cur.push('\n');
                if t.starts_with(f) {
                    fence = None;
                }
                continue;
            }
            None if t.starts_with("```") || t.starts_with("~~~") || t.starts_with("$$") => {
                fence = Some(&t[..if t.starts_with("$$") { 2 } else { 3 }]);
                if t.len() > 2
                    && t.starts_with("$$")
                    && t.trim_end().ends_with("$$")
                    && t.trim_end().len() > 2
                {
                    fence = None;
                }
            }
            None => {}
        }
        if line.trim().is_empty() && fence.is_none() {
            if !cur.trim().is_empty() {
                out.push(cur.trim_end().to_string());
            }
            cur.clear();
            continue;
        }
        // A heading is its own block even without a blank line after it.
        if t.starts_with('#') && !cur.trim().is_empty() && fence.is_none() {
            out.push(cur.trim_end().to_string());
            cur.clear();
        }
        cur.push_str(line);
        cur.push('\n');
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim_end().to_string());
    }
    out
}

fn summary(block: &str) -> String {
    let first = block.lines().next().unwrap_or("").trim();
    let s = first.trim_start_matches(['#', '>', '-', '*', ' ']).trim();
    let s = if s.starts_with("```") {
        format!("code block {}", s.trim_start_matches('`'))
    } else {
        s.to_string()
    };
    if s.chars().count() > 70 {
        format!("{}…", s.chars().take(69).collect::<String>())
    } else {
        s
    }
}

fn heading(block: &str) -> Option<String> {
    let first = block.lines().next()?;
    first
        .starts_with('#')
        .then(|| first.trim_start_matches('#').trim().to_string())
}

/// Longest common subsequence of blocks, as (op, old index, new index).
fn lcs(a: &[String], b: &[String]) -> Vec<(char, usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let mut t = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i][j] = if a[i] == b[j] {
                t[i + 1][j + 1] + 1
            } else {
                t[i + 1][j].max(t[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            out.push(('=', i, j));
            i += 1;
            j += 1;
        } else if j < m && (i == n || t[i][j + 1] >= t[i + 1][j]) {
            out.push(('+', i, j));
            j += 1;
        } else {
            out.push(('-', i, j));
            i += 1;
        }
    }
    out
}

pub fn diff(old: &str, new: &str) -> Option<Vec<Change>> {
    let (a, b) = (blocks(old), blocks(new));
    if a.len() * b.len() > 4_000_000 {
        return None;
    }
    let script = lcs(&a, &b);
    let mut out: Vec<Change> = Vec::new();
    let mut section = String::from("Start");
    let mut k = 0;
    while k < script.len() {
        let (op, i, j) = script[k];
        match op {
            '=' => {
                if let Some(h) = heading(&b[j]) {
                    section = h;
                }
                k += 1;
            }
            _ => {
                // A run of removals and additions: pair them up as edits.
                let start = k;
                while k < script.len() && script[k].0 != '=' {
                    k += 1;
                }
                let run = &script[start..k];
                let dels: Vec<usize> = run.iter().filter(|s| s.0 == '-').map(|s| s.1).collect();
                let adds: Vec<usize> = run.iter().filter(|s| s.0 == '+').map(|s| s.2).collect();
                let paired = dels.len().min(adds.len());
                for p in 0..paired {
                    let (o, n) = (&a[dels[p]], &b[adds[p]]);
                    out.push(Change {
                        op: "changed",
                        key: section.clone(),
                        title: summary(n),
                        details: vec![format!("was: {}", summary(o))],
                    });
                    if let Some(h) = heading(n) {
                        section = h;
                    }
                }
                for &d in &dels[paired..] {
                    out.push(Change {
                        op: "removed",
                        key: section.clone(),
                        title: summary(&a[d]),
                        details: vec![],
                    });
                }
                for &n in &adds[paired..] {
                    out.push(Change {
                        op: "added",
                        key: section.clone(),
                        title: summary(&b[n]),
                        details: vec![],
                    });
                    if let Some(h) = heading(&b[n]) {
                        section = h;
                    }
                }
                let _ = (i, j);
            }
        }
    }
    Some(out)
}

impl Differ for DocDiffer {
    fn matches(&self, name: &str) -> bool {
        Format::of(name).is_some()
    }
    fn diff(&self, old: &[u8], new: &[u8]) -> Option<Vec<Change>> {
        // `.sdoc` compares as the Markdown it reads as.
        let text = |bytes: &[u8]| -> String {
            if bytes.first() == Some(&b'{') {
                let doc = stilla_docmodel::parse(Format::Sdoc, bytes);
                stilla_docmodel::markdown::from_prosemirror(&doc)
            } else {
                String::from_utf8_lossy(bytes).into_owned()
            }
        };
        diff(&text(old), &text(new))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_added_removed_edited() {
        let a =
            "# Plan\n\nIntro.\n\n## Risks\n\nNone yet.\n\n```rust\nfn a() {}\n\nfn b() {}\n```\n";
        let b = "# Plan\n\nIntro, revised.\n\n## Risks\n\n```rust\nfn a() {}\n\nfn b() {}\n```\n\nNew paragraph.\n";
        let d = diff(a, b).unwrap();
        let got: Vec<_> = d
            .iter()
            .map(|c| (c.op, c.key.as_str(), c.title.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("changed", "Plan", "Intro, revised."),
                ("removed", "Risks", "None yet."),
                ("added", "Risks", "New paragraph.")
            ]
        );
        assert_eq!(
            blocks(a).len(),
            5,
            "the fenced block with a blank line stays whole"
        );
    }
}
