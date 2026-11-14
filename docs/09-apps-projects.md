# 09 — Projects: Requirements & Use Case Management

## Concepts

- **Product**: a set of use cases and requirements **and/or** a sum of sub-products (recursive tree).
- **Use case (UC)**: actor-driven scenario, linked to requirements.
- **Actor / Persona**: who interacts with the product.
- **Requirement**: typed, prioritized, hierarchical (sub-requirements), with a generated code, linkable to kanban issues.

Example hierarchy:

```
ShelfApp                       (product)
 └─ WebApp                     (sub-product, code prefix WEB)
     ├─ R0  "User can sign in" (functional, mandatory)
     │   └─ R0F1 "Support OAuth"
     └─ UC1 "Borrow a book" → covers R0, R2
```

## Classification: two independent axes

The input list mixes two dimensions; Stilla stores them separately:

| Axis | Values | Letter |
|---|---|---|
| **Type** | functional, quality, performance, constraint (extensible: security, usability, interface…) | F, Q, P, C |
| **Priority** (MoSCoW-like) | mandatory, desirable, optional | M, D, O |

## Code generation

Deterministic, never reused, stored in the file once assigned (renumbering only via explicit "Renumber" command):

- Top-level requirement in a product: `R<n>` — `n` = per-product counter (`R0`, `R1`, …).
- Sub-requirement: `<parent code><TypeLetter><n>` — `n` = counter per (parent, type). E.g. `R0F1`, `R0Q1`, `R0F1P1`.
- Fully-qualified code includes the product path prefix: `SHELF.WEB.R0F1` (each product has a short `key`).
- Use cases: `UC<n>` per product → `SHELF.WEB.UC1`.
- Priority shown as a badge, not part of code (changing priority must not change identity).
- Format is configurable per project (`code_format: "{parent}{type}{n}"`) but default as above to match the user's example.

## File format — a project is **one file** `.sproj` (YAML)

```yaml
stilla: project/1
id: 0c9e…
product:
  key: SHELF
  name: ShelfApp
  description: Library management product
  actors:
    - { id: librarian, name: Librarian, kind: human, persona: "Maria, 45, …" }
    - { id: member, name: Member, kind: human }
    - { id: payments, name: Payment gateway, kind: system }
  board: stilla://f/<kanban-uuid>          # default board for generated issues
  counters: { R: 1, UC: 1 }
  requirements: []
  use_cases: []
  products:
    - key: WEB
      name: WebApp
      counters: { R: 3, UC: 2 }
      requirements:
        - code: R0
          title: User can sign in
          type: functional
          priority: mandatory
          status: approved               # draft | review | approved | implemented | verified | rejected
          description: |                 # markdown
            …
          acceptance: ["Given … When … Then …"]
          rationale: …
          source: "Interview 2026-10-01"
          counters: { F: 1 }
          issues: ["STL-12"]             # kanban links (auto-filled)
          tags: [auth]
          children:
            - code: R0F1
              title: Support OAuth
              type: functional
              priority: desirable
      use_cases:
        - code: UC1
          title: Borrow a book
          actors: [member, librarian]
          goal: Member takes a book home
          preconditions: ["Member is signed in", "Book is available"]
          flow:                          # main success scenario, numbered steps
            - { actor: member, action: "Searches the catalogue" }
            - { actor: system, action: "Shows availability" }
            - { actor: member, action: "Requests loan" }
          alternative_flows:
            - { id: A1, at_step: 2, condition: "Book unavailable", steps: [ … ], rejoin: 4 }
          postconditions: ["Loan recorded", "Due date set"]
          extensions:
            - { id: E1, at_step: 3, condition: "Member has overdue loans", steps: [ … ] }
          requirements: [R0, R2]          # covered requirements
          diagram: { kind: uml-usecase, auto: true }   # or custom: path to .mmd / .puml / .excalidraw
```

Large projects may use directory form `Name.sproj/` (`project.yaml` + `products/<key>/{requirements,use-cases}/*.md`) — same UI, toggle in settings.

## UI (`projects` plugin)

- **Tree pane**: product → sub-products → Requirements / Use cases / Actors.
- **Requirements view**: hierarchical table (code, title, type, priority, status, issues, coverage); inline edit; filter by type/priority/status;
  drag to re-parent (code stays, new code optional on confirm).
