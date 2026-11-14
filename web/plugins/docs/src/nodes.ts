// Nodes the editor needs beyond TipTap's (doc 07): raw Markdown kept
// verbatim, workspace images, mentions and dates, math, embeds, bookmarks and
// columns. Each one has a Markdown representation in stilla-docmodel.

import { InputRule, Mark, Node, mergeAttributes, nodeInputRule, type Editor } from "@tiptap/core";
import { TextSelection } from "@tiptap/pm/state";
import Image from "@tiptap/extension-image";
import type { Sdk } from "@stilla/sdk";
import katex from "katex";

/** A block of Markdown the editor has no node for (frontmatter, footnotes,
 * HTML…): shown as source, saved as it was. */
export const RawBlock = Node.create({
  name: "rawBlock",
  group: "block",
  atom: true,
  addAttributes: () => ({ source: { default: "" } }),
  parseHTML: () => [{ tag: "pre[data-raw]" }],
  renderHTML: ({ node, HTMLAttributes }) => [
    "pre",
    mergeAttributes(HTMLAttributes, { "data-raw": "", class: "raw-block", title: "Kept as written" }),
    node.attrs.source,
  ],
});

export const RawInline = Node.create({
  name: "rawInline",
  group: "inline",
  inline: true,
  atom: true,
  addAttributes: () => ({ source: { default: "" } }),
  parseHTML: () => [{ tag: "code[data-raw]" }],
  renderHTML: ({ node, HTMLAttributes }) => [
    "code",
    mergeAttributes(HTMLAttributes, { "data-raw": "", class: "raw-inline" }),
    node.attrs.source,
  ],
});

// ---------------------------------------------------------------------------
// @mentions and @today: links with `mention:` / `date:` schemes in Markdown.

export const Mention = Mark.create({
  name: "mention",
  inclusive: false,
  addAttributes: () => ({
    id: {
      default: null,
      parseHTML: (el) => el.getAttribute("data-id"),
      renderHTML: (attrs) => ({ "data-id": attrs.id }),
    },
  }),
  parseHTML: () => [{ tag: "span[data-mention]" }],
  renderHTML: ({ HTMLAttributes }) => [
    "span",
    mergeAttributes(HTMLAttributes, { "data-mention": "", class: "mention" }),
    0,
  ],
});

export const DateMention = Mark.create({
  name: "date",
  inclusive: false,
  addAttributes: () => ({
    date: {
      default: null,
      parseHTML: (el) => el.getAttribute("data-date"),
      renderHTML: (attrs) => ({ "data-date": attrs.date }),
    },
  }),
  parseHTML: () => [{ tag: "span[data-date]" }],
  renderHTML: ({ HTMLAttributes }) => [
    "span",
    mergeAttributes(HTMLAttributes, { "data-date": "", class: "date-mention" }),
    0,
  ],
});

// ---------------------------------------------------------------------------
// Math

function drawMath(el: HTMLElement, latex: string, display: boolean) {
  el.replaceChildren();
  el.title = latex || "Math";
  try {
    katex.render(latex || "\\ldots", el, {
      displayMode: display,
      throwOnError: false,
      strict: "ignore",
      trust: false,
    });
  } catch {
    el.textContent = latex;
  }
}

/** The next math or bookmark node this editor creates opens for editing
 * (a local flag, not an attribute: it must not reach other editors). */
let editNext = false;
export function editNextNode() {
  editNext = true;
}
function takeEditNext() {
  const v = editNext;
  editNext = false;
  return v;
}

/** Put the caret right after the node at `pos` and focus the editor. */
function caretAfter(editor: Editor, pos: number | undefined) {
  if (pos === undefined) return editor.commands.focus();
  const node = editor.state.doc.nodeAt(pos);
  const after = pos + (node?.nodeSize ?? 1);
  const sel = node?.isInline
    ? TextSelection.create(editor.state.doc, after)
    : TextSelection.near(editor.state.doc.resolve(Math.min(after, editor.state.doc.content.size)));
  editor.view.dispatch(editor.state.tr.setSelection(sel));
  editor.view.focus();
}

/** Edit the LaTeX in a small panel under the formula, which redraws as you
 * type. Enter commits (Shift+Enter: new line in a block), Esc cancels; a
 * formula left empty is removed. */
