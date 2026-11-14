#!/usr/bin/env bash
# Fill a workspace directory with sample files that show what Stilla does.
#   scripts/seed-samples.sh data/workspaces/<slug>
# Existing files are left alone. Files written here have no history until
# they are first edited in Stilla (which captures the on-disk content first).
set -euo pipefail
ws="${1:?usage: $0 <workspace dir>}"
[ -d "$ws" ] || { echo "no such workspace: $ws" >&2; exit 1; }
cd "$ws"

put() { # put <path>  (content on stdin), skipping files that exist
  if [ -e "$1" ]; then echo "keep  $1"; cat >/dev/null; return; fi
  mkdir -p "$(dirname "$1")"; cat >"$1"; echo "add   $1"
}

put "Welcome.md" <<'EOF'
# Welcome to Stilla

Everything here is **a plain file** in a folder on your server. Apps open files;
they never hide them in a database.

## Try these

- [ ] Open `Notes/Meeting notes.md` and press **Edit** — save with ⌘S
- [ ] Open the **History** panel (clock icon) and restore an older version
- [ ] Drop a file anywhere in this window to upload it
- [ ] Right-click a file: rename, duplicate, delete
- [ ] Open `Greetings/Hello.hello` — it opens in a *plugin*
- [ ] Drag a card in `Plans/Roadmap.kanban`; tick a task in `Plans/Launch.todo.md`
- [ ] In `Plans/Website.sproj`, open a requirement and press **Create issue**
- [ ] Open `Notes/Showcase.md`: math, plots, charts and UML in a document
- [x] Sign in

## What is in here

| Folder | Shows |
|---|---|
| `Notes/` | Markdown, rendered and editable |
| `Data/` | CSV as a table, JSON pretty-printed |
| `Code/` | Source with line numbers |
| `Images/` | Image preview (SVG, PNG, …) |
| `Greetings/` | The **hello** plugin's own file type |
| `Projects/website` | A git repository: a *typed folder* |
| `Automations/` | A `.flow` folder: another typed folder |
| `Plans/` | A kanban board (also as a folder), a requirements project, a todo list |

![Stilla](Images/stilla-logo.svg)

> Every save makes a version. Deleting keeps history, so nothing is lost by accident.
EOF

put "Notes/Meeting notes.md" <<'EOF'
# Weekly sync — 14 Nov

**Attendees:** Ana, Bo, Chiara

## Decisions
1. Ship the file manager first; documents next.
2. Versions are kept for every save, deduplicated by chunk.
3. Postgres only.

## Action items
- [x] Seed sample files — *Federico*
- [ ] Kanban plugin spike — *Bo*
- [ ] Look at RetroArch web player — *Chiara*

```rust
// Every write goes through one place:
files.write_all(&ws, &path, bytes, opts, actor).await?;
```
EOF

put "Notes/Ideas.txt" <<'EOF'
Ideas, unsorted
---------------
* backlinks between notes ([[Meeting notes]])
* folder README rendered above the listing
* "as of" view: the whole folder on a past date
* share links with expiry
EOF

put "Data/sales.csv" <<'EOF'
Month,Region,Units,Revenue,Growth
2026-01,North,1240,"18,600",4.2%
2026-01,South,980,"14,700",-1.1%
2026-02,North,1310,"19,650",5.6%
2026-02,South,1015,"15,225",3.6%
2026-03,North,1402,"21,030",7.0%
2026-03,South,1100,"16,500",8.4%
2026-04,North,1388,"20,820",-1.0%
2026-04,South,1190,"17,850",8.2%
EOF

put "Data/settings.json" <<'EOF'
{"workspace":{"name":"Demo","quota_bytes":0,"personal_folders":true},"versioning":{"keep_all_for":"24h","hourly_for":"7d","daily_for":"90d","exclude":["**/*.tmp","**/node_modules/**"]},"plugins":{"enabled":["hello"],"disabled":[]}}
EOF

put "Code/main.rs" <<'EOF'
//! A tiny program, to show code previews.

