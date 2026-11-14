// The block-editing layer over TipTap: callouts, a floating format bar, a
// block handle (＋ and drag ⋮⋮ with a block menu), table and code toolbars.
// Plain DOM: these live in ProseMirror plugins, outside any Solid tree.

import { Node, mergeAttributes, type Editor } from "@tiptap/core";
import BubbleMenu from "@tiptap/extension-bubble-menu";
import DragHandle from "@tiptap/extension-drag-handle";
import { PluginKey, TextSelection } from "@tiptap/pm/state";

// ---------------------------------------------------------------------------
// Callout (Markdown: a GFM alert, `> [!NOTE]`)

export const CALLOUTS: Record<string, { icon: string; label: string }> = {
  note: { icon: "💡", label: "Note" },
  tip: { icon: "✅", label: "Tip" },
  important: { icon: "📌", label: "Important" },
  warning: { icon: "⚠️", label: "Warning" },
  caution: { icon: "🛑", label: "Caution" },
};
const KINDS = Object.keys(CALLOUTS);

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    callout: { setCallout: (kind?: string) => ReturnType; toggleCallout: (kind?: string) => ReturnType };
  }
}

export const Callout = Node.create({
  name: "callout",
  group: "block",
  content: "block+",
  defining: true,
  addAttributes: () => ({
    kind: {
      default: "note",
      parseHTML: (el) => el.getAttribute("data-kind") ?? "note",
      renderHTML: (attrs) => ({ "data-kind": attrs.kind }),
    },
  }),
  parseHTML: () => [{ tag: "div[data-callout]" }],
  renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { "data-callout": "", class: "callout" }), 0],
  addCommands() {
    return {
      setCallout:
        (kind = "note") =>
        ({ commands }) =>
          commands.wrapIn(this.name, { kind }),
      toggleCallout:
        (kind = "note") =>
        ({ commands }) =>
          commands.toggleWrap(this.name, { kind }),
    };
  },
  addNodeView() {
    return ({ node, getPos, editor }) => {
      const dom = document.createElement("div");
      dom.className = "callout";
      const icon = document.createElement("button");
      icon.type = "button";
      icon.className = "callout-icon";
      icon.contentEditable = "false";
      icon.title = "Change the kind of callout";
      const content = document.createElement("div");
      content.className = "callout-content";
      dom.append(icon, content);
      const draw = (kind: string) => {
        dom.dataset.kind = kind;
        icon.textContent = CALLOUTS[kind]?.icon ?? "💡";
      };
      draw(node.attrs.kind as string);
      icon.addEventListener("mousedown", (e) => {
        e.preventDefault();
        const pos = typeof getPos === "function" ? getPos() : undefined;
        if (pos === undefined || !editor.isEditable) return;
        const current = editor.state.doc.nodeAt(pos)?.attrs.kind as string;
        const next = KINDS[(KINDS.indexOf(current) + 1) % KINDS.length]!;
        editor.view.dispatch(editor.state.tr.setNodeAttribute(pos, "kind", next));
      });
      return {
        dom,
        contentDOM: content,
        update: (updated) => {
          if (updated.type.name !== "callout") return false;
          draw(updated.attrs.kind as string);
          return true;
        },
        ignoreMutation: (m) => m.target === icon || icon.contains(m.target as globalThis.Node),
      };
    };
  },
});

// ---------------------------------------------------------------------------
// "Turn into": the block types a block can become

export interface BlockType {
  id: string;
  label: string;
  icon: string;
  is: (e: Editor) => boolean;
  apply: (e: Editor) => void;
}

