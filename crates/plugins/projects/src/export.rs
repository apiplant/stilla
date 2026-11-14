//! Exports (doc 09): an SRS document (IEEE 830-ish) in Markdown or HTML,
//! and a CSV of every requirement. Plus the ShelfApp example.

use crate::model::{Product, Project, Requirement, UseCase, all_reqs};

fn product_title(path: &str, p: &Product) -> String {
    format!("{} ({path})", p.name)
}

fn req_line(path: &str, r: &Requirement) -> String {
    format!(
        "**{path}.{}** {} — _{} · {} · {}_",
        r.code, r.title, r.kind, r.priority, r.status
    )
}

fn uc_md(project: &Project, path: &str, u: &UseCase, out: &mut String) {
    let actors = project.actors_for(path);
    let actor = |id: &str| {
        actors
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| {
                if id == "system" {
                    "System".into()
                } else {
                    id.into()
                }
            })
    };
    out.push_str(&format!("#### {path}.{} {}\n\n", u.code, u.title));
    if !u.actors.is_empty() {
        let names: Vec<_> = u.actors.iter().map(|a| actor(a)).collect();
        out.push_str(&format!("- **Actors:** {}\n", names.join(", ")));
    }
    if !u.goal.is_empty() {
        out.push_str(&format!("- **Goal:** {}\n", u.goal));
    }
    if !u.requirements.is_empty() {
        out.push_str(&format!("- **Covers:** {}\n", u.requirements.join(", ")));
    }
    for (label, list) in [
        ("Preconditions", &u.preconditions),
        ("Postconditions", &u.postconditions),
    ] {
        if !list.is_empty() {
            out.push_str(&format!("- **{label}:** {}\n", list.join("; ")));
        }
    }
    if !u.flow.is_empty() {
        out.push_str("\n**Main success scenario**\n\n");
        for (i, s) in u.flow.iter().enumerate() {
            out.push_str(&format!("{}. {}: {}\n", i + 1, actor(&s.actor), s.action));
        }
    }
    for (label, list) in [
        ("Alternative flows", &u.alternative_flows),
        ("Extensions", &u.extensions),
    ] {
        if list.is_empty() {
            continue;
        }
        out.push_str(&format!("\n**{label}**\n\n"));
        for b in list {
            out.push_str(&format!(
                "- **{}** at step {}: {}\n",
                b.id, b.at_step, b.condition
            ));
            for (i, s) in b.steps.iter().enumerate() {
                out.push_str(&format!("  {}. {}: {}\n", i + 1, actor(&s.actor), s.action));
            }
            if let Some(r) = b.rejoin {
                out.push_str(&format!("  - rejoins at step {r}\n"));
            }
        }
    }
    out.push('\n');
}

pub fn markdown(project: &Project) -> String {
    let root = &project.product;
    let mut out = format!("# Software Requirements Specification — {}\n\n", root.name);
    out.push_str("## 1. Introduction\n\n");
    if !root.description.is_empty() {
        out.push_str(&format!("{}\n\n", root.description));
    }
    out.push_str("Requirement types: functional (F), quality (Q), performance (P), constraint (C). Priorities: mandatory, desirable, optional.\n\n");
    // Section 1 is the introduction.
    for (n, (path, p)) in (2..).zip(project.products()) {
        out.push_str(&format!("## {n}. {}\n\n", product_title(&path, p)));
        if !p.description.is_empty() && path != root.key {
            out.push_str(&format!("{}\n\n", p.description));
        }
        if !p.actors.is_empty() {
            out.push_str("### Actors\n\n");
            for a in &p.actors {
                out.push_str(&format!("- **{}** ({})", a.name, a.kind));
                if let Some(per) = &a.persona {
                    out.push_str(&format!(" — {per}"));
                }
                out.push('\n');
            }
            out.push('\n');
        }
        let reqs = all_reqs(p);
        if !reqs.is_empty() {
            out.push_str("### Requirements\n\n");
            for (depth, r) in reqs {
                out.push_str(&"  ".repeat(depth));
                out.push_str(&format!("- {}\n", req_line(&path, r)));
                let pad = "  ".repeat(depth + 1);
                if !r.description.is_empty() {
                    for l in r.description.trim().lines() {
                        out.push_str(&format!("{pad}{l}\n"));
                    }
                }
                for a in &r.acceptance {
                    out.push_str(&format!("{pad}- ✓ {a}\n"));
                }
                if !r.rationale.is_empty() {
                    out.push_str(&format!("{pad}- _Rationale:_ {}\n", r.rationale));
                }
                if !r.issues.is_empty() {
                    out.push_str(&format!("{pad}- _Issues:_ {}\n", r.issues.join(", ")));
                }
            }
            out.push('\n');
        }
        if !p.use_cases.is_empty() {
            out.push_str("### Use cases\n\n");
            for u in &p.use_cases {
                uc_md(project, &path, u, &mut out);
            }
        }
    }
    out
}