use std::collections::HashMap;

fn word_counts(text: &str) -> HashMap<&str, usize> {
    let mut counts = HashMap::new();
    for word in text.split_whitespace() {
        *counts.entry(word).or_insert(0) += 1;
    }
    counts
}

fn main() {
    let counts = word_counts("the quick brown fox jumps over the lazy dog the end");
    let mut sorted: Vec<_> = counts.into_iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    for (word, n) in sorted.iter().take(3) {
        println!("{word}: {n}");
    }
}
EOF

put "Code/greet.py" <<'EOF'
def greet(name: str) -> str:
    return f"Ciao, {name}!"

if __name__ == "__main__":
    print(greet("Stilla"))
EOF

put "Images/stilla-logo.svg" <<'EOF'
<svg xmlns="http://www.w3.org/2000/svg" width="640" height="220" viewBox="0 0 640 220">
  <defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#2f6fe4"/><stop offset="1" stop-color="#8a5cf6"/></linearGradient></defs>
  <rect width="640" height="220" rx="24" fill="#f7f7f5"/>
  <rect x="48" y="62" width="96" height="96" rx="24" fill="url(#g)"/>
  <path d="M74 120c14 14 30 14 44 0M80 96h0M112 96h0" stroke="#fff" stroke-width="8" stroke-linecap="round" fill="none"/>
  <text x="172" y="132" font-family="Inter, system-ui, sans-serif" font-size="64" font-weight="700" fill="#37352f">Stilla</text>
  <text x="176" y="164" font-family="Inter, system-ui, sans-serif" font-size="18" fill="#787774">your files, your apps, your server</text>
</svg>
EOF

put "Images/sunset.svg" <<'EOF'
<svg xmlns="http://www.w3.org/2000/svg" width="800" height="500" viewBox="0 0 800 500">
  <defs>
    <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1e2a78"/><stop offset=".55" stop-color="#e2677a"/><stop offset="1" stop-color="#f8c46b"/></linearGradient>
    <linearGradient id="sea" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3b3f8f"/><stop offset="1" stop-color="#141a46"/></linearGradient>
  </defs>
  <rect width="800" height="330" fill="url(#sky)"/>
  <circle cx="400" cy="330" r="90" fill="#ffd38a"/>
  <rect y="330" width="800" height="170" fill="url(#sea)"/>
  <g stroke="#ffd38a" stroke-width="4" stroke-linecap="round" opacity=".6">
    <path d="M330 360h140M350 385h100M370 410h60M385 435h30"/>
  </g>
  <path d="M0 330l120-60 90 40 110-80 140 100z" fill="#2a1d4d" opacity=".7"/>
</svg>
EOF

put "Greetings/Hello.hello" <<'EOF'
Hello from Stilla!

This file opens in the hello plugin, not the built-in preview: plugins register
handlers for file types. Click Edit, change the text, and Save — then open
History to see the versions.
EOF

put "Greetings/Ciao.hello" <<'EOF'
Ciao!

Plugins can ship their own UI, routes and "New…" templates.
EOF

if [ ! -d "Projects/website/.git" ]; then
  mkdir -p Projects/website
  ( cd Projects/website
    printf '# Website\n\nA git repository inside the workspace: Stilla shows it as a typed folder\nand leaves its history to git.\n' > README.md
    printf '<!doctype html>\n<title>Hello</title>\n<h1>It works</h1>\n' > index.html
    git init -q -b main && git add . \
      && git -c user.name=Stilla -c user.email=stilla@localhost commit -qm "First page" )
  echo "add   Projects/website (git repository)"
fi

put "Automations/Nightly backup.flow/flow.yaml" <<'EOF'
# An automation is a folder ending in .flow with a flow.yaml (doc 11).
name: Nightly backup
on:
  schedule: "0 3 * * *"
steps:
  - name: Archive notes
    run: tar czf /out/notes.tgz /workspace/Notes
  - name: Report
    run: echo "backed up $(du -sh /out/notes.tgz)"
EOF

