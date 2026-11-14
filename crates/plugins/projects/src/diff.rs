//! What changed in a project between two versions (doc 16): requirements
//! and use cases by fully-qualified code, products and actors. Comparing a
//! pinned baseline with now uses this.

use std::collections::BTreeMap;

use stilla_plugin_api::{Change, Differ};

use crate::model::{Project, Requirement, UseCase, all_reqs};

pub struct ProjectDiffer;

fn short(s: &str) -> String {
    let s = s.trim().replace('\n', " ");
    if s.chars().count() > 60 {
        format!("{}…", s.chars().take(59).collect::<String>())
    } else {
        s
    }
}

fn req_fields(a: &Requirement, b: &Requirement) -> Vec<String> {
    let mut d = Vec::new();
    let mut pair = |name: &str, x: &str, y: &str| {
        if x != y {
            d.push(format!("{name}: {} → {}", short(x), short(y)));
        }
    };
    pair("title", &a.title, &b.title);
    pair("type", &a.kind, &b.kind);
    pair("priority", &a.priority, &b.priority);
    pair("status", &a.status, &b.status);
    pair("source", &a.source, &b.source);
    if a.description != b.description {
        d.push("description edited".into());
    }
    if a.rationale != b.rationale {
        d.push("rationale edited".into());
    }
    if a.acceptance != b.acceptance {
        d.push(format!(
            "acceptance criteria: {} → {}",
            a.acceptance.len(),
            b.acceptance.len()
        ));
    }
    if a.issues != b.issues {
        d.push(format!(
            "issues: {} → {}",
            a.issues.join(", "),
            b.issues.join(", ")
        ));
    }
    if a.tags != b.tags {
        d.push(format!(
            "tags: {} → {}",
            a.tags.join(", "),
            b.tags.join(", ")
        ));
    }
    d
}

fn uc_fields(a: &UseCase, b: &UseCase) -> Vec<String> {
    let mut d = Vec::new();
    if a.title != b.title {
        d.push(format!("title: {} → {}", short(&a.title), short(&b.title)));
    }
    if a.goal != b.goal {
        d.push("goal edited".into());
    }
    if a.actors != b.actors {
        d.push(format!(
            "actors: {} → {}",
            a.actors.join(", "),
            b.actors.join(", ")
        ));
    }
    if a.flow != b.flow {
        d.push(format!(
            "main flow: {} → {} steps",
            a.flow.len(),
            b.flow.len()
        ));
    }
    if a.alternative_flows != b.alternative_flows || a.extensions != b.extensions {
        d.push("alternative flows or extensions edited".into());
    }
    if a.preconditions != b.preconditions || a.postconditions != b.postconditions {
        d.push("conditions edited".into());
    }
    if a.requirements != b.requirements {
        d.push(format!(
            "covers: {} → {}",
            a.requirements.join(", "),
            b.requirements.join(", ")
        ));
    }
    if a.includes != b.includes || a.extends != b.extends {
        d.push("include/extend edited".into());
    }
    d
}

fn index(
    p: &Project,
) -> (
    BTreeMap<String, Requirement>,
    BTreeMap<String, UseCase>,
    BTreeMap<String, String>,
) {
    let mut reqs = BTreeMap::new();
    let mut ucs = BTreeMap::new();
    let mut products = BTreeMap::new();
    for (path, prod) in p.products() {
        products.insert(path.clone(), prod.name.clone());
        for (_, r) in all_reqs(prod) {
            let mut flat = r.clone();
            flat.children.clear();
            reqs.insert(format!("{path}.{}", r.code), flat);
        }
        for u in &prod.use_cases {
            ucs.insert(format!("{path}.{}", u.code), u.clone());
        }
    }
    (reqs, ucs, products)
}

pub fn diff(old: &Project, new: &Project) -> Vec<Change> {
    let (r0, u0, p0) = index(old);
    let (r1, u1, p1) = index(new);
    let mut out = Vec::new();
    let mut c = |op, key: &str, title: &str, details: Vec<String>| {
        out.push(Change {
            op,
            key: key.into(),
            title: short(title),
            details,
        })
    };
    for (k, name) in &p1 {
        match p0.get(k) {
            None => c("added", k, &format!("product {name}"), vec![]),
            Some(n) if n != name => c(
                "changed",
                k,
                &format!("product {name}"),
                vec![format!("renamed from {n}")],
            ),
            _ => {}
        }
    }
    for (k, name) in &p0 {
        if !p1.contains_key(k) {
            c("removed", k, &format!("product {name}"), vec![]);
        }
    }
    for (k, r) in &r1 {
        match r0.get(k) {
            None => c(
                "added",
                k,
                &r.title,
                vec![format!("{} · {} · {}", r.kind, r.priority, r.status)],
            ),
            Some(o) => {
                let d = req_fields(o, r);
                if !d.is_empty() {
                    c("changed", k, &r.title, d);
                }
            }
        }
    }
    for (k, r) in &r0 {
        if !r1.contains_key(k) {
            c("removed", k, &r.title, vec![]);
        }
    }
    for (k, u) in &u1 {
        match u0.get(k) {
            None => c("added", k, &u.title, vec![]),
            Some(o) => {
                let d = uc_fields(o, u);
                if !d.is_empty() {
                    c("changed", k, &u.title, d);
                }
            }
        }
    }
    for (k, u) in &u0 {
        if !u1.contains_key(k) {
            c("removed", k, &u.title, vec![]);
        }
    }
    out
}

impl Differ for ProjectDiffer {
    fn matches(&self, name: &str) -> bool {
        name.to_ascii_lowercase().ends_with(".sproj")
    }
    fn diff(&self, old: &[u8], new: &[u8]) -> Option<Vec<Change>> {
        Some(diff(&Project::parse(old).ok()?, &Project::parse(new).ok()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baseline_against_now() {
        let a = Project::parse(crate::export::EXAMPLE.as_bytes()).unwrap();
        let mut b = a.clone();
        let op = |j: &str| serde_json::from_str::<crate::model::Op>(j).unwrap();
        b.apply(op(
            r#"{"op":"update_requirement","product":"SHELF.WEB","code":"R2","status":"approved"}"#,
        ))
        .unwrap();
        b.apply(op(
            r#"{"op":"add_requirement","product":"SHELF.WEB","parent":"R1","title":"Filters"}"#,
        ))
        .unwrap();
        b.apply(op(
            r#"{"op":"delete_use_case","product":"SHELF.WEB","code":"UC3"}"#,
        ))
        .unwrap();
        let d = diff(&a, &b);
        let got: Vec<_> = d.iter().map(|c| (c.op, c.key.as_str())).collect();
        assert_eq!(
            got,
            [
                ("added", "SHELF.WEB.R1F1"),
                ("changed", "SHELF.WEB.R2"),
                ("removed", "SHELF.WEB.UC3")
            ]
        );
        assert_eq!(d[1].details, ["status: review → approved"]);
    }
}