- **Requirement detail**: markdown description, acceptance criteria, linked UCs, linked issues with live status, history.
- **Use case editor**: structured form for goal, preconditions, flow (numbered, reorderable steps with actor), alternative flows/extensions anchored to
  step numbers, postconditions, linked requirements.
- **Diagrams**: auto-generated UML use-case diagram (actors ↔ UCs, include/extend) rendered via Mermaid/own SVG; activity diagram from flow steps;
  option to attach custom diagram files.
- **Traceability matrix**: requirements × use cases × issues; coverage % per product; highlights uncovered mandatory requirements.
- **Kanban integration**: "Create issue" on a requirement → calls `KanbanApi.create_card` on the project board, card title `[WEB.R0F1] …`, card link back to requirement; the requirement's `issues` updated.
  Card status → requirement suggested status (e.g. all issues done → "implemented", configurable). Bulk "create issues for all approved mandatory reqs without issues".
- **Exports**: Markdown/HTML/PDF SRS document (IEEE 830-ish template), CSV, and a `.sdoc` snapshot.
- Indexer: each requirement/UC is a search hit (`code:WEB.R0F1`, `type:requirement priority:mandatory status:approved`).

## Built (M3)

`stilla-plugin-projects` and `web/plugins/projects`. The format is as above (requirement `type` is the YAML key; use cases
also hold `includes` / `extends` codes). Codes follow the scheme: counters are stored per product (`R`, `UC`) and per
requirement (one per type letter), are corrected upward on load if a hand edit left them behind, and never give a code
out twice. Moving a requirement keeps its code; "Renumber" gives it (and its children) codes under the new parent, and
use-case links follow. Actors are inherited by sub-products.

The UI: a product tree (add sub-products in place); **Overview** (name, key, description, issue board — inherited when
empty, created on the first issue if missing — coverage stats, uncovered mandatory requirements, bulk "Create issues");
**Requirements** (hierarchical table with inline title/type/priority/status, filters, collapse, drag onto a row to
re-parent with a Keep code / Renumber choice, detail panel with Markdown description, acceptance criteria, rationale,
source, tags, covering use cases and live issues); **Use cases** (the structured editor: goal, actors, preconditions,
numbered reorderable steps with their actor, alternative flows and extensions anchored to a step with rejoin,
postconditions, covered requirements, «include»/«extend», and an activity diagram drawn from the flow); **Actors**;
**Diagram** (the product's UML use case diagram, drawn by the documents' `usecase` renderer); **Traceability**
(requirements × use cases — click a cell to link — × issues with live state, coverage per product, uncovered mandatory
rows highlighted). Exports: SRS Markdown, a printable HTML page (print to PDF), CSV.

Issues: "Create issue" calls `KanbanApi.create_card` on the product's board with the title `[WEB.R0F1] …`, the
description and acceptance criteria, mandatory → high priority, and a link
`stilla://f/<sproj id>#SHELF.WEB.R0F1`; the requirement's `issues` gets the card id. Status sync: the plugin listens to
`on_card_moved`; when every issue of a requirement is done (or archived) a draft/review/approved requirement becomes
`implemented`, and a reopened issue moves an implemented one back to `approved`. The requirements table also shows that
suggestion for states it does not apply automatically.

"New → Example project (ShelfApp)" creates the project in this document (board `/ShelfApp.kanban`).
The folder form `Name.sproj/` works: `project.yaml` (the product tree) and one Markdown file per requirement and use
case under `products/<KEY.PATH>/{requirements,use-cases}/` (front matter; the description or goal as the body;
`parent` and `position` keep the tree). A use case can attach a diagram file (`diagram: { kind: custom, path }`):
images are shown, `.usecase`, `.plot` and `.chart` drawn. Status sync is configurable on the root product
(`sync: { enabled, done, reopened, from }`). Dropping a requirement on the top or bottom edge of a row places it
before or after that row; on its middle, under it. A flat hand-written file (`name:` and `requirements:` at the top)
is read as the product.
History and baselines: the requirement panel lists every version that changed it (`GET /p/projects/history?key=`,
from the structural diff of consecutive versions). Overview → Baselines saves the current version as a labelled, pinned
version and compares any baseline with now by requirement and use case. "Save SRS as a document" writes
`Name SRS <date>.sdoc` next to the project (also `export?format=sdoc`).
