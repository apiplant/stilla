// The document editor (doc 07): TipTap over Yjs, co-edited live. Markdown
// files can also be edited as source; pages have an icon and a cover; comments
// live in the database, anchored to a block.

import { For, Show, createSignal, onSettled } from "solid-js";
import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import Collaboration from "@tiptap/extension-collaboration";
import CollaborationCaret from "@tiptap/extension-collaboration-caret";
import { TaskItem, TaskList } from "@tiptap/extension-list";
import { TableKit } from "@tiptap/extension-table";
import { CharacterCount, Placeholder } from "@tiptap/extensions";
import { CodeBlock } from "@tiptap/extension-code-block";
import { Details, DetailsContent, DetailsSummary } from "@tiptap/extension-details";
import Highlight from "@tiptap/extension-highlight";
import Typography from "@tiptap/extension-typography";
import { EditorState } from "@codemirror/state";
import { EditorView, keymap, lineNumbers, highlightActiveLine, drawSelection } from "@codemirror/view";
import { defaultKeymap, indentWithTab } from "@codemirror/commands";
import { BlockHandle, Callout, CodeBar, FormatBar, TableBar, placeholderText } from "./blocks";
import type { AppProps, Comment, FileMeta, PageMeta } from "@stilla/sdk";
import { connect, synced, type Session } from "./collab";
import {
  Bookmark,
  Column,
  Columns,
  DateMention,
  FileAttachment,
  MathBlock,
  MathInline,
  Media,
  Mention,
  RawBlock,
  RawInline,
  StillaFileCard,
  StillaImage,
  joinPath,
} from "./nodes";
import { CodeHighlighting } from "./shiki";
import { FileLinks, Mentions, SlashMenu, commands } from "./suggest";

interface Peer {
  name: string;
  color: string;
}

interface Heading {
  level: number;
  text: string;
  pos: number;
}

type UploadKind = "image" | "video" | "audio" | "file";

/** Whether plain text is worth reading as Markdown. */
function looksLikeMarkdown(text: string): boolean {
  if (!text.includes("\n") && !/(\*\*|__|`|\[.+\]\(.+\))/.test(text)) return false;
  return /^(#{1,6} |[-*+] |\d+[.)] |> |```|\|.+\|$|- \[[ x]\] )/m.test(text) || /(\*\*[^*]+\*\*|\[[^\]]+\]\([^)]+\))/.test(text);
}

const dirOf = (path: string) => path.slice(0, path.lastIndexOf("/")) || "/";
const href = (path: string) => "/f" + path.split("/").map(encodeURIComponent).join("/");

/** A stable-enough anchor for a block: the quote finds it again after a
 * reload of a Markdown file, where ids are not stored. */
function blockHash(text: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return "b" + (h >>> 0).toString(36);
}

function ago(iso: string): string {
  const t = Date.parse(iso);
  if (Number.isNaN(t)) return "";
  const s = Math.max(0, Math.round((Date.now() - t) / 1000));
  if (s < 45) return "just now";
  if (s < 3600) return `${Math.round(s / 60)} min ago`;
  if (s < 86400) return `${Math.round(s / 3600)} h ago`;
  if (s < 7 * 86400) return `${Math.round(s / 86400)} d ago`;
  return new Date(t).toLocaleDateString();
}

const ICONS = ["📄", "📝", "📌", "💡", "🚀", "✅", "🔥", "⭐", "🧭", "🗓", "📊", "🎨", "🧪", "🏷", "🔒", "🌱"];