function editMath(
  editor: Editor,
  getPos: () => number | undefined,
  node: { attrs: Record<string, unknown> },
  dom: HTMLElement,
  display: boolean,
) {
  if (dom.dataset.editing === "1" || !editor.isEditable) return;
  dom.dataset.editing = "1";
  dom.classList.add("math-editing");
  const original = (node.attrs.latex as string) ?? "";
  const panel = document.createElement("div");
  panel.className = "math-panel";
  const field = document.createElement("textarea");
  field.className = "math-input";
  field.value = original;
  field.rows = display ? Math.max(2, original.split("\n").length) : 1;
  field.placeholder = display ? "\\int_0^1 x^2\\,dx = \\tfrac13" : "x^2 + y^2 = r^2";
  field.spellcheck = false;
  const bar = document.createElement("div");
  bar.className = "math-panel-bar";
  const hint = document.createElement("span");
  hint.textContent = display ? "LaTeX · Shift+Enter new line" : "LaTeX";
  const done = document.createElement("button");
  done.type = "button";
  done.textContent = "Done ↵";
  bar.append(hint, done);
  panel.append(field, bar);
  document.body.append(panel);
  const place = () => {
    const r = dom.getBoundingClientRect();
    const width = display ? Math.max(320, r.width) : 340;
    panel.style.width = `${width}px`;
    panel.style.left = `${Math.max(8, Math.min(window.innerWidth - width - 8, r.left + window.scrollX))}px`;
    panel.style.top = `${r.bottom + window.scrollY + 6}px`;
  };
  place();
  const grow = () => {
    field.style.height = "auto";
    field.style.height = `${field.scrollHeight}px`;
  };
  grow();
  field.focus();
  field.setSelectionRange(field.value.length, field.value.length);
  const live = () => {
    drawMath(dom, field.value, display);
    grow();
    place();
  };
  field.addEventListener("input", live);
  let finished = false;
  const finish = (commit: boolean, moveOut = true) => {
    if (finished) return;
    finished = true;
    delete dom.dataset.editing;
    dom.classList.remove("math-editing");
    panel.remove();
    window.removeEventListener("scroll", place, true);
    const latex = commit ? field.value.trim() : original;
    const pos = getPos();
    if (pos === undefined) return;
    if (!latex) {
      // Nothing to show: drop the formula.
      editor.view.dispatch(editor.state.tr.delete(pos, pos + 1));
      editor.view.focus();
      return;
    }
    if (latex !== original) {
      editor.view.dispatch(editor.state.tr.setNodeMarkup(pos, undefined, { latex }));
    } else {
      drawMath(dom, latex, display);
    }
    if (moveOut) caretAfter(editor, pos);
  };
  window.addEventListener("scroll", place, true);
  field.addEventListener("keydown", (ev) => {
    ev.stopPropagation();
    if (ev.key === "Enter" && !(display && ev.shiftKey)) {
      ev.preventDefault();
      finish(true);
    } else if (ev.key === "Escape") {
      ev.preventDefault();
      finish(false);
    } else if (!display && ev.key === "ArrowRight" && field.selectionStart === field.value.length) {
      ev.preventDefault();
      finish(true);
    }
  });
  done.addEventListener("mousedown", (e) => e.preventDefault());
  done.addEventListener("click", () => finish(true));
  field.addEventListener("blur", () => finish(true, false));
}

function mathView(display: boolean) {
  const name = display ? "mathBlock" : "mathInline";
  return ({ node, editor, getPos }: { node: { attrs: Record<string, unknown>; type: { name: string } }; editor: Editor; getPos: () => number | undefined }) => {
    const dom = document.createElement(display ? "div" : "span");
    dom.className = display ? "math-block" : "math-inline";
    dom.contentEditable = "false";
    let current = node;
    drawMath(dom, (node.attrs.latex as string) ?? "", display);
    dom.addEventListener("mousedown", (e) => {
      if (dom.dataset.editing === "1") e.preventDefault();
    });
    dom.addEventListener("click", (e) => {
      e.preventDefault();
      e.stopPropagation();
      editMath(editor, getPos, current, dom, display);
    });
    if (takeEditNext()) {
      // Just inserted: ask for the formula right away.
      queueMicrotask(() => {
        if (dom.isConnected && (getPos() !== undefined)) editMath(editor, getPos, current, dom, display);
      });
    }
    return {
      dom,
      // While the panel is open, the node keeps its own events.
      stopEvent: (e: Event) => dom.dataset.editing === "1" && e.type !== "mousedown",
      ignoreMutation: () => true,
      selectNode: () => dom.classList.add("ProseMirror-selectednode"),
      deselectNode: () => dom.classList.remove("ProseMirror-selectednode"),
      update: (updated: typeof node) => {
        if (updated.type.name !== name) return false;
        current = updated;
        if (dom.dataset.editing === "1") return true;
        drawMath(dom, (updated.attrs.latex as string) ?? "", display);
        return true;
      },
    };
  };
}