put "Plans/Roadmap.kanban" <<'EOF'
# A kanban board is one YAML file (doc 08). Open it to drag cards between
# columns; every change is written back here, readable and diffable.
stilla: kanban/1
title: Stilla roadmap
key: STL
next_number: 9
columns:
- id: backlog
  name: Backlog
- id: todo
  name: To do
- id: doing
  name: In progress
  wip: 3
- id: done
  name: Done
  done: true
labels:
- id: feat
  color: blue
  name: Feature
- id: bug
  color: red
  name: Bug
- id: docs
  color: green
  name: Docs
cards:
- id: STL-1
  column: done
  rank: V
  title: File manager with versions
  description: Every save is a version, deduplicated by chunk. Restore never destroys history.
  labels:
  - feat
- id: STL-2
  column: done
  rank: k
  title: Documents with live co-editing
  labels:
  - feat
- id: STL-3
  column: doing
  rank: V
  title: Media directories
  description: |
    Any folder can become a **Movies**, **TV**, **Music** or **Games** directory
    (doc 19): a poster wall built from the files, matched online.
  labels:
  - feat
  priority: high
  due: 2026-12-15
  checklist:
  - text: Scanner (ffprobe, tags)
    done: true
  - text: Movie and TV matching
    done: false
  - text: Poster wall UI
    done: false
- id: STL-4
  column: doing
  rank: k
  title: Thumbnails for HEIC photos
  labels:
  - bug
  priority: medium
- id: STL-5
  column: todo
  rank: V
  title: Git hosting (smart HTTP)
  labels:
  - feat
- id: STL-6
  column: todo
  rank: k
  title: Plugin SDK guide
  labels:
  - docs
- id: STL-7
  column: backlog
  rank: V
  title: Automations in Firecracker
  labels:
  - feat
- id: STL-8
  column: backlog
  rank: k
  title: Share links with expiry
  labels:
  - feat
templates:
- name: Bug report
  title: 'Bug: '
  description: |
    **Steps to reproduce**

    1.

    **Expected**

    **Actual**
  labels:
  - bug
  priority: high
  checklist:
  - text: Reproduce
    done: false
  - text: Write a failing test
    done: false
  - text: Fix
    done: false
EOF

put "Plans/Sprint.kanban/board.yaml" <<'EOF'
# The folder form of a board (doc 08): board.yaml plus one Markdown file per
# card in cards/, so each card diffs on its own in git.
stilla: kanban/1
title: Sprint 12
key: SPR
next_number: 4
columns:
- id: todo
  name: To do
- id: doing
  name: Doing
- id: done
  name: Done
  done: true
EOF
put "Plans/Sprint.kanban/cards/SPR-1.md" <<'EOF'
---
id: SPR-1
column: doing
rank: V
title: Rename workspaces without breaking links
priority: high
---

Links are `stilla://f/<id>`, so a rename only moves the folder.
EOF
put "Plans/Sprint.kanban/cards/SPR-2.md" <<'EOF'
---
id: SPR-2
column: todo
rank: V
title: Trash retention setting
---
EOF
put "Plans/Sprint.kanban/cards/SPR-3.md" <<'EOF'
---
id: SPR-3
column: done
rank: V
title: Recent files page
---
EOF

