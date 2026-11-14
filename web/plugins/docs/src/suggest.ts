// The `/` command menu and `[[` file links (doc 07), on TipTap's suggestion
// utility, with a small popup of our own.

import { Extension, type Editor, type Range } from "@tiptap/core";
import Suggestion, { type SuggestionProps, type SuggestionKeyDownProps } from "@tiptap/suggestion";
import { PluginKey } from "@tiptap/pm/state";
import type { Sdk } from "@stilla/sdk";
import { TEMPLATES } from "./diagrams";
import { editNextNode } from "./nodes";

export interface Item {
  title: string;
  hint?: string;
  /** Extra words the filter matches ("todo" finds "To-do list"). */
  keywords?: string;
  icon?: string;
  run: (editor: Editor, range: Range) => void;
}

/** A floating list under the caret; ↑ ↓ Enter Esc. */
function popup() {
  let el: HTMLDivElement | undefined;
  let items: Item[] = [];
  let active = 0;
  let pick: (item: Item) => void = () => {};
  const draw = () => {
    if (!el) return;
    el.replaceChildren(
      ...(items.length
        ? items.map((item, i) => {
            const row = document.createElement("button");
            row.type = "button";
            row.className = "suggest-item" + (i === active ? " active" : "");
            const icon = document.createElement("span");
            icon.className = "suggest-icon";
            icon.textContent = item.icon ?? "";
            const text = document.createElement("span");
            text.className = "suggest-text";
            const title = document.createElement("span");
            title.textContent = item.title;
            text.append(title);
            if (item.hint) {
              const hint = document.createElement("span");
              hint.className = "suggest-hint";
              hint.textContent = item.hint;
              text.append(hint);
            }
            row.append(icon, text);
            row.onmousedown = (e) => {
              e.preventDefault();
              pick(item);
            };
            row.onmousemove = () => {
              if (active !== i) {
                active = i;
                draw();
              }
            };
            return row;
          })
        : [Object.assign(document.createElement("div"), { className: "suggest-empty", textContent: "No matches" })]),
    );
    el.querySelector(".active")?.scrollIntoView({ block: "nearest" });
  };
  const place = (rect: DOMRect | null | undefined) => {
    if (!el || !rect) return;
    const below = rect.bottom + 6;
    const height = el.offsetHeight || 280;
    const top = below + height > window.innerHeight ? Math.max(8, rect.top - height - 6) : below;
    el.style.left = `${Math.min(rect.left, window.innerWidth - 300)}px`;
    el.style.top = `${top}px`;
  };
  return {
    onStart(props: SuggestionProps<Item>) {
      el = document.createElement("div");
      el.className = "suggest";
      document.body.append(el);
      this.onUpdate(props);
    },
    onUpdate(props: SuggestionProps<Item>) {
      items = props.items;
      active = Math.min(active, Math.max(0, items.length - 1));
      pick = (item) => props.command(item);
      draw();
      place(props.clientRect?.());
    },
    onKeyDown({ event }: SuggestionKeyDownProps) {
      if (event.key === "ArrowDown") {
        active = (active + 1) % Math.max(1, items.length);
        draw();
        return true;
      }
      if (event.key === "ArrowUp") {
        active = (active - 1 + items.length) % Math.max(1, items.length);
        draw();
        return true;
      }
      if (event.key === "Enter" || event.key === "Tab") {
        const item = items[active];
        if (item) pick(item);
        return !!item;
      }
      if (event.key === "Escape") {
        el?.remove();
        el = undefined;
        return true;
      }
      return false;
    },
    onExit() {
      el?.remove();
      el = undefined;
      active = 0;
    },
  };
}

const block = (fn: (e: Editor) => unknown) => (editor: Editor, range: Range) => {
  editor.chain().focus().deleteRange(range).run();
  fn(editor);
};

export interface CommandHooks {
  image: (editor: Editor) => void;
  media: (editor: Editor, kind: "video" | "audio") => void;
  file: (editor: Editor) => void;
  embed: (editor: Editor) => void;
}