export function DocEditor(props: AppProps) {
  const { sdk, path } = props;
  const dir = dirOf(path);
  const isMarkdown = /\.(md|markdown)$/i.test(path);
  const [status, setStatus] = createSignal<"connecting" | "connected" | "disconnected">("connecting");
  const [ready, setReady] = createSignal(false);
  const [error, setError] = createSignal("");
  const [peers, setPeers] = createSignal<Peer[]>([]);
  const [outline, setOutline] = createSignal<Heading[]>([]);
  const [showOutline, setShowOutline] = createSignal(false);
  const [words, setWords] = createSignal(0);
  const [backlinks, setBacklinks] = createSignal<FileMeta[]>([]);
  const [menu, setMenu] = createSignal(false);

  // Page chrome
  const [meta, setMeta] = createSignal<PageMeta>({ icon: null, cover: null });
  const [iconPicker, setIconPicker] = createSignal(false);

  // Comments
  const [comments, setComments] = createSignal<Comment[]>([]);
  const [showComments, setShowComments] = createSignal(false);
  const [draft, setDraft] = createSignal("");
  const [anchor, setAnchor] = createSignal<{ block_id: string; quote: string } | null>(null);
  const [myId, setMyId] = createSignal("");

  // Markdown source
  const [sourceMode, setSourceMode] = createSignal(false);
  const [sourceText, setSourceText] = createSignal("");
  const [sourceBusy, setSourceBusy] = createSignal(false);

  // Embed picker
  const [embedOpen, setEmbedOpen] = createSignal(false);
  const [embedQuery, setEmbedQuery] = createSignal("");
  const [embedHits, setEmbedHits] = createSignal<{ path: string; name: string }[]>([]);

  let host: HTMLDivElement | undefined;
  let sourceHost: HTMLDivElement | undefined;
  let sourceView: EditorView | undefined;
  let editor: Editor | undefined;
  let session: Session | undefined;
  let cleanup: (() => void) | undefined;
  let fileInput: HTMLInputElement | undefined;
  let coverInput: HTMLInputElement | undefined;
  let pendingKind: UploadKind = "image";

  const insert = (node: unknown, at?: number) => {
    if (!editor) return;
    if (at !== undefined) editor.chain().focus().insertContentAt(at, node as never).run();
    else editor.chain().focus().insertContent(node as never).run();
  };

  const uploadFiles = async (files: File[], kind: UploadKind, at?: number) => {
    for (const file of files) {
      const safe = file.name.replace(/[^\w.-]+/g, "-") || kind;
      const name = `${Date.now().toString(36)}-${safe}`;
      const rel = `attachments/${name}`;
      try {
        await sdk.client.upload(joinPath(dir, rel), file, { parents: true });
        if (kind === "image") insert({ type: "image", attrs: { src: rel, alt: file.name } }, at);
        else if (kind === "video" || kind === "audio")
          insert({ type: "embed", attrs: { kind, src: rel, title: file.name } }, at);
        else insert({ type: "fileAttachment", attrs: { src: rel, name: file.name } }, at);
      } catch (e) {
        console.error(e);
        alert(`Could not upload ${file.name}`);
      }
    }
  };

  const pick = (kind: UploadKind) => {
    pendingKind = kind;
    if (!fileInput) return;
    fileInput.accept =
      kind === "image" ? "image/*" : kind === "video" ? "video/*" : kind === "audio" ? "audio/*" : "";
    fileInput.click();
  };

  const formatBar = FormatBar();

  const pasteMarkdown = async (text: string) => {
    try {
      const res = await sdk.fetch("/p/docs/parse", { method: "POST", headers: { "content-type": "text/markdown" }, body: text });
      const doc = (await res.json()) as { content?: unknown[] };
      if (doc.content?.length) editor?.chain().focus().insertContent(doc.content as never).run();
    } catch {
      editor?.chain().focus().insertContent(text).run();
    }
  };

  const refresh = () => {
    if (!editor) return;
    const heads: Heading[] = [];
    editor.state.doc.descendants((node, pos) => {
      if (node.type.name === "heading") heads.push({ level: node.attrs.level as number, text: node.textContent, pos });
      return node.isBlock;
    });
    setOutline(heads);
    setWords(editor.storage.characterCount?.words?.() ?? 0);
  };

  // --- page chrome ---------------------------------------------------------

  const loadMeta = async () => {
    try {
      setMeta(await sdk.client.pageMeta(path));
    } catch {
      // Leave defaults.
    }
  };

  const saveMeta = async (next: PageMeta) => {
    setMeta(next);
    try {
      setMeta(await sdk.client.setPageMeta(path, next));
    } catch (e) {
      console.error(e);
    }
  };

  const setIcon = (icon: string | null) => {
    setIconPicker(false);
    void saveMeta({ ...meta(), icon: icon?.trim() || null });
  };

  const coverUrl = () => {
    const cover = meta().cover;
    if (!cover) return "";
    if (/^(https?:|data:|blob:)/.test(cover)) return cover;
    return sdk.client.rawUrl(joinPath("/", cover));
  };

  const uploadCover = async (file: File) => {
    const safe = file.name.replace(/[^\w.-]+/g, "-") || "cover";
    const name = `${Date.now().toString(36)}-${safe}`;
    const dest = joinPath(dir, `covers/${name}`);
    try {
      await sdk.client.upload(dest, file, { parents: true });
      await saveMeta({ ...meta(), cover: dest.replace(/^\//, "") });
    } catch (e) {
      console.error(e);
      alert("Could not upload the cover");
    }
  };

  // --- comments ------------------------------------------------------------

  const loadComments = async () => {
    try {
      setComments((await sdk.client.comments(path)).comments);
    } catch {
      // Leave what is there.
    }
  };

  const currentAnchor = () => {
    if (!editor) return null;
    const { $from } = editor.state.selection;
    try {
      const pos = $from.depth >= 1 ? $from.before(1) : $from.pos;
      const node = editor.state.doc.nodeAt(pos);
      if (!node || node.isLeaf) return null;
      const text = node.textContent.trim().replace(/\s+/g, " ");
      if (!text) return null;
      return { block_id: blockHash(text), quote: text.slice(0, 300) };
    } catch {
      return null;
    }
  };

  const submitComment = async () => {
    const body = draft().trim();
    if (!body) return;
    const spot = anchor() ?? currentAnchor();
    try {
      const comment = await sdk.client.addComment(path, body, spot ?? {});
      setComments([...comments(), comment]);
      setDraft("");
      setAnchor(null);
    } catch (e) {
      alert(e instanceof Error ? e.message : String(e));
    }
  };

  const toggleResolved = async (comment: Comment) => {
    try {
      const next = await sdk.client.updateComment(comment.id, { resolved: !comment.resolved });
      setComments((list) => list.map((c) => (c.id === next.id ? next : c)));
    } catch (e) {
      console.error(e);
    }
  };

  const removeComment = async (comment: Comment) => {
    try {
      await sdk.client.deleteComment(comment.id);
      setComments((list) => list.filter((c) => c.id !== comment.id));
    } catch (e) {
      alert(e instanceof Error ? e.message : String(e));
    }
  };

  const jumpToComment = (comment: Comment) => {
    if (!editor) return;
    let at: number | undefined;
    editor.state.doc.forEach((node, offset) => {
      if (at !== undefined) return;
      const text = node.textContent.trim().replace(/\s+/g, " ");
      if (comment.block_id && blockHash(text) === comment.block_id) at = offset;
    });
    if (at === undefined && comment.quote) {
      const head = comment.quote.slice(0, 40);
      editor.state.doc.forEach((node, offset) => {
        if (at !== undefined) return;
        if (node.textContent.trim().replace(/\s+/g, " ").startsWith(head)) at = offset;
      });
    }
    if (at === undefined) return;
    const dom = editor.view.nodeDOM(at) as HTMLElement | null;
    dom?.scrollIntoView({ behavior: "smooth", block: "center" });
    editor.chain().focus().setTextSelection(at + 1).run();
  };

  const openComments = () => {
    const next = !showComments();
    setShowComments(next);
    if (next) void loadComments();
  };

  // --- Markdown source -----------------------------------------------------

  const mountSource = () => {
    if (!sourceHost) return;
    try {
      sourceView?.destroy();
      sourceView = new EditorView({
        parent: sourceHost,
        state: EditorState.create({
          doc: sourceText(),
          extensions: [
            lineNumbers(),
            highlightActiveLine(),
            drawSelection(),
            keymap.of([...defaultKeymap, indentWithTab]),
            EditorView.lineWrapping,
          ],
        }),
      });
    } catch (e) {
      console.error("mountSource failed", e);
    }
  };

  const enterSource = async () => {
    if (!editor) return;
    setSourceBusy(true);
    try {
      const res = await sdk.fetch("/p/docs/markdown", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(editor.getJSON()),
      });
      if (!res.ok) throw new Error(await res.text());
      setSourceText(await res.text());
      setSourceMode(true);
      setTimeout(() => mountSource(), 0);
    } catch (e) {
      alert(`Could not open the source: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setSourceBusy(false);
    }
  };

  const leaveSource = async () => {
    const text = sourceView?.state.doc.toString() ?? sourceText();
    setSourceBusy(true);
    try {
      const res = await sdk.fetch("/p/docs/parse", {
        method: "POST",
        headers: { "content-type": "text/markdown" },
        body: text,
      });
      if (!res.ok) throw new Error(await res.text());
      const doc = (await res.json()) as never;
      sourceView?.destroy();
      sourceView = undefined;
      editor?.commands.setContent(doc, { emitUpdate: true });
      refresh();
      setSourceMode(false);
    } catch (e) {
      alert(`Could not apply the source: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setSourceBusy(false);
    }
  };

  // --- embed picker --------------------------------------------------------

  const searchEmbed = async (query: string) => {
    try {
      if (query.trim()) {
        const { hits } = await sdk.client.search(`${query} kind:file`, 10);
        setEmbedHits(hits.map((h) => ({ path: h.path, name: h.name })));
      } else {
        const { entries } = await sdk.client.recent();
        setEmbedHits(entries.slice(0, 10).map((e) => ({ path: e.path, name: e.name })));
      }
    } catch {
      setEmbedHits([]);
    }
  };

  const openEmbed = () => {
    setEmbedOpen(true);
    setEmbedQuery("");
    void searchEmbed("");
  };

  const chooseEmbed = async (hit: { path: string; name: string }) => {
    try {
      const { id } = await sdk.client.json<{ id: string }>(`/api/fs/id?path=${encodeURIComponent(hit.path)}`);
      insert({
        type: "stillaFile",
        attrs: { id, title: hit.name.replace(/\.(sdoc|md|markdown)$/i, "") },
      });
      setEmbedOpen(false);
    } catch (e) {
      alert(e instanceof Error ? e.message : String(e));
    }
  };

  // --- editor --------------------------------------------------------------

  onSettled(() => {
    let destroyed = false;
    void (async () => {
      try {
        session = await connect(sdk, path, (props as AppProps & { restart?: () => void }).restart);
        if (destroyed) return session.destroy();
        const { provider, ydoc, user } = session;
        setMyId(user.id);
        provider.on("status", (e: { status: typeof status extends () => infer S ? S : never }) => setStatus(e.status));
        const updatePeers = () => {
          const list: Peer[] = [];
          provider.awareness.getStates().forEach((s, id) => {
            if (id !== ydoc.clientID && s.user) list.push(s.user as Peer);
          });
          setPeers(list);
        };
        provider.awareness.on("change", updatePeers);
        await synced(provider);
        if (destroyed) return;
        editor = new Editor({
          element: host!,
          extensions: [
            StarterKit.configure({
              undoRedo: false,
              codeBlock: false,
              link: { openOnClick: false, autolink: true, linkOnPaste: true, protocols: ["stilla"] },
              heading: { levels: [1, 2, 3, 4, 5, 6] },
              dropcursor: { color: "var(--accent)", width: 3 },
            }),
            CodeBlock.configure({ defaultLanguage: null, enableTabIndentation: true, tabSize: 2 }),
            CodeHighlighting(),
            Highlight,
            // Not the math-looking rules: they would rewrite LaTeX as it is
            // typed (x^2 → x², 1/2 → ½, 2*3 → 2×3).
            Typography.configure({
              superscriptTwo: false,
              superscriptThree: false,
              oneHalf: false,
              oneQuarter: false,
              threeQuarters: false,
              plusMinus: false,
              notEqual: false,
              multiplication: false,
            }),
            Details.configure({ persist: true, HTMLAttributes: { class: "toggle" } }),
            DetailsSummary,
            DetailsContent,
            Callout,
            formatBar.extension,
            BlockHandle(() => editor),
            TableBar(),
            CodeBar(),
            TaskList,
            TaskItem.configure({ nested: true }),
            TableKit.configure({ table: { resizable: false } }),
            StillaImage(sdk, dir),
            Media(sdk, dir),
            FileAttachment(sdk, dir),
            StillaFileCard(sdk),
            Mention,
            DateMention,
            MathInline,
            MathBlock,
            Bookmark,
            Columns,
            Column,
            RawBlock,
            RawInline,
            Placeholder.configure({ placeholder: placeholderText, includeChildren: true, showOnlyCurrent: true }),
            CharacterCount,
            Collaboration.configure({ document: ydoc, field: "default" }),
            CollaborationCaret.configure({ provider, user }),
            SlashMenu(() =>
              commands({
                image: () => pick("image"),
                media: (_e, kind) => pick(kind),
                file: () => pick("file"),
                embed: () => openEmbed(),
              }),
            ),
            Mentions(sdk),
            FileLinks(sdk),
          ],
          editorProps: {
            attributes: { class: "doc-body", spellcheck: "true" },
            handleKeyDown: (_view, event) => {
              if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k" && editor) {
                if (formatBar.openLink(editor)) {
                  event.preventDefault();
                  event.stopPropagation();
                  return true;
                }
              }
              return false;
            },
            handleClick: (_view, _pos, event) => {
              const a = (event.target as HTMLElement).closest("a");
              const link = a?.getAttribute("href");
              if (!link) return false;
              event.preventDefault();
              if (link.startsWith("stilla://f/")) {
                const id = link.slice("stilla://f/".length);
                sdk.client
                  .json<FileMeta>(`/api/fs/resolve?id=${encodeURIComponent(id)}`)
                  .then((m) => sdk.navigate(href(m.path)), () => alert("That file is gone (deleted, or in the trash)."));
              } else if (event.metaKey || event.ctrlKey || !/^https?:/.test(link)) {
                window.open(link, "_blank", "noopener");
              } else {
                window.open(link, "_blank", "noopener");
              }
              return true;
            },
            handlePaste: (_view, event) => {
              const files = [...(event.clipboardData?.files ?? [])];
              if (files.length) {
                const kind: UploadKind = files.every((f) => f.type.startsWith("image/")) ? "image" : "file";
                void uploadFiles(files, kind);
                return true;
              }
              // Markdown pasted as plain text becomes blocks (parsed by the
              // same code that saves .md files).
              const text = event.clipboardData?.getData("text/plain") ?? "";
              const html = event.clipboardData?.getData("text/html") ?? "";
              if (!html && looksLikeMarkdown(text) && editor && !editor.isActive("codeBlock")) {
                void pasteMarkdown(text);
                return true;
              }
              return false;
            },
            handleDrop: (view, event) => {
              const files = [...(event.dataTransfer?.files ?? [])];
              if (!files.length) return false;
              const kind: UploadKind = files.every((f) => f.type.startsWith("image/")) ? "image" : "file";
              const pos = view.posAtCoords({ left: event.clientX, top: event.clientY })?.pos;
              void uploadFiles(files, kind, pos);
              return true;
            },
          },
          onUpdate: refresh,
          onSelectionUpdate: refresh,
        });
        refresh();
        // For tests and debugging: the live editor.
        (host as HTMLElement & { __stillaEditor?: Editor; __stillaYdoc?: unknown }).__stillaEditor = editor;
        (host as HTMLElement & { __stillaYdoc?: unknown }).__stillaYdoc = ydoc;
        setReady(true);
        void loadBacklinks();
        void loadMeta();
        void loadComments();
        let backlinksTimer: ReturnType<typeof setTimeout> | undefined;
        const reloadBacklinks = () => {
          if (backlinksTimer !== undefined) return;
          backlinksTimer = setTimeout(() => {
            backlinksTimer = undefined;
            if (!destroyed) void loadBacklinks();
          }, 800);
        };
        const stopEvents = sdk.client.events(reloadBacklinks, { onReset: reloadBacklinks });
        cleanup = () => {
          stopEvents();
          clearTimeout(backlinksTimer);
        };
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
      }
    })();
    return () => {
      destroyed = true;
      cleanup?.();
      sourceView?.destroy();
      editor?.destroy();
      session?.destroy();
    };
  });

  // Backlinks come from the index, which learns about a save a moment after
  // the file changes; refetch when the workspace reports one (at most once
  // per burst of events).
  const loadBacklinks = async () => {
    try {
      const r = await sdk.client.json<{ entries: FileMeta[] }>(`/api/fs/backlinks?path=${encodeURIComponent(path)}`);
      setBacklinks(r.entries);
    } catch {
      // Leave what is there.
    }
  };

  const run = (f: (c: ReturnType<Editor["chain"]>) => ReturnType<Editor["chain"]>) => {
    if (editor) f(editor.chain().focus()).run();
  };
  const download = (name: string, type: string, body: BlobPart) => {
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([body], { type }));
    a.download = name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  };
  const stem = path.slice(path.lastIndexOf("/") + 1).replace(/\.[^.]+$/, "");
  const exportAs = async (kind: "md" | "html" | "pdf") => {
    setMenu(false);
    if (!editor) return;
    if (kind === "pdf") return window.print();
    if (kind === "html") {
      const html = `<!doctype html><meta charset="utf-8"><title>${stem}</title><style>body{font:16px/1.65 system-ui;max-width:760px;margin:40px auto;padding:0 16px}table{border-collapse:collapse}td,th{border:1px solid #ddd;padding:6px 10px}pre{background:#f6f6f4;padding:12px;border-radius:8px;overflow:auto}</style>${editor.getHTML()}`;
      return download(`${stem}.html`, "text/html", html);
    }
    const res = await sdk.fetch(`/p/docs/markdown?path=${encodeURIComponent(path)}`);
    download(`${stem}.md`, "text/markdown", await res.text());
  };

  const Btn = (p: { label: string; title: string; on?: boolean; onClick: () => void }) => (
    <button type="button" class={["tb", { on: p.on }]} title={p.title} aria-label={p.title} onMouseDown={(e) => e.preventDefault()} onClick={p.onClick}>
      {p.label}
    </button>
  );

  const openCommentsCount = () => comments().filter((c) => !c.resolved).length;

  return (
    <div class="docs-app">
      <div class="docs-toolbar">
        <Btn label="↶" title="Undo (⌘Z)" onClick={() => run((c) => c.undo())} />
        <Btn label="↷" title="Redo (⇧⌘Z)" onClick={() => run((c) => c.redo())} />
        <Show when={isMarkdown}>
          <Btn
            label=".md"
            title={sourceMode() ? "Back to the rich editor" : "Edit the Markdown source"}
            on={sourceMode()}
            onClick={() => void (sourceMode() ? leaveSource() : enterSource())}
          />
        </Show>
        <Btn label={`💬${openCommentsCount() ? ` ${openCommentsCount()}` : ""}`} title="Comments" on={showComments()} onClick={openComments} />
        <span class="tb-hint">Select text to format · <kbd>/</kbd> for blocks · <kbd>[[</kbd> to link · <kbd>@</kbd> to mention</span>
        <div class="tb-right">
          <div class="peers">
            <For each={peers()}>
              {(p) => (
                <span class="peer" style={{ background: p.color }} title={`${p.name} is here`}>
                  {p.name.slice(0, 1).toUpperCase()}
                </span>
              )}
            </For>
          </div>
          <span class={["sync", status()]} title={status() === "connected" ? "Changes are saved automatically" : "Reconnecting…"}>
            {status() === "connected" ? "Live" : status() === "connecting" ? "Connecting…" : "Offline — reconnecting"}
          </span>
          <Btn label="☰" title="Outline" on={showOutline()} onClick={() => setShowOutline(!showOutline())} />
          <div class="export">
            <Btn label="⤓" title="Export" onClick={() => setMenu(!menu())} />
            <Show when={menu()}>
              <div class="export-menu">
                <button onClick={() => void exportAs("md")}>Markdown (.md)</button>
                <button onClick={() => void exportAs("html")}>Web page (.html)</button>
                <button onClick={() => void exportAs("pdf")}>Print / PDF</button>
              </div>
            </Show>
          </div>
        </div>
      </div>
      <div class="docs-main">
        <Show when={showOutline()}>
          <nav class="outline" aria-label="Outline">
            <div class="outline-title">Outline</div>
            <Show when={outline().length} fallback={<p class="muted">Headings show up here.</p>}>
              <For each={outline()}>
                {(h) => (
                  <button
                    class="outline-item"
                    style={{ "padding-left": `${(h.level - 1) * 12 + 8}px` }}
                    onClick={() => {
                      if (!editor) return;
                      const dom = editor.view.nodeDOM(h.pos) as HTMLElement | null;
                      dom?.scrollIntoView({ behavior: "smooth", block: "start" });
                      editor.chain().focus().setTextSelection(h.pos + 1).run();
                    }}
                  >
                    {h.text || "Untitled"}
                  </button>
                )}
              </For>
            </Show>
          </nav>
        </Show>
        <div class="docs-scroll">
          <Show when={!error()} fallback={<p class="docs-error">This document could not be opened: {error()}</p>}>
            <Show when={!ready()}>
              <p class="docs-loading">Opening…</p>
            </Show>
            <div class="doc-frame">
              <div class={["doc-chrome", { hidden: sourceMode() }]}>
                <Show when={meta().cover}>
                  <div class="doc-cover">
                    <img src={coverUrl()} alt="" />
                    <div class="cover-actions">
                      <button type="button" onClick={() => coverInput?.click()}>
                        Change cover
                      </button>
                      <button type="button" onClick={() => void saveMeta({ ...meta(), cover: null })}>
                        Remove
                      </button>
                    </div>
                  </div>
                </Show>
                <div class="doc-icon-row">
                  <div class="doc-icon-wrap">
                    <button
                      type="button"
                      class="doc-icon"
                      title={meta().icon ? "Change the page icon" : "Add an icon"}
                      onClick={() => setIconPicker(!iconPicker())}
                    >
                      {meta().icon ?? "＋"}
                    </button>
                    <Show when={iconPicker()}>
                      <div class="icon-picker">
                        <div class="icon-grid">
                          <For each={ICONS}>
                            {(icon) => (
                              <button type="button" onClick={() => setIcon(icon)}>
                                {icon}
                              </button>
                            )}
                          </For>
                        </div>
                        <input
                          class="icon-input"
                          placeholder="Any emoji, then Enter"
                          onKeyDown={(e) => {
                            if (e.key === "Enter") setIcon(e.currentTarget.value);
                          }}
                        />
                        <button type="button" class="icon-remove" onClick={() => setIcon(null)}>
                          Remove icon
                        </button>
                      </div>
                    </Show>
                  </div>
                  <Show when={!meta().cover}>
                    <button type="button" class="add-cover" onClick={() => coverInput?.click()}>
                      Add cover
                    </button>
                  </Show>
                </div>
              </div>
              <div class={["doc-page", { hidden: sourceMode() }]} ref={(e) => (host = e)} />
              <Show when={sourceMode()}>
                <div class="source-pane">
                  <div class="source-bar">
                    <span>Markdown source</span>
                    <button type="button" class="tb" disabled={sourceBusy()} onClick={() => void leaveSource()}>
                      {sourceBusy() ? "Applying…" : "Done"}
                    </button>
                  </div>
                  <div
                    class="source-host"
                    ref={(e) => {
                      sourceHost = e;
                    }}
                  />
                </div>
              </Show>
              <Show when={ready()}>
                <footer class="doc-foot">
                  <span>{words()} words</span>
                  <Show when={backlinks().length}>
                    <div class="backlinks">
                      <div class="backlinks-title">Linked from</div>
                      <For each={backlinks()}>
                        {(b) => (
                          <a
                            href={href(b.path)}
                            onClick={(e) => {
                              e.preventDefault();
                              sdk.navigate(href(b.path));
                            }}
                          >
                            {b.name}
                          </a>
                        )}
                      </For>
                    </div>
                  </Show>
                </footer>
              </Show>
            </div>
          </Show>
        </div>
        <Show when={showComments()}>
          <aside class="comments" aria-label="Comments">
            <div class="comments-head">
              <span>Comments</span>
              <button type="button" class="tb" title="Close" onClick={() => setShowComments(false)}>
                ×
              </button>
            </div>
            <div class="comments-list">
              <For each={comments()} fallback={<p class="muted comments-empty">No comments yet.</p>}>
                {(comment) => (
                  <article class={["comment", { resolved: comment.resolved }]}>
                    <div class="comment-head">
                      <strong>{comment.author_name}</strong>
                      <span class="comment-time">{ago(comment.created_at)}</span>
                    </div>
                    <Show when={comment.quote}>
                      <button type="button" class="comment-quote" onClick={() => jumpToComment(comment)}>
                        “{comment.quote.slice(0, 90)}{comment.quote.length > 90 ? "…" : ""}”
                      </button>
                    </Show>
                    <p class="comment-body">{comment.body}</p>
                    <div class="comment-actions">
                      <button type="button" onClick={() => void toggleResolved(comment)}>
                        {comment.resolved ? "Reopen" : "Resolve"}
                      </button>
                      <Show when={comment.author_user_id === myId()}>
                        <button type="button" class="danger" onClick={() => void removeComment(comment)}>
                          Delete
                        </button>
                      </Show>
                    </div>
                  </article>
                )}
              </For>
            </div>
            <div class="comment-new">
              <Show when={anchor()}>
                <div class="comment-anchor">On: “{anchor()!.quote.slice(0, 70)}…”</div>
              </Show>
              <textarea
                placeholder="Comment on this block…"
                value={draft()}
                onFocus={() => {
                  if (!anchor()) setAnchor(currentAnchor());
                }}
                onInput={(e) => setDraft(e.currentTarget.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
                    e.preventDefault();
                    void submitComment();
                  }
                }}
              />
              <button type="button" class="comment-submit" disabled={!draft().trim()} onClick={() => void submitComment()}>
                Comment
              </button>
            </div>
          </aside>
        </Show>
      </div>
      <Show when={embedOpen()}>
        <div class="embed-overlay" onClick={() => setEmbedOpen(false)}>
          <div class="embed-picker" onClick={(e) => e.stopPropagation()}>
            <input
              class="embed-search"
              placeholder="Find a file to embed…"
              value={embedQuery()}
              onInput={(e) => {
                setEmbedQuery(e.currentTarget.value);
                void searchEmbed(e.currentTarget.value);
              }}
            />
            <div class="embed-list">
              <For each={embedHits()} fallback={<p class="muted">No files.</p>}>
                {(hit) => (
                  <button type="button" class="embed-hit" onClick={() => void chooseEmbed(hit)}>
                    <span class="card-icon">▤</span>
                    <span class="card-text">
                      <span class="card-title">{hit.name}</span>
                      <span class="card-hint">{hit.path}</span>
                    </span>
                  </button>
                )}
              </For>
            </div>
          </div>
        </div>
      </Show>
      <input
        ref={(e) => (fileInput = e)}
        type="file"
        hidden
        onChange={(e) => {
          const files = [...(e.currentTarget.files ?? [])];
          e.currentTarget.value = "";
          if (files.length) void uploadFiles(files, pendingKind);
        }}
      />
      <input
        ref={(e) => (coverInput = e)}
        type="file"
        accept="image/*"
        hidden
        onChange={(e) => {
          const file = e.currentTarget.files?.[0];
          e.currentTarget.value = "";
          if (file) void uploadCover(file);
        }}
      />
    </div>
  );
}
