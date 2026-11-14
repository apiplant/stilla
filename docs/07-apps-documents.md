# 07 — Documents, Spreadsheets, Bases

## 1. `docs` plugin — Docs / Notion-style editor

### Formats

| Format | Editing | Notes |
|---|---|---|
| `.sdoc` | full rich editor | Native. JSON (ProseMirror doc JSON + metadata). Human-diffable, pretty-printed, stable key order. |
| `.md` | rich editor (WYSIWYG) **or** source mode | Round-trips through a Markdown ⇄ ProseMirror mapping (GFM: tables, task lists, footnotes). Unsupported blocks stay as raw HTML/fenced blocks. Frontmatter preserved. |
| `.txt` | plain editor (CodeMirror 6) | Monospace, word wrap toggle. |
| `.docx` (later) | import/export | via pandoc sidecar if present. |

`.sdoc` file:

```json
{
  "stilla": "doc/1",
  "id": "8b1c…",                 // stable uuid (links target this)
  "title": "Spec v2",
  "icon": "📄", "cover": "covers/x.jpg",
  "props": { "status": "draft" },
  "content": { "type": "doc", "content": [ … ProseMirror nodes … ] }
}
```

### Editor (TipTap/ProseMirror wrapped in Solid 2)

- Block-based UX: `/` slash menu, drag handles, block conversion, hover `+`.
- Blocks: paragraph, H1–H3, bullet/numbered/todo lists, toggle, quote, callout, divider, code (Shiki highlight), math (KaTeX),
  image/video/audio/file embed (from VFS, upload/paste), table (resizable, header row/col, cell merge),
  columns, embed of another Stilla file (live preview: a kanban, sheet range, base view, todo list), mermaid diagram, bookmark.
- Inline: bold/italic/underline/strike/code/highlight/color, links, **file links** `[[` autocomplete (search API) → stored as
  `stilla://f/<uuid>` so they survive renames; mentions `@user`, dates `@today`.
- Backlinks panel in inspector (from `links` table).
- Table of contents, outline, word count, focus mode, full-width toggle, export (Markdown, HTML, PDF via print CSS).
- Realtime collaboration: yrs room per file, cursors/presence, comments stored in the DB `comments` table (anchored to block ids), same mechanism as comments on any other file.
- Version history: snapshot on idle (via versions feature).

### Status (M2)

**Built.** `.sdoc` (ProseMirror doc JSON plus stable `id` and `title`, other keys preserved), `.md` in a WYSIWYG
editor, `.txt` in CodeMirror. The Markdown mapping keeps anything it does not model verbatim (frontmatter, raw HTML,
footnotes), and uses GFM for callouts (`> [!NOTE]`), toggles (`<details>`), `<mark>` and `<u>`. The editor has `/`,
`[[` file links stored as `stilla://f/<uuid>`, a format bar, a block handle, callouts, toggles, tables, highlighted
code, Markdown paste, outline, word count, export (Markdown, HTML, print/PDF), presence and live co-editing. Backlinks
come from the `links` table and refresh as the index learns about a save.

**Built (M2.1).** Everything above, plus: Markdown source mode (toggle in the toolbar for `.md` files); `@` mentions and
`@today`/`@tomorrow`/`@yesterday` dates; page icons and covers (stored in `stilla_file_meta`, so a co-editing save
never races them); comments (stored in `stilla_comments`, anchored to a block by a text hash and its quote); non-image
embeds (video, audio, file attachments, Stilla-file previews, bookmarks); math (KaTeX inline and display), mermaid
diagrams, columns and bookmarks. Code blocks are highlighted with Shiki; mermaid blocks render a live preview under
the code. Mentions and dates serialize to Markdown as ordinary links with `mention:`/`date:` schemes; math as
`$…$`/`$$…$$`; embeds and columns as the canonical HTML the parser recognises.