export const BLOCK_TYPES: BlockType[] = [
  { id: "text", label: "Text", icon: "¶", is: (e) => e.isActive("paragraph") && !e.isActive("bulletList") && !e.isActive("orderedList") && !e.isActive("taskList"), apply: (e) => void e.chain().focus().clearNodes().run() },
  { id: "h1", label: "Heading 1", icon: "H1", is: (e) => e.isActive("heading", { level: 1 }), apply: (e) => void e.chain().focus().clearNodes().setHeading({ level: 1 }).run() },
  { id: "h2", label: "Heading 2", icon: "H2", is: (e) => e.isActive("heading", { level: 2 }), apply: (e) => void e.chain().focus().clearNodes().setHeading({ level: 2 }).run() },
  { id: "h3", label: "Heading 3", icon: "H3", is: (e) => e.isActive("heading", { level: 3 }), apply: (e) => void e.chain().focus().clearNodes().setHeading({ level: 3 }).run() },
  { id: "bullet", label: "Bulleted list", icon: "•", is: (e) => e.isActive("bulletList"), apply: (e) => void e.chain().focus().clearNodes().toggleBulletList().run() },
  { id: "number", label: "Numbered list", icon: "1.", is: (e) => e.isActive("orderedList"), apply: (e) => void e.chain().focus().clearNodes().toggleOrderedList().run() },
  { id: "todo", label: "To-do list", icon: "☐", is: (e) => e.isActive("taskList"), apply: (e) => void e.chain().focus().clearNodes().toggleTaskList().run() },
  { id: "toggle", label: "Toggle", icon: "▸", is: (e) => e.isActive("details"), apply: (e) => void e.chain().focus().clearNodes().setDetails().updateAttributes("details", { open: true }).run() },
  { id: "quote", label: "Quote", icon: "“", is: (e) => e.isActive("blockquote"), apply: (e) => void e.chain().focus().clearNodes().toggleBlockquote().run() },
  { id: "callout", label: "Callout", icon: "💡", is: (e) => e.isActive("callout"), apply: (e) => void e.chain().focus().clearNodes().setCallout().run() },
  { id: "code", label: "Code", icon: "</>", is: (e) => e.isActive("codeBlock"), apply: (e) => void e.chain().focus().clearNodes().toggleCodeBlock().run() },
];

// ---------------------------------------------------------------------------
// Small DOM helpers

function h<K extends keyof HTMLElementTagNameMap>(tag: K, props: Partial<HTMLElementTagNameMap[K]> & { dataset?: Record<string, string> } = {}, ...children: (globalThis.Node | string)[]) {
  const el = document.createElement(tag);
  const { dataset, ...rest } = props;
  Object.assign(el, rest);
  if (dataset) Object.assign(el.dataset, dataset);
  el.append(...children);
  return el;
}

function button(label: string, title: string, onClick: () => void, cls = "nb") {
  const b = h("button", { type: "button", className: cls, title, textContent: label });
  b.setAttribute("aria-label", title);
  b.addEventListener("mousedown", (e) => e.preventDefault());
  b.addEventListener("click", (e) => {
    e.preventDefault();
    onClick();
  });
  return b;
}

/** A dropdown of block types, shown under `anchor`. */
function turnIntoMenu(editor: Editor, anchor: HTMLElement, onDone: () => void) {
  document.querySelector(".nmenu")?.remove();
  const menu = h("div", { className: "nmenu", role: "menu" });
  menu.append(h("div", { className: "nmenu-title", textContent: "Turn into" }));
  for (const t of BLOCK_TYPES) {
    const item = button("", t.label, () => {
      t.apply(editor);
      menu.remove();
      onDone();
    }, "nmenu-item" + (t.is(editor) ? " on" : ""));
    item.append(h("span", { className: "nmenu-icon", textContent: t.icon }), h("span", { textContent: t.label }));
    menu.append(item);
  }
  document.body.append(menu);
  const r = anchor.getBoundingClientRect();
  menu.style.left = `${Math.min(r.left, window.innerWidth - 230)}px`;
  menu.style.top = `${r.bottom + 4}px`;
  const away = (e: MouseEvent) => {
    if (!menu.contains(e.target as globalThis.Node)) {
      menu.remove();
      window.removeEventListener("mousedown", away, true);
    }
  };
  setTimeout(() => window.addEventListener("mousedown", away, true));
  return menu;
}

// ---------------------------------------------------------------------------
// The floating format bar (on a text selection)