export const MathInline = Node.create({
  name: "mathInline",
  group: "inline",
  inline: true,
  atom: true,
  selectable: true,
  addAttributes: () => ({ latex: { default: "" } }),
  parseHTML: () => [{ tag: "span[data-math]" }],
  renderHTML: ({ node, HTMLAttributes }) => [
    "span",
    mergeAttributes(HTMLAttributes, { "data-math": "", class: "math-inline" }),
    node.attrs.latex,
  ],
  addNodeView() {
    return mathView(false) as never;
  },
  // $x^2$ while typing becomes a formula.
  addInputRules() {
    return [
      new InputRule({
        find: /(?:^|[^\\$\w])(\$([^$\s](?:[^$]*[^$\s])?)\$)$/,
        handler: ({ state, range, match }) => {
          // The closing $ is being typed: it is not in the document yet.
          const from = range.from + match[0].lastIndexOf(match[1]!);
          state.tr.replaceWith(from, range.to, this.type.create({ latex: match[2] }));
        },
      }),
    ];
  },
});

export const MathBlock = Node.create({
  name: "mathBlock",
  group: "block",
  atom: true,
  addAttributes: () => ({ latex: { default: "" } }),
  parseHTML: () => [{ tag: "div[data-math-block]" }],
  renderHTML: ({ node, HTMLAttributes }) => [
    "div",
    mergeAttributes(HTMLAttributes, { "data-math-block": "", class: "math-block" }),
    node.attrs.latex,
  ],
  addNodeView() {
    return mathView(true) as never;
  },
  // $$ then space starts an equation block.
  addInputRules() {
    return [
      nodeInputRule({
        find: /^\$\$\s$/,
        type: this.type,
        getAttributes: () => {
          editNextNode();
          return { latex: "" };
        },
      }),
    ];
  },
});

// ---------------------------------------------------------------------------
// Workspace paths and media

export function joinPath(dir: string, rel: string): string {
  const parts = (dir === "/" ? [] : dir.split("/").filter(Boolean)).slice();
  for (const seg of rel.split("/")) {
    if (seg === "" || seg === ".") continue;
    if (seg === "..") parts.pop();
    else parts.push(seg);
  }
  return "/" + parts.map(decodeURIComponent).join("/");
}

export function rawSrc(sdk: Sdk, dir: string, src: string): string {
  if (!src || /^(https?:|data:|blob:)/.test(src)) return src;
  if (src.startsWith("stilla://")) return "";
  const path = src.startsWith("/") ? joinPath("/", src) : joinPath(dir, src);
  return sdk.client.rawUrl(path);
}

/** An image whose `src` is relative to the document (Markdown style) or a
 * workspace path is shown from the workspace. */
export function StillaImage(sdk: Sdk, dir: string) {
  return Image.extend({
    addNodeView() {
      return ({ node }) => {
        const img = document.createElement("img");
        const set = (n: typeof node) => {
          img.src = rawSrc(sdk, dir, n.attrs.src as string);
          img.alt = (n.attrs.alt as string) ?? "";
          if (n.attrs.title) img.title = n.attrs.title as string;
        };
        set(node);
        return {
          dom: img,
          update: (n) => {
            if (n.type.name !== "image") return false;
            set(n);
            return true;
          },
        };
      };
    },
  }).configure({ inline: true, allowBase64: false });
}