export function commands(hooks: CommandHooks): Item[] {
  return [
    { title: "Text", icon: "¶", hint: "Plain paragraph", run: block((e) => e.chain().focus().setParagraph().run()) },
    { title: "Heading 1", icon: "H1", hint: "Big section heading", run: block((e) => e.chain().focus().toggleHeading({ level: 1 }).run()) },
    { title: "Heading 2", icon: "H2", hint: "Medium heading", run: block((e) => e.chain().focus().toggleHeading({ level: 2 }).run()) },
    { title: "Heading 3", icon: "H3", hint: "Small heading", run: block((e) => e.chain().focus().toggleHeading({ level: 3 }).run()) },
    { title: "Bulleted list", icon: "•", keywords: "ul bullet unordered", run: block((e) => e.chain().focus().toggleBulletList().run()) },
    { title: "Numbered list", icon: "1.", keywords: "ol ordered number", run: block((e) => e.chain().focus().toggleOrderedList().run()) },
    { title: "To-do list", icon: "☐", hint: "Track tasks", keywords: "todo task checkbox check", run: block((e) => e.chain().focus().toggleTaskList().run()) },
    { title: "Quote", icon: "“", keywords: "blockquote citation", run: block((e) => e.chain().focus().toggleBlockquote().run()) },
    { title: "Callout", icon: "💡", hint: "Make it stand out", keywords: "note tip warning alert", run: block((e) => e.chain().focus().setCallout().run()) },
    { title: "Toggle", icon: "▸", hint: "Hide content inside", keywords: "details collapse fold", run: block((e) => e.chain().focus().setDetails().updateAttributes("details", { open: true }).run()) },
    { title: "Code", icon: "</>", hint: "Code block", keywords: "pre snippet", run: block((e) => e.chain().focus().toggleCodeBlock().run()) },
    {
      title: "Plot",
      icon: "📈",
      hint: "Functions of x, with sliders",
      keywords: "graph function equation math xy axis curve sin",
      run: block((e) =>
        e.chain()
          .focus()
          .insertContent({ type: "codeBlock", attrs: { language: "plot" }, content: [{ type: "text", text: TEMPLATES.plot }] })
          .run(),
      ),
    },
    {
      title: "Chart",
      icon: "📊",
      hint: "Bar, line, area, pie or scatter",
      keywords: "chart bar line pie area scatter data graph",
      run: block((e) =>
        e.chain()
          .focus()
          .insertContent({ type: "codeBlock", attrs: { language: "chart" }, content: [{ type: "text", text: TEMPLATES.chart }] })
          .run(),
      ),
    },
    {
      title: "Class diagram",
      icon: "🧩",
      hint: "UML classes, interfaces, relations",
      keywords: "uml class diagram object oriented",
      run: block((e) =>
        e.chain()
          .focus()
          .insertContent({ type: "codeBlock", attrs: { language: "mermaid" }, content: [{ type: "text", text: TEMPLATES.classDiagram }] })
          .run(),
      ),
    },
    {
      title: "Use case diagram",
      icon: "🧍",
      hint: "UML actors and use cases",
      keywords: "uml use case actor scenario",
      run: block((e) =>
        e.chain()
          .focus()
          .insertContent({ type: "codeBlock", attrs: { language: "usecase" }, content: [{ type: "text", text: TEMPLATES.usecase }] })
          .run(),
      ),
    },
    {
      title: "Mermaid diagram",
      icon: "◇",
      hint: "Flowchart from text",
      keywords: "diagram graph flowchart sequence mermaid",
      run: block((e) =>
        e.chain()
          .focus()
          .insertContent({
            type: "codeBlock",
            attrs: { language: "mermaid" },
            content: [{ type: "text", text: "graph TD\n  A[Start] --> B[Done]" }],
          })
          .run(),
      ),
    },
    {
      title: "Math",
      icon: "∑",
      hint: "An equation on its own line",
      keywords: "latex katex equation formula",
      run: block((e) => {
        editNextNode();
        e.chain().focus().insertContent({ type: "mathBlock", attrs: { latex: "" } }).run();
      }),
    },
    {
      title: "Inline math",
      icon: "𝑥",
      hint: "An equation in the text (or type $…$)",
      keywords: "latex katex equation formula inline",
      run: (e, range) => {
        editNextNode();
        e.chain().focus().deleteRange(range).insertContent({ type: "mathInline", attrs: { latex: "" } }).run();
      },
    },
    {
      title: "Two columns",
      icon: "▥",
      hint: "Side by side",
      keywords: "columns layout grid side",
      run: block((e) =>
        e.chain()
          .focus()
          .insertContent({
            type: "columns",
            content: [
              { type: "column", content: [{ type: "paragraph" }] },
              { type: "column", content: [{ type: "paragraph" }] },
            ],
          })
          .run(),
      ),
    },
    { title: "Table", icon: "▦", hint: "3 × 3", run: block((e) => e.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run()) },
    { title: "Divider", icon: "—", keywords: "hr rule line separator", run: block((e) => e.chain().focus().setHorizontalRule().run()) },
    { title: "Image", icon: "🖼", hint: "Upload next to this document", run: block((e) => hooks.image(e)) },
    { title: "Video", icon: "🎬", hint: "Upload a video", keywords: "movie mp4", run: block((e) => hooks.media(e, "video")) },
    { title: "Audio", icon: "🎧", hint: "Upload an audio file", keywords: "sound mp3", run: block((e) => hooks.media(e, "audio")) },
    { title: "File", icon: "📎", hint: "Attach any file", keywords: "attachment pdf zip download", run: block((e) => hooks.file(e)) },
    {
      title: "Bookmark",
      icon: "🔖",
      hint: "A link shown as a card",
      keywords: "link card url web",
      run: block((e) => {
        // An empty card asks for its link in place.
        editNextNode();
        e.chain().focus().insertContent({ type: "bookmark", attrs: { url: "", title: "" } }).run();
      }),
    },
    {
      title: "Embed a Stilla file",
      icon: "▤",
      hint: "A live card for another file",
      keywords: "preview stilla embed",
      run: block((e) => hooks.embed(e)),
    },
    {
      title: "Link to a file",
      icon: "↗",
      hint: "Or type [[",
      run: (e, range) => e.chain().focus().deleteRange(range).insertContent("[[").run(),
    },
  ];
}