export function FormatBar() {
  const el = h("div", { className: "nbar format-bar" });
  let editor: Editor | undefined;
  const turn = button("Text ▾", "Turn into", () => editor && turnIntoMenu(editor, turn, () => {}), "nb nb-wide");
  const marks: [string, string, string, (e: Editor) => void][] = [
    ["B", "Bold (⌘B)", "bold", (e) => e.chain().focus().toggleBold().run()],
    ["I", "Italic (⌘I)", "italic", (e) => e.chain().focus().toggleItalic().run()],
    ["U", "Underline (⌘U)", "underline", (e) => e.chain().focus().toggleUnderline().run()],
    ["S", "Strikethrough (⌘⇧S)", "strike", (e) => e.chain().focus().toggleStrike().run()],
    ["</>", "Code (⌘E)", "code", (e) => e.chain().focus().toggleCode().run()],
    ["🖍", "Highlight (⌘⇧H)", "highlight", (e) => e.chain().focus().toggleHighlight().run()],
  ];
  const markButtons = marks.map(([label, title, name, run]) => {
    const b = button(label, title, () => editor && run(editor));
    b.dataset.mark = name;
    return b;
  });
  const linkInput = h("input", { className: "nb-input", placeholder: "Paste a link…", type: "url" });
  const linkRow = h("div", { className: "nb-linkrow" }, linkInput);
  linkRow.hidden = true;
  const link = button("🔗", "Link (⌘K)", () => {
    if (!editor) return;
    linkRow.hidden = !linkRow.hidden;
    linkInput.value = (editor.getAttributes("link").href as string) ?? "";
    if (!linkRow.hidden) setTimeout(() => linkInput.focus());
  });
  link.dataset.mark = "link";
  linkInput.addEventListener("keydown", (e) => {
    if (!editor) return;
    if (e.key === "Enter") {
      e.preventDefault();
      const href = linkInput.value.trim();
      const chain = editor.chain().focus().extendMarkRange("link");
      (href ? chain.setLink({ href: /^[a-z]+:/i.test(href) || href.startsWith("/") ? href : `https://${href}` }) : chain.unsetLink()).run();
      linkRow.hidden = true;
    } else if (e.key === "Escape") {
      linkRow.hidden = true;
      editor.commands.focus();
    }
  });
  const row = h("div", { className: "nb-row" }, turn, h("span", { className: "nb-sep" }), ...markButtons, link);
  el.append(row, linkRow);

  const update = (e: Editor) => {
    editor = e;
    const type = BLOCK_TYPES.find((t) => t.is(e));
    turn.textContent = `${type?.label ?? "Text"} ▾`;
    for (const b of [...markButtons, link]) b.classList.toggle("on", e.isActive(b.dataset.mark!));
  };

  return {
    element: el,
    extension: BubbleMenu.configure({
      pluginKey: new PluginKey("formatBar"),
      element: el,
      updateDelay: 60,
      options: { placement: "top", offset: 8, flip: true, shift: { padding: 8 } },
      shouldShow: ({ editor: e, from, to, state }) => {
        if (from === to || !e.isEditable) return false;
        if (e.isActive("codeBlock") || e.isActive("image")) return false;
        if (!(state.selection instanceof TextSelection)) return false;
        if (!state.doc.textBetween(from, to).trim()) return false;
        update(e);
        return true;
      },
    }),
    /** ⌘K: open the link editor on the selection. */
    openLink: (e: Editor) => {
      if (e.state.selection.empty) return false;
      editor = e;
      linkRow.hidden = false;
      linkInput.value = (e.getAttributes("link").href as string) ?? "";
      setTimeout(() => linkInput.focus());
      return true;
    },
  };
}

// ---------------------------------------------------------------------------
// The block handle: ＋ (add a block below) and ⋮⋮ (drag; click for a menu)