/** Video and audio from the workspace (Markdown: `<video src="…" controls>`). */
export function Media(sdk: Sdk, dir: string) {
  return Node.create({
    name: "embed",
    group: "block",
    atom: true,
    addAttributes: () => ({
      kind: { default: "video" },
      src: { default: "" },
      title: { default: null },
    }),
    parseHTML: () => [
      { tag: "video", getAttrs: () => ({ kind: "video" }) },
      { tag: "audio", getAttrs: () => ({ kind: "audio" }) },
    ],
    renderHTML: ({ node, HTMLAttributes }) => {
      const kind = (node.attrs.kind as string) === "audio" ? "audio" : "video";
      return [
        kind,
        mergeAttributes(HTMLAttributes, {
          src: node.attrs.src,
          title: node.attrs.title ?? null,
          controls: "",
          "data-embed": kind,
        }),
      ];
    },
    addNodeView() {
      return ({ node }) => {
        const kind = (node.attrs.kind as string) === "audio" ? "audio" : "video";
        const el = document.createElement(kind) as HTMLMediaElement;
        el.controls = true;
        el.className = `embed-media embed-${kind}`;
        const set = (n: typeof node) => {
          el.src = rawSrc(sdk, dir, (n.attrs.src as string) ?? "");
          if (n.attrs.title) el.title = n.attrs.title as string;
        };
        set(node);
        return {
          dom: el,
          update: (n) => {
            if (n.type.name !== "embed") return false;
            set(n);
            return true;
          },
        };
      };
    },
  });
}

// ---------------------------------------------------------------------------
// Embeds of other Stilla files, attachments and bookmarks

export function StillaFileCard(sdk: Sdk) {
  return Node.create({
    name: "stillaFile",
    group: "block",
    atom: true,
    addAttributes: () => ({ id: { default: "" }, title: { default: "" } }),
    parseHTML: () => [{ tag: "div[data-stilla-file]" }],
    renderHTML: ({ node, HTMLAttributes }) => [
      "div",
      mergeAttributes(HTMLAttributes, {
        "data-stilla-file": node.attrs.id,
        class: "stilla-file-card",
      }),
      node.attrs.title,
    ],
    addNodeView() {
      return ({ node }) => {
        const dom = document.createElement("div");
        dom.className = "stilla-file-card";
        dom.contentEditable = "false";
        const icon = document.createElement("span");
        icon.className = "card-icon";
        icon.textContent = "📄";
        const text = document.createElement("span");
        text.className = "card-text";
        const title = document.createElement("span");
        title.className = "card-title";
        title.textContent = (node.attrs.title as string) || "Stilla file";
        const path = document.createElement("span");
        path.className = "card-hint";
        text.append(title, path);
        dom.append(icon, text);
        const id = node.attrs.id as string;
        if (id) {
          void sdk.client
            .json<{ path: string; name: string }>(`/api/fs/resolve?id=${encodeURIComponent(id)}`)
            .then((m) => {
              path.textContent = m.path;
              dom.onclick = (e) => {
                e.preventDefault();
                sdk.navigate("/f" + m.path.split("/").map(encodeURIComponent).join("/"));
              };
            })
            .catch(() => {
              path.textContent = "Missing file";
            });
        }
        return { dom };
      };
    },
  });
}

export function FileAttachment(sdk: Sdk, dir: string) {
  return Node.create({
    name: "fileAttachment",
    group: "block",
    atom: true,
    addAttributes: () => ({ src: { default: "" }, name: { default: "" } }),
    parseHTML: () => [{ tag: "div[data-attachment]" }],
    renderHTML: ({ node, HTMLAttributes }) => [
      "div",
      mergeAttributes(HTMLAttributes, { "data-attachment": node.attrs.src, class: "file-card" }),
      node.attrs.name,
    ],
    addNodeView() {
      return ({ node }) => {
        const dom = document.createElement("a");
        dom.className = "file-card";
        dom.contentEditable = "false";
        const icon = document.createElement("span");
        icon.className = "card-icon";
        icon.textContent = "📎";
        const text = document.createElement("span");
        text.className = "card-text";
        const name = document.createElement("span");
        name.className = "card-title";
        name.textContent = (node.attrs.name as string) || (node.attrs.src as string) || "Attachment";
        text.append(name);
        dom.append(icon, text);
        dom.href = rawSrc(sdk, dir, (node.attrs.src as string) ?? "");
        dom.download = "";
        dom.target = "_blank";
        dom.rel = "noopener";
        return { dom };
      };
    },
  });
}