**Built (M2.2).** Formulas and bookmarks are edited in place, never through a browser prompt: a new formula
opens a LaTeX panel under itself that redraws as you type (Enter or *Done* commits, Shift+Enter is a new line in a
display formula, Esc cancels, an empty formula is removed); clicking a formula reopens it; `$x^2$` while typing
becomes inline math and `$$` + space starts a display formula. A new bookmark asks for its link inside the card
(`example.org` gets `https://`; a title is optional) and has an edit button afterwards. The typography rules that
would rewrite LaTeX as it is typed (`^2` → `²`, `1/2` → `½`, `*` → `×`) are off.

Diagrams are fenced code blocks whose language names a renderer (`web/plugins/docs/src/diagrams.ts`), so they stay
plain text in Markdown and in `.sdoc`; the text folds away while the caret is elsewhere and clicking the drawing
edits it:

- ```` ```plot ````: functions of x (`f(x) = a sin(x)`, `y = x^2/4`, `|x|`, implicit products such as `2x`), ranges
  (`x: -2pi..2pi`, `y: …`), named points, and parameters (`a = 1 in 0..3`) shown as sliders that write their value
  back into the block. Drag to pan, ctrl/⌘ + wheel to zoom, hover to read values, double-click to reset. The
  expressions go through a small parser of their own (no `eval`).
- ```` ```chart ````: `type: bar | hbar | line | area | pie | donut | scatter`, `labels: …`, one `Series: 1, 2, 3` line
  per series, `stacked: true`, `unit: …`; values on hover.
- ```` ```usecase ````: UML use case diagrams — `actor Name`, `Actor -> Use case`, `A ..> B : include|extend`,
  `Child --|> Parent` for actors, `system: Name` for the boundary. Actors are drawn as figures on either side; cases
  reached only by include/extend sit in a middle column next to what uses them.
- UML class diagrams are Mermaid's `classDiagram` (classes, interfaces, cardinalities, composition, realization).

## 2. `sheets` plugin — Excel-like

- Formats: `.ssheet` (native JSON: sheets, cells sparse map, styles, formulas, col widths, frozen panes), `.xlsx` (read/write via calamine + rust_xlsxwriter; styles best-effort, warning shown on lossy save), `.csv/.tsv` (single sheet).
- Grid: canvas-rendered virtual grid (performance for 100k+ rows), selection/ranges, fill handle, copy/paste with Excel/Sheets TSV+HTML, undo/redo, freeze, sort/filter, conditional formatting (basic), number formats, charts (later).
- Formula engine: run in the browser for interactivity (port/choose: `formulajs`/`hyperformula`-like engine — license check!) **and** server-side (Rust: `ironcalc` crate is a candidate — evaluate) for indexing/automation; must produce identical results → prefer **IronCalc compiled to WASM on both sides**.
- Collab via yrs (cell map).

## 3. `bases` plugin — Airtable-like

`.sbase` = a typed table database in one file (JSON; for big tables an alternative `.sbase/` directory with `schema.json` + `rows.jsonl`).

```json
{
  "stilla": "base/1",
  "tables": [{
    "id": "tbl_1", "name": "Contacts",
    "fields": [
      {"id":"f_name","name":"Name","type":"text","primary":true},
      {"id":"f_status","name":"Status","type":"select","options":["Lead","Customer"]},
      {"id":"f_co","name":"Company","type":"link","table":"tbl_2"},
      {"id":"f_file","name":"Contract","type":"file"},           // VFS link
      {"id":"f_total","name":"Total","type":"formula","expr":"…"}
    ],
    "rows": [{"id":"rec_1","f_name":"Ada","f_status":"Lead"}],
    "views": [{"id":"v1","name":"Grid","type":"grid","filters":[],"sorts":[],"hidden":[]},
              {"id":"v2","name":"Board","type":"kanban","groupBy":"f_status"},
              {"id":"v3","type":"calendar","dateField":"…"},{"type":"gallery"},{"type":"form"}]
  }]
}
```

Field types: text, long text (rich), number, currency, percent, checkbox, date/datetime, select, multi-select, user, link to record,
lookup, rollup, formula, file (VFS path/uuid), url, email, phone, rating, autonumber, created/modified time.
Views: grid, kanban, calendar, gallery, form (shareable form → creates rows).
Server API `/p/bases/<file_uuid>/tables/<id>/rows` (CRUD, filter) so automations and external scripts can use bases.
Import/export CSV/XLSX.