export function BlockHandle(getEditor: () => Editor | undefined) {
  const el = h("div", { className: "block-handle" });
  const top = () => el.getBoundingClientRect().top + 12;
  /** The top-level block beside the handle. */
  const blockPos = (e: Editor) => {
    const dom = e.view.dom.getBoundingClientRect();
    const at = e.view.posAtCoords({ left: dom.left + 24, top: top() });
    if (!at) return undefined;
    const $pos = e.state.doc.resolve(at.pos);
    return $pos.depth >= 1 ? $pos.before(1) : at.pos;
  };
  const add = button("＋", "Add a block below (or type /)", () => {
    const e = getEditor();
    if (!e) return;
    const pos = blockPos(e);
    if (pos === undefined) return;
    const node = e.state.doc.nodeAt(pos);
    const after = pos + (node?.nodeSize ?? 0);
    e.chain().insertContentAt(after, { type: "paragraph" }).setTextSelection(after + 1).insertContent("/").focus().run();
  }, "bh-btn");
  // Not a <button> with a prevented mousedown: that would cancel the drag
  // the handle starts (the drag-handle plugin makes `el` draggable).
  const grip = h("div", { className: "bh-btn bh-grip", title: "Drag to move · click for options", textContent: "⋮⋮" });
  grip.setAttribute("role", "button");
  grip.setAttribute("aria-label", "Drag to move · click for options");
  grip.addEventListener("click", (ev) => {
    ev.preventDefault();
    const e = getEditor();
    if (!e) return;
    const pos = blockPos(e);
    if (pos === undefined) return;
    e.chain().setNodeSelection(pos).run();
    blockMenu(e, pos, grip);
  });
  el.append(add, grip);
  return DragHandle.configure({ render: () => el });
}

function blockMenu(editor: Editor, pos: number, anchor: HTMLElement) {
  document.querySelector(".nmenu")?.remove();
  const menu = h("div", { className: "nmenu", role: "menu" });
  const node = editor.state.doc.nodeAt(pos);
  const close = () => menu.remove();
  const item = (icon: string, label: string, run: () => void, danger = false) => {
    const b = button("", label, () => {
      run();
      close();
    }, "nmenu-item" + (danger ? " danger" : ""));
    b.append(h("span", { className: "nmenu-icon", textContent: icon }), h("span", { textContent: label }));
    return b;
  };
  menu.append(
    item("↻", "Turn into…", () => {
      editor.chain().focus().setTextSelection(pos + 1).run();
      setTimeout(() => turnIntoMenu(editor, anchor, () => {}));
    }),
    item("⧉", "Duplicate", () => {
      if (!node) return;
      editor.chain().focus().insertContentAt(pos + node.nodeSize, node.toJSON()).run();
    }),
    item("↑", "Move up", () => {
      const $pos = editor.state.doc.resolve(pos);
      const index = $pos.index(0);
      if (!node || index === 0) return;
      const before = editor.state.doc.child(index - 1);
      const tr = editor.state.tr.delete(pos, pos + node.nodeSize).insert(pos - before.nodeSize, node);
      editor.view.dispatch(tr);
    }),
    item("↓", "Move down", () => {
      const $pos = editor.state.doc.resolve(pos);
      const index = $pos.index(0);
      if (!node || index >= editor.state.doc.childCount - 1) return;
      const after = editor.state.doc.child(index + 1);
      const tr = editor.state.tr.delete(pos, pos + node.nodeSize).insert(pos + after.nodeSize, node);
      editor.view.dispatch(tr);
    }),
    h("div", { className: "nmenu-sep" }),
    item("🗑", "Delete", () => {
      if (node) editor.chain().focus().deleteRange({ from: pos, to: pos + node.nodeSize }).run();
    }, true),
  );
  document.body.append(menu);
  const r = anchor.getBoundingClientRect();
  menu.style.left = `${r.left}px`;
  menu.style.top = `${r.bottom + 4}px`;
  const away = (e: MouseEvent) => {
    if (!menu.contains(e.target as globalThis.Node)) {
      menu.remove();
      window.removeEventListener("mousedown", away, true);
    }
  };
  setTimeout(() => window.addEventListener("mousedown", away, true));
}

// ---------------------------------------------------------------------------
// Context toolbars: tables and code blocks

/** The DOM element of the innermost ancestor node of the selection named `name`. */
function ancestorDom(editor: Editor, name: string): HTMLElement | null {
  const { $from } = editor.state.selection;
  for (let d = $from.depth; d > 0; d--) {
    if ($from.node(d).type.name === name) {
      const dom = editor.view.nodeDOM($from.before(d)) as HTMLElement | null;
      return dom?.closest?.(name === "table" ? "table, .tableWrapper" : "pre") ?? dom;
    }
  }
  return null;
}