function hostOf(url: string) {
  try {
    return new URL(url).host;
  } catch {
    return url;
  }
}

/** A link written without a scheme gets https://. */
function normalizeUrl(raw: string) {
  const url = raw.trim();
  if (!url) return "";
  if (/^[a-z][a-z0-9+.-]*:/i.test(url)) return url;
  return `https://${url.replace(/^\/+/, "")}`;
}

export const Bookmark = Node.create({
  name: "bookmark",
  group: "block",
  atom: true,
  addAttributes: () => ({ url: { default: "" }, title: { default: "" } }),
  parseHTML: () => [{ tag: "div[data-bookmark]" }],
  renderHTML: ({ node, HTMLAttributes }) => [
    "div",
    mergeAttributes(HTMLAttributes, { "data-bookmark": node.attrs.url, class: "bookmark-card" }),
    ["a", { href: node.attrs.url, target: "_blank", rel: "noopener" }, node.attrs.title],
  ],
  addNodeView() {
    return ({ node, editor, getPos }) => {
      const dom = document.createElement("div");
      dom.className = "bookmark-node";
      dom.contentEditable = "false";
      let current = node;
      let editing = false;

      const card = () => {
        const url = (current.attrs.url as string) ?? "";
        const a = document.createElement("a");
        a.className = "bookmark-card";
        a.href = url;
        a.target = "_blank";
        a.rel = "noopener";
        const icon = document.createElement("span");
        icon.className = "card-icon";
        icon.textContent = "🔖";
        const text = document.createElement("span");
        text.className = "card-text";
        const title = document.createElement("span");
        title.className = "card-title";
        title.textContent = (current.attrs.title as string) || url;
        const hint = document.createElement("span");
        hint.className = "card-hint";
        hint.textContent = hostOf(url);
        text.append(title, hint);
        a.append(icon, text);
        if (editor.isEditable) {
          const pen = document.createElement("button");
          pen.type = "button";
          pen.className = "card-edit";
          pen.title = "Edit link";
          pen.textContent = "✎";
          pen.addEventListener("click", (e) => {
            e.preventDefault();
            e.stopPropagation();
            form();
          });
          a.append(pen);
        }
        dom.replaceChildren(a);
      };

      // The link asked for in place: Enter saves, Esc cancels (an empty new
      // card goes away).
      const form = () => {
        editing = true;
        const box = document.createElement("form");
        box.className = "bookmark-form";
        box.noValidate = true;
        const icon = document.createElement("span");
        icon.className = "card-icon";
        icon.textContent = "🔖";
        const url = document.createElement("input");
        // Plain text: "example.org" is fine here (https:// is added), and a
        // url input would refuse to submit it.
        url.type = "text";
        url.inputMode = "url";
        url.placeholder = "Paste a link, e.g. https://example.com";
        url.value = (current.attrs.url as string) ?? "";
        url.className = "bookmark-input";
        const title = document.createElement("input");
        title.type = "text";
        title.placeholder = "Title (optional)";
        title.value = (current.attrs.title as string) ?? "";
        title.className = "bookmark-input bookmark-title";
        const save = document.createElement("button");
        save.type = "submit";
        save.textContent = "Add";
        save.className = "bookmark-save";
        box.append(icon, url, title, save);
        dom.replaceChildren(box);
        url.focus();
        url.select();
        let finished = false;
        const finish = (commit: boolean) => {
          if (finished) return;
          finished = true;
          editing = false;
          const pos = getPos();
          const href = normalizeUrl(url.value);
          if (pos === undefined) return;
          if (commit && href) {
            const name = title.value.trim() || ((current.attrs.url as string) === href ? (current.attrs.title as string) : "") || hostOf(href);
            editor.view.dispatch(editor.state.tr.setNodeMarkup(pos, undefined, { url: href, title: name }));
            caretAfter(editor, pos);
            card();
          } else if (!(current.attrs.url as string)) {
            editor.view.dispatch(editor.state.tr.delete(pos, pos + current.nodeSize));
            editor.view.focus();
          } else {
            show();
            caretAfter(editor, pos);
          }
        };
        box.addEventListener("submit", (e) => {
          e.preventDefault();
          finish(true);
        });
        box.addEventListener("keydown", (e) => {
          e.stopPropagation();
          if (e.key === "Escape") {
            e.preventDefault();
            finish(false);
          }
        });
        // Leaving both fields saves what is there.
        box.addEventListener("focusout", (e) => {
          if (!box.contains(e.relatedTarget as globalThis.Node | null)) finish(true);
        });
      };

      // A card with no link yet (being added elsewhere, or abandoned).
      const empty = () => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "bookmark-empty";
        b.textContent = "🔖  Add a link…";
        b.addEventListener("click", (e) => {
          e.preventDefault();
          if (editor.isEditable) form();
        });
        dom.replaceChildren(b);
      };
      const show = () => ((current.attrs.url as string) ? card() : empty());
      show();
      if (takeEditNext()) queueMicrotask(() => (dom.isConnected ? form() : undefined));
      return {
        dom,
        stopEvent: () => editing,
        ignoreMutation: () => true,
        update: (n) => {
          if (n.type.name !== "bookmark") return false;
          current = n;
          if (!editing) show();
          return true;
        },
      };
    };
  },
});