// ---------------------------------------------------------------------------
// @mentions and dates

function isoDate(d: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

function dateLabel(d: Date): string {
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
}

function day(offset: number): Date {
  const d = new Date();
  d.setDate(d.getDate() + offset);
  return d;
}

/** `@` → people in the workspace, and `@today` (plus yesterday/tomorrow). */
export function Mentions(sdk: Sdk) {
  return Extension.create({
    name: "mentions",
    addProseMirrorPlugins() {
      return [
        Suggestion<Item>({
          pluginKey: new PluginKey("mentions"),
          editor: this.editor,
          char: "@",
          allowSpaces: false,
          startOfLine: false,
          items: async ({ query }) => {
            const q = query.trim().toLowerCase();
            const dates: Item[] = [
              { title: "Today", hint: dateLabel(day(0)), icon: "📅", keywords: "today", run: dateRun(day(0)) },
              { title: "Tomorrow", hint: dateLabel(day(1)), icon: "📅", keywords: "tomorrow", run: dateRun(day(1)) },
              { title: "Yesterday", hint: dateLabel(day(-1)), icon: "📅", keywords: "yesterday", run: dateRun(day(-1)) },
            ].filter((i) => !q || `${i.title} ${i.keywords ?? ""}`.toLowerCase().includes(q));
            let people: Item[] = [];
            try {
              const { members } = await sdk.client.members();
              people = members
                .filter((m) => !q || `${m.name} ${m.email}`.toLowerCase().includes(q))
                .slice(0, 8)
                .map((m) => ({
                  title: m.name,
                  hint: m.email,
                  icon: "👤",
                  keywords: m.email,
                  run: (editor, range) => {
                    editor
                      .chain()
                      .focus()
                      .deleteRange(range)
                      .insertContent([
                        { type: "text", text: `@${m.name}`, marks: [{ type: "mention", attrs: { id: m.id } }] },
                        { type: "text", text: " " },
                      ])
                      .run();
                  },
                }));
            } catch {
              // No people list: dates still work.
            }
            return [...dates, ...people].slice(0, 10);
          },
          command: ({ editor, range, props }) => props.run(editor, range),
          render: popup,
        }),
      ];
    },
  });
}

function dateRun(d: Date): (editor: Editor, range: Range) => void {
  const iso = isoDate(d);
  const label = dateLabel(d);
  return (editor, range) => {
    editor
      .chain()
      .focus()
      .deleteRange(range)
      .insertContent([
        { type: "text", text: label, marks: [{ type: "date", attrs: { date: iso } }] },
        { type: "text", text: " " },
      ])
      .run();
  };
}

export function SlashMenu(items: () => Item[]) {
  return Extension.create({
    name: "slashMenu",
    addProseMirrorPlugins() {
      return [
        Suggestion<Item>({
          pluginKey: new PluginKey("slash"),
          editor: this.editor,
          char: "/",
          allowSpaces: false,
          items: ({ query }) => {
            const q = query.toLowerCase();
            return items().filter((i) => `${i.title} ${i.hint ?? ""} ${i.keywords ?? ""}`.toLowerCase().includes(q));
          },
          command: ({ editor, range, props }) => props.run(editor, range),
          render: popup,
        }),
      ];
    },
  });
}

/** `[[` → search the workspace → a link to the file by its stable id. */
export function FileLinks(sdk: Sdk) {
  return Extension.create({
    name: "fileLinks",
    addProseMirrorPlugins() {
      return [
        Suggestion<Item>({
          pluginKey: new PluginKey("fileLinks"),
          editor: this.editor,
          char: "[[",
          allowSpaces: true,
          items: async ({ query }) => {
            const { hits } = query.trim()
              ? await sdk.client.search(`${query} kind:file`, 8)
              : { hits: (await sdk.client.recent()).entries.slice(0, 8) };
            return hits.map((h) => ({
              title: h.name,
              hint: h.path.slice(0, h.path.lastIndexOf("/")) || "Home",
              icon: "↗",
              run: async (editor: Editor, range: Range) => {
                const { id } = await sdk.client.json<{ id: string }>(`/api/fs/id?path=${encodeURIComponent(h.path)}`);
                editor
                  .chain()
                  .focus()
                  .deleteRange(range)
                  .insertContent([
                    { type: "text", text: h.name.replace(/\.(sdoc|md)$/i, ""), marks: [{ type: "link", attrs: { href: `stilla://f/${id}` } }] },
                    { type: "text", text: " " },
                  ])
                  .run();
              },
            }));
          },
          command: ({ editor, range, props }) => void props.run(editor, range),
          render: popup,
        }),
      ];
    },
  });
}