export function TableBar() {
  let editor: Editor | undefined;
  const run = (f: (e: Editor) => void) => () => editor && f(editor);
  const el = h(
    "div",
    { className: "nbar table-bar" },
    button("↑ Row", "Add a row above", run((e) => e.chain().focus().addRowBefore().run())),
    button("↓ Row", "Add a row below", run((e) => e.chain().focus().addRowAfter().run())),
    button("← Col", "Add a column left", run((e) => e.chain().focus().addColumnBefore().run())),
    button("→ Col", "Add a column right", run((e) => e.chain().focus().addColumnAfter().run())),
    h("span", { className: "nb-sep" }),
    button("− Row", "Delete the row", run((e) => e.chain().focus().deleteRow().run())),
    button("− Col", "Delete the column", run((e) => e.chain().focus().deleteColumn().run())),
    button("Header", "Toggle the header row", run((e) => e.chain().focus().toggleHeaderRow().run())),
    button("🗑", "Delete the table", run((e) => e.chain().focus().deleteTable().run()), "nb danger"),
  );
  return BubbleMenu.configure({
    pluginKey: new PluginKey("tableBar"),
    element: el,
    options: { placement: "top-start", offset: 6, flip: false, shift: { padding: 8 } },
    getReferencedVirtualElement: () => {
      const dom = editor && ancestorDom(editor, "table");
      return dom ? { getBoundingClientRect: () => dom.getBoundingClientRect() } : null;
    },
    shouldShow: ({ editor: e }) => {
      editor = e;
      return e.isEditable && e.isActive("table");
    },
  });
}

export const LANGUAGES = [
  "", "bash", "c", "cpp", "csharp", "css", "diff", "dockerfile", "go", "graphql", "html", "java", "javascript",
  "json", "jsonc", "jsx", "kotlin", "lua", "markdown", "mermaid", "plot", "chart", "usecase", "php", "powershell", "python", "ruby", "rust",
  "scss", "shell", "sql", "swift", "toml", "tsx", "typescript", "xml", "yaml",
];

export function CodeBar() {
  let editor: Editor | undefined;
  const select = h("select", { className: "nb-select", title: "Language" });
  for (const l of LANGUAGES) select.append(h("option", { value: l, textContent: l || "Plain text" }));
  select.addEventListener("change", () => editor?.chain().focus().updateAttributes("codeBlock", { language: select.value || null }).run());
  const copy = button("Copy", "Copy the code", () => {
    if (!editor) return;
    const { $from } = editor.state.selection;
    void navigator.clipboard.writeText($from.parent.textContent);
  });
  const el = h("div", { className: "nbar code-bar" }, select, copy);
  return BubbleMenu.configure({
    pluginKey: new PluginKey("codeBar"),
    element: el,
    options: { placement: "top-end", offset: { mainAxis: -32, crossAxis: -8 }, flip: false },
    getReferencedVirtualElement: () => {
      const dom = editor && ancestorDom(editor, "codeBlock");
      return dom ? { getBoundingClientRect: () => dom.getBoundingClientRect() } : null;
    },
    shouldShow: ({ editor: e }) => {
      editor = e;
      if (!e.isEditable || !e.isActive("codeBlock")) return false;
      select.value = (e.getAttributes("codeBlock").language as string) ?? "";
      return true;
    },
  });
}

/** Placeholders per block type, on the line being edited. */
export function placeholderText({ node, editor, pos }: { node: { type: { name: string }; attrs: Record<string, unknown> }; editor: Editor; pos: number }) {
  if (node.type.name === "heading") {
    if (pos === 0 && node.attrs.level === 1) return "Untitled";
    return `Heading ${node.attrs.level}`;
  }
  if (node.type.name === "detailsSummary") return "Toggle";
  if (editor.isActive("taskList")) return "To-do";
  if (editor.isActive("bulletList") || editor.isActive("orderedList")) return "List";
  if (editor.isActive("callout")) return "Type something…";
  if (editor.isActive("blockquote")) return "Quote";
  return "Type '/' for commands, '[[' to link a file";
}
