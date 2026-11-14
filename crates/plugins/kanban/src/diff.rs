//! What changed on a board between two versions (doc 16): cards added,
//! removed, archived, moved between columns, and which fields changed.

use stilla_plugin_api::{Change, Differ};

use crate::model::{Board, Card};

pub struct BoardDiffer;

fn short(s: &str) -> String {
    let s = s.trim().replace('\n', " ");
    if s.chars().count() > 60 {
        format!("{}…", s.chars().take(59).collect::<String>())
    } else {
        s
    }
}

fn list(v: &[String]) -> String {
    if v.is_empty() {
        "none".into()
    } else {
        v.join(", ")
    }
}

fn opt(v: &Option<String>) -> String {
    v.clone().unwrap_or_else(|| "none".into())
}

fn fields(a: &Card, b: &Card) -> Vec<String> {
    let mut d = Vec::new();
    if a.title != b.title {
        d.push(format!("title: {} → {}", short(&a.title), short(&b.title)));
    }
    if a.description != b.description {
        d.push("description edited".into());
    }
    if a.assignees != b.assignees {
        d.push(format!(
            "assignees: {} → {}",
            list(&a.assignees),
            list(&b.assignees)
        ));
    }
    if a.labels != b.labels {
        d.push(format!("labels: {} → {}", list(&a.labels), list(&b.labels)));
    }
    if a.priority != b.priority {
        d.push(format!(
            "priority: {} → {}",
            opt(&a.priority),
            opt(&b.priority)
        ));
    }
    if a.due != b.due {
        d.push(format!("due: {} → {}", opt(&a.due), opt(&b.due)));
    }
    if a.checklist != b.checklist {
        let done = |c: &Card| c.checklist.iter().filter(|x| x.done).count();
        d.push(format!(
            "checklist: {}/{} → {}/{}",
            done(a),
            a.checklist.len(),
            done(b),
            b.checklist.len()
        ));
    }
    if a.links != b.links {
        d.push(format!("links: {} → {}", a.links.len(), b.links.len()));
    }
    if b.comments.len() > a.comments.len() {
        let n = b.comments.len() - a.comments.len();
        d.push(format!("{n} new comment{}", if n == 1 { "" } else { "s" }));
    }
    d
}

pub fn diff(old: &Board, new: &Board) -> Vec<Change> {
    let mut out = Vec::new();
    let change = |op, key: &str, title: &str, details| Change {
        op,
        key: key.into(),
        title: short(title),
        details,
    };
    for c in &new.columns {
        match old.columns.iter().find(|x| x.id == c.id) {
            None => out.push(change("added", &c.name, "column", vec![])),
            Some(o) if o.name != c.name => out.push(change(
                "changed",
                &c.name,
                "column",
                vec![format!("renamed from {}", o.name)],
            )),
            Some(o) if o.wip != c.wip => out.push(change(
                "changed",
                &c.name,
                "column",
                vec![format!(
                    "WIP limit: {} → {}",
                    o.wip.map_or("none".into(), |w| w.to_string()),
                    c.wip.map_or("none".into(), |w| w.to_string())
                )],
            )),
            _ => {}
        }
    }
    for c in &old.columns {
        if !new.columns.iter().any(|x| x.id == c.id) {
            out.push(change("removed", &c.name, "column", vec![]));
        }
    }
    let find = |b: &Board, id: &str| -> Option<(Card, bool)> {
        b.cards
            .iter()
            .find(|c| c.id == id)
            .map(|c| (c.clone(), false))
            .or_else(|| {
                b.archive
                    .iter()
                    .find(|c| c.id == id)
                    .map(|c| (c.clone(), true))
            })
    };
    let mut ids: Vec<&str> = new
        .cards
        .iter()
        .chain(&new.archive)
        .map(|c| c.id.as_str())
        .collect();
    for c in old.cards.iter().chain(&old.archive) {
        if !ids.contains(&c.id.as_str()) {
            ids.push(&c.id);
        }
    }
    let num = |id: &str| {
        id.rsplit('-')
            .next()
            .and_then(|n| n.parse::<u64>().ok())
            .unwrap_or(0)
    };
    ids.sort_by_key(|id| num(id));
    for id in ids {
        match (find(old, id), find(new, id)) {
            (None, Some((c, _))) => out.push(change(
                "added",
                id,
                &c.title,
                vec![format!("in {}", new.column_name(&c.column))],
            )),
            (Some((c, _)), None) => out.push(change("removed", id, &c.title, vec![])),
            (Some((a, a_arch)), Some((b, b_arch))) => {
                let mut details = fields(&a, &b);
                if a_arch != b_arch {
                    details.insert(
                        0,
                        if b_arch {
                            "archived".into()
                        } else {
                            "restored".into()
                        },
                    );
                }
                if a.column != b.column {
                    out.push(change(
                        "moved",
                        id,
                        &b.title,
                        [
                            vec![format!(
                                "{} → {}",
                                old.column_name(&a.column),
                                new.column_name(&b.column)
                            )],
                            details,
                        ]
                        .concat(),
                    ));
                } else if !details.is_empty() {
                    out.push(change("changed", id, &b.title, details));
                }
            }
            (None, None) => {}
        }
    }
    out
}

impl Differ for BoardDiffer {
    fn matches(&self, name: &str) -> bool {
        let n = name.to_ascii_lowercase();
        n.ends_with(".kanban") || n.ends_with(".kanban/board.yaml")
    }
    fn diff(&self, old: &[u8], new: &[u8]) -> Option<Vec<Change>> {
        Some(diff(&Board::parse(old).ok()?, &Board::parse(new).ok()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Op;

    #[test]
    fn says_what_happened() {
        let mut a = Board::new("B", "S");
        let op = |j: &str| serde_json::from_str::<Op>(j).unwrap();
        a.apply(op(r#"{"op":"create_card","title":"One"}"#), None)
            .unwrap();
        a.apply(op(r#"{"op":"create_card","title":"Two"}"#), None)
            .unwrap();
        let mut b = a.clone();
        b.apply(op(r#"{"op":"move_card","id":"S-1","column":"done"}"#), None)
            .unwrap();
        b.apply(
            op(r#"{"op":"update_card","id":"S-2","priority":"high"}"#),
            None,
        )
        .unwrap();
        b.apply(op(r#"{"op":"create_card","title":"Three"}"#), None)
            .unwrap();
        let d = diff(&a, &b);
        let ops: Vec<_> = d.iter().map(|c| (c.op, c.key.as_str())).collect();
        assert_eq!(
            ops,
            [("moved", "S-1"), ("changed", "S-2"), ("added", "S-3")]
        );
        assert_eq!(d[0].details, ["Backlog → Done"]);
        assert_eq!(d[1].details, ["priority: none → high"]);
    }
}