// ---------------------------------------------------------------------------
// Columns: <div data-columns> / <div data-column> in Markdown.

export const Columns = Node.create({
  name: "columns",
  group: "block",
  content: "column+",
  defining: true,
  parseHTML: () => [{ tag: "div[data-columns]" }],
  renderHTML: ({ HTMLAttributes }) => [
    "div",
    mergeAttributes(HTMLAttributes, { "data-columns": "", class: "columns" }),
    ["div", { class: "columns-inner" }, 0],
  ],
  addNodeView() {
    return ({ node, editor, getPos }) => {
      const dom = document.createElement("div");
      dom.className = "columns";
      const inner = document.createElement("div");
      inner.className = "columns-inner";
      dom.append(inner);
      const add = document.createElement("button");
      add.type = "button";
      add.className = "column-add";
      add.title = "Add a column";
      add.textContent = "＋";
      add.contentEditable = "false";
      add.addEventListener("mousedown", (e) => e.preventDefault());
      add.addEventListener("click", (e) => {
        e.preventDefault();
        const pos = getPos();
        if (pos === undefined) return;
        const after = pos + node.nodeSize - 1;
        editor
          .chain()
          .focus()
          .insertContentAt(after, { type: "column", content: [{ type: "paragraph" }] })
          .run();
      });
      dom.append(add);
      return {
        dom,
        contentDOM: inner,
        update: (n) => n.type.name === "columns",
        ignoreMutation: (m) => m.target === add || add.contains(m.target as globalThis.Node),
      };
    };
  },
});

export const Column = Node.create({
  name: "column",
  content: "block+",
  defining: true,
  parseHTML: () => [{ tag: "div[data-column]" }],
  renderHTML: ({ HTMLAttributes }) => [
    "div",
    mergeAttributes(HTMLAttributes, { "data-column": "", class: "column" }),
    0,
  ],
  addNodeView() {
    return ({ node, editor, getPos }) => {
      const dom = document.createElement("div");
      dom.className = "column";
      const content = document.createElement("div");
      content.className = "column-content";
      dom.append(content);
      const del = document.createElement("button");
      del.type = "button";
      del.className = "column-delete";
      del.title = "Remove this column";
      del.textContent = "×";
      del.contentEditable = "false";
      del.addEventListener("mousedown", (e) => e.preventDefault());
      del.addEventListener("click", (e) => {
        e.preventDefault();
        const pos = getPos();
        if (pos === undefined) return;
        const parent = editor.state.doc.resolve(pos).parent;
        if (parent.childCount <= 1) {
          // The last column takes the block with it.
          editor
            .chain()
            .focus()
            .deleteRange({ from: pos - 1, to: pos + node.nodeSize + 1 })
            .run();
        } else {
          editor.chain().focus().deleteRange({ from: pos, to: pos + node.nodeSize }).run();
        }
      });
      dom.append(del);
      return {
        dom,
        contentDOM: content,
        update: (n) => n.type.name === "column",
        ignoreMutation: (m) => m.target === del || del.contains(m.target as globalThis.Node),
      };
    };
  },
});