put "Plans/Website.sproj" <<'EOF'
# A requirements project (doc 09): products, requirements with generated
# codes (R0, R0F1…), use cases and actors. "Create issue" on a requirement
# puts a card on the board below; when the card is done, the requirement
# becomes implemented.
stilla: project/1
id: ''
product:
  key: SITE
  name: Website
  description: The public website and its content editor.
  board: /Plans/Website issues.kanban
  actors:
  - id: visitor
    name: Visitor
    kind: human
  - id: editor
    name: Editor
    kind: human
    persona: Bo, writes the release notes on Fridays.
  - id: cdn
    name: CDN
    kind: system
  counters:
    R: 3
    UC: 3
  requirements:
  - code: R0
    title: Pages load in under a second
    type: performance
    priority: mandatory
    status: approved
    acceptance:
    - Given a cold cache, the home page is interactive within 1 s on 4G
    counters:
      F: 2
    children:
    - code: R0F1
      title: Static assets are cached by the CDN
      type: functional
      priority: mandatory
      status: approved
  - code: R1
    title: Editors publish without a developer
    type: functional
    priority: mandatory
    status: review
    description: Write in Markdown, preview, publish. No deploy step.
  - code: R2
    title: Works without JavaScript
    type: constraint
    priority: desirable
    status: draft
  use_cases:
  - code: UC1
    title: Read a release note
    actors:
    - visitor
    goal: Visitor learns what changed
    flow:
    - actor: visitor
      action: Opens the blog
    - actor: system
      action: Lists the latest posts
    - actor: visitor
      action: Opens a post
    requirements:
    - R0
    - R0F1
    - R2
  - code: UC2
    title: Publish a post
    actors:
    - editor
    goal: A post is live
    preconditions:
    - Editor is signed in
    flow:
    - actor: editor
      action: Writes the post
    - actor: editor
      action: Previews it
    - actor: system
      action: Publishes and purges the CDN
    extensions:
    - id: E1
      at_step: 2
      condition: Preview shows a broken link
      steps:
      - actor: editor
        action: Fixes the link
    requirements:
    - R1
    includes:
    - UC3
  - code: UC3
    title: Purge the cache
    actors:
    - cdn
    goal: Visitors see the new version
EOF

put "Plans/Launch.todo.md" <<'EOF'
---
title: Launch checklist
---
## This week
- [x] Pick a domain #site
- [ ] Write the announcement @due(2026-11-20) #site !high
  - [ ] Draft
  - [ ] Review with Ana @ana
- [ ] Record a demo video @due(2026-11-22) !med

## Later
- [ ] Translate the docs #docs !low
- [ ] Post on the forum

Type in the box at the top: "Call the printer tomorrow #site" sets the date for you.
EOF

put "Notes/Showcase.md" <<'EOF'
# What a document can hold

Type `/` for blocks, `@` for people and dates, `[[` to link a file — like `Plans/Roadmap.kanban`.

> [!TIP]
> Every diagram below is a fenced code block: plain text in this file, drawn in the editor.

## Math

Inline $e^{i\pi} + 1 = 0$, and a block:

$$
\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}
$$

## A plot with a slider

```plot
title: Waves
x: -2pi..2pi
a = 1.5 in 0..3
f(x) = a sin(x)
g(x) = cos(2x) / 2
```

## A chart

```chart
type: bar
title: Files by kind
labels: Docs, Boards, Images, Code
2025: 12, 2, 30, 18
2026: 40, 9, 52, 25
```

## A use case diagram

```usecase
system: Library
actor Member
actor Librarian
Member -> Borrow a book
Member -> Search the catalogue
Librarian -> Borrow a book
Borrow a book ..> Search the catalogue : include
```

## A class diagram

```mermaid
classDiagram
    class Workspace { +String slug }
    class File { +String path +etag() }
    class Version { +int seq }
    Workspace "1" --> "*" File
    File "1" --> "*" Version
```

## Code

```rust
files.write_all(&ws, &path, bytes, opts, actor).await?;
```
EOF

put "Notes/Spec.sdoc" <<'EOF'
{"type":"doc","version":1,"content":[{"type":"heading","attrs":{"level":1},"content":[{"type":"text","text":"Spec"}]},{"type":"paragraph","content":[{"type":"text","text":"An "},{"type":"text","marks":[{"type":"code"}],"text":".sdoc"},{"type":"text","text":" is the documents app's own format (ProseMirror JSON): everything Markdown holds, plus page icons and comments anchored to blocks."}]},{"type":"bulletList","content":[{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"Co-edited live; saved as you type"}]}]},{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"Every save is a version"}]}]}]}]}
EOF

echo "done: $(find . -type f -not -path '*/.git/*' -not -path './.stilla/*' | wc -l) files"
