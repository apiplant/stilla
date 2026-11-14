# 08 — Todo Lists & Kanban

## `todo` plugin

A todo list is **one file**. Two accepted formats:

1. `*.todo.md` / `.todo` — Markdown task list (readable anywhere, editable with any editor):

```markdown
---
title: Groceries
---
## Today
- [ ] Milk @due(2026-11-15) #shop !high
- [x] Bread
  - [ ] subtask
```

Parsed tokens: `@due(date)`, `#tag`, `!high|!med|!low`, `@user`, `^id` (stable id, auto-added when needed).

2. Any `.md`/`.sdoc` todo blocks are also surfaced (aggregate "My tasks" view across all files via the index: `is:todo assignee:me`).

UI: fast keyboard list (Enter new, Tab indent, Ctrl+Enter toggle), sections, drag reorder, due-date picker, filters (today/upcoming/done),
quick add with natural language ("buy milk tomorrow #shop").

## `kanban` plugin

A board is **one file** `.kanban` (YAML, readable & diffable):

```yaml
stilla: kanban/1
id: 3f2a…
title: Stilla Development
key: STL                       # issue key prefix → STL-1, STL-2…
next_number: 43
columns:
  - { id: backlog, name: Backlog }
  - { id: todo, name: To do, wip: 10 }
  - { id: doing, name: In progress, wip: 3 }
  - { id: done, name: Done, done: true }
labels: [{ id: bug, color: red }, { id: feat, color: blue }]
fields:                        # optional custom fields
  - { id: estimate, type: number }
cards:
  - id: STL-12
    column: doing
    rank: "a0V"                # fractional index for ordering
    title: Implement VFS provider trait
    description: |             # markdown
      …
    assignees: [framp]
    labels: [feat]
    due: 2026-11-30
    checklist: [{ text: write tests, done: false }]
    links:
      - { kind: requirement, ref: "stilla://f/<sproj-uuid>#WEB.R1F2" }
      - { kind: commit, ref: "stilla://f/<repo-uuid>/commit/abc123" }
    created: 2026-11-14T10:00:00Z
    updated: 2026-11-14T10:00:00Z
archive: []                    # archived cards
```

Large boards: optional directory form `Board.kanban/` with `board.yaml` + `cards/STL-12.md` (frontmatter + markdown body) — better for git diffs; same UI.

UI: columns with WIP limits, drag & drop (keyboard accessible), swimlanes (by assignee/label/priority), card detail drawer (markdown description,
checklist, comments, activity, links), filters & quick search, list/table view, card templates, bulk move.
Realtime via yrs; activity log stored in card (`history`) with retention.

Services exposed to other plugins (`KanbanApi`): `create_card(board, CardInput) -> CardRef`, `update`, `find_by_link`, `on_card_moved` event — used
by Projects (requirements → issues) and Automations (trigger on card moved, create cards from runs).
Git integration: commit messages containing `STL-12` link to the card (indexer of git plugin emits links).

## Built (M3)

**Todo** (`stilla-plugin-todo`, `web/plugins/todo`). `*.todo.md` and `*.todo` open in a keyboard list: Enter adds a task
below, Tab / Shift+Tab nest, Ctrl+Enter ticks, Alt+↑/↓ reorder, Backspace on an empty task removes it, drag by the grip.
Tokens (`@due(…)`, `#tag`, `!high|!med|!low`, `@user`) show as chips; the text with tokens is edited on focus. Quick add
turns words into a due date (`today`, `tomorrow`, `friday`, `on friday`, `next week`, `next monday`, `in 3 days`,
`in 2 weeks`, ISO dates). Filters: All, Today (due or overdue), Upcoming, Done, and **Everywhere** (open tasks across every
todo file and every Markdown document in the workspace, `GET /p/todo/agenda`; "only mine" keeps tasks with your
`@handle`; tasks in todo files tick from there). Changes are operations (`POST /p/todo/op`) applied by the server to the
Markdown, one at a time per file; lines that are not tasks are kept as written. Tasks get a `^id` on the first change, so
two people can tick different tasks at once. Ticking a task ticks its subtasks.

**Kanban** (`stilla-plugin-kanban`, `web/plugins/kanban`). Boards as above, in a file or a `Name.kanban/` folder (`board.yaml`
+ `cards/<ID>.md`, front matter + description; the folder opens as a board, "Open with → Browse as folder" shows the
files). Columns with WIP limits (the count turns red over the limit), rename by double-click, done columns, reorder,
delete (cards move left). Cards: drag and drop (multi-select with Shift/Ctrl-click and bulk move/archive), Alt+arrows to
move with the keyboard, Enter to open. Swimlanes by assignee, label or priority (dropping into a lane sets it), filter,
"Mine", a sortable table view, archive and restore. The drawer edits everything in the format, plus comments and a capped
activity log (`history`, 50 entries). Ranks are base-62 fractional indexes (`rank_between`), so a move rewrites one card.
Changes are operations under a per-board lock (`POST /p/kanban/op`); every editor reloads on the board's file events.
Assignees and activity name people by handle (`ana` for ana@example.com).

`KanbanApi` is `stilla_plugin_kanban::api`: `create_card`, `update`, `find_by_link`, `cards` (live state by id),
`apply` (any operations) and `on_card_moved()` (a broadcast of `CardMoved { org, board, card, from, to, done }`).
Card templates live in the board (`templates:`): "Save as template" in a card, "From template…" under a column.
Hand-written boards may omit ids and nest cards under their column (`columns: [{ name, cards: [{ title }] }]`); ids
are given on load. Live updates: every open board reloads within ~100 ms of a change (the file's event stream); a
change from someone else waits while you are typing in a field, then applies when you leave it.
Not yet: yrs-level merging inside one card field, commit links from git (M5, with the git plugin).