fn csv_cell(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn csv(project: &Project) -> String {
    let mut out =
        String::from("code,title,type,priority,status,parent,covered_by,issues,tags,description\n");
    for (path, p) in project.products() {
        for (_, r) in all_reqs(p) {
            let parent = all_reqs(p)
                .into_iter()
                .find(|(_, x)| x.children.iter().any(|c| c.code == r.code))
                .map(|(_, x)| format!("{path}.{}", x.code))
                .unwrap_or_default();
            let covered: Vec<_> = p
                .use_cases
                .iter()
                .filter(|u| u.requirements.contains(&r.code))
                .map(|u| format!("{path}.{}", u.code))
                .collect();
            let row = [
                format!("{path}.{}", r.code),
                r.title.clone(),
                r.kind.clone(),
                r.priority.clone(),
                r.status.clone(),
                parent,
                covered.join(" "),
                r.issues.join(" "),
                r.tags.join(" "),
                r.description.clone(),
            ];
            let cells: Vec<_> = row.iter().map(|c| csv_cell(c)).collect();
            out.push_str(&cells.join(","));
            out.push('\n');
        }
    }
    out
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The Markdown document as a standalone, printable page (Print → PDF).
pub fn html(project: &Project) -> String {
    let md = markdown(project);
    let mut body = String::new();
    let mut list = 0usize;
    let close = |body: &mut String, list: &mut usize, to: usize| {
        while *list > to {
            body.push_str("</ul>");
            *list -= 1;
        }
    };
    for line in md.lines() {
        let trimmed = line.trim_start();
        let depth = (line.len() - trimmed.len()) / 2 + 1;
        let inline = |s: &str| {
            let s = esc(s);
            let mut out = String::new();
            let mut bold = false;
            let mut it = s.split("**");
            if let Some(first) = it.next() {
                out.push_str(first);
            }
            for part in it {
                bold = !bold;
                out.push_str(if bold { "<b>" } else { "</b>" });
                out.push_str(part);
            }
            out
        };
        if let Some(item) = trimmed.strip_prefix("- ") {
            if list < depth {
                while list < depth {
                    body.push_str("<ul>");
                    list += 1;
                }
            } else {
                close(&mut body, &mut list, depth);
            }
            body.push_str(&format!("<li>{}</li>", inline(item)));
            continue;
        }
        close(&mut body, &mut list, 0);
        if let Some(h) = line.strip_prefix("#### ") {
            body.push_str(&format!("<h4>{}</h4>", esc(h)));
        } else if let Some(h) = line.strip_prefix("### ") {
            body.push_str(&format!("<h3>{}</h3>", esc(h)));
        } else if let Some(h) = line.strip_prefix("## ") {
            body.push_str(&format!("<h2>{}</h2>", esc(h)));
        } else if let Some(h) = line.strip_prefix("# ") {
            body.push_str(&format!("<h1>{}</h1>", esc(h)));
        } else if !line.trim().is_empty() {
            body.push_str(&format!("<p>{}</p>", inline(line)));
        }
    }
    close(&mut body, &mut list, 0);
    format!(
        "<!doctype html><meta charset=utf-8><title>{}</title><style>body{{font:15px/1.55 system-ui,sans-serif;max-width:860px;margin:40px auto;padding:0 20px;color:#222}}h1{{font-size:26px}}h2{{border-bottom:1px solid #ddd;padding-bottom:4px;margin-top:32px}}li{{margin:3px 0}}@media print{{body{{margin:0}}}}</style>{body}",
        esc(&project.product.name)
    )
}

/// The SRS as a `.sdoc` document (the documents app's format).
pub fn sdoc(project: &Project) -> String {
    let doc = stilla_docmodel::markdown::to_prosemirror(&markdown(project));
    serde_json::to_string_pretty(&serde_json::json!({ "stilla": "doc/1", "content": doc }))
        .unwrap_or_default()
}

/// The project in doc 09, ready to try ("New → Example project").
pub const EXAMPLE: &str = r#"stilla: project/1
id: ''
product:
  key: SHELF
  name: ShelfApp
  description: Library management for small libraries — lending, catalogue and members.
  actors:
  - id: librarian
    name: Librarian
    kind: human
    persona: Maria, 45, runs the town library and hates paperwork.
  - id: member
    name: Member
    kind: human
  - id: payments
    name: Payment gateway
    kind: system
  board: /ShelfApp.kanban
  counters:
    R: 1
    UC: 1
  requirements:
  - code: R0
    title: Data is kept for seven years
    type: constraint
    priority: mandatory
    status: approved
    rationale: Library regulations.
  use_cases: []
  products:
  - key: WEB
    name: WebApp
    description: The members' and librarians' web application.
    counters:
      R: 3
      UC: 3
    requirements:
    - code: R0
      title: User can sign in
      type: functional
      priority: mandatory
      status: approved
      description: Members and librarians sign in with their library account.
      acceptance:
      - Given a member with an account, when they enter the right password, then they see their loans
      - Given a wrong password, when they sign in, then they are told so and stay signed out
      source: Interview 2026-10-01
      tags:
      - auth
      counters:
        F: 2
        Q: 1
      children:
      - code: R0F1
        title: Support OAuth
        type: functional
        priority: desirable
        status: draft
      - code: R0Q1
        title: Sign-in takes under a second
        type: quality
        priority: optional
        status: draft
    - code: R1
      title: Search the catalogue
      type: functional
      priority: mandatory
      status: approved
      description: By title, author or ISBN, with availability.
    - code: R2
      title: Borrow a book
      type: functional
      priority: mandatory
      status: review
    use_cases:
    - code: UC1
      title: Borrow a book
      actors:
      - member
      - librarian
      goal: Member takes a book home
      preconditions:
      - Member is signed in
      - Book is available
      flow:
      - actor: member
        action: Searches the catalogue
      - actor: system
        action: Shows availability
      - actor: member
        action: Requests a loan
      - actor: librarian
        action: Hands over the book
      alternative_flows:
      - id: A1
        at_step: 2
        condition: Book unavailable
        steps:
        - actor: member
          action: Reserves the book
        rejoin: 4
      extensions:
      - id: E1
        at_step: 3
        condition: Member has overdue loans
        steps:
        - actor: system
          action: Refuses the loan and shows what is overdue
      postconditions:
      - Loan recorded
      - Due date set
      requirements:
      - R0
      - R2
      includes:
      - UC2
    - code: UC2
      title: Sign in
      actors:
      - member
      goal: Member is recognised
      requirements:
      - R0
      - R0F1
    - code: UC3
      title: Pay a late fee
      actors:
      - member
      - payments
      goal: Member settles a fine online
      extends:
      - UC1
  - key: MOB
    name: Mobile app
    counters:
      R: 1
      UC: 1
    requirements:
    - code: R0
      title: Scan an ISBN barcode to search
      type: functional
      priority: desirable
      status: draft
    use_cases: []
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_loads_and_exports() {
        let p = Project::parse(EXAMPLE.as_bytes()).unwrap();
        assert_eq!(p.products().len(), 3);
        let md = markdown(&p);
        assert!(md.contains("**SHELF.WEB.R0F1** Support OAuth"), "{md}");
        assert!(md.contains("1. Member: Searches the catalogue"));
        let csv = csv(&p);
        assert!(
            csv.contains(
                "SHELF.WEB.R0F1,Support OAuth,functional,desirable,draft,SHELF.WEB.R0,SHELF.WEB.UC2"
            ),
            "{csv}"
        );
        assert!(html(&p).contains("<h1>Software Requirements Specification"));
        let doc = stilla_docmodel::parse(stilla_docmodel::Format::Sdoc, sdoc(&p).as_bytes());
        assert!(stilla_docmodel::plain_text(&doc).contains("Support OAuth"));
    }
}
