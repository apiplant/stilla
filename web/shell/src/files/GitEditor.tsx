import { For, Show, createEffect, createMemo, createSignal, onSettled, type Component } from "solid-js";
import { EditorState } from "@codemirror/state";
import { EditorView, drawSelection, highlightActiveLine, keymap, lineNumbers } from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { bracketMatching, defaultHighlightStyle, foldGutter, foldKeymap, syntaxHighlighting } from "@codemirror/language";
import { javascript } from "@codemirror/lang-javascript";
import { json } from "@codemirror/lang-json";
import { css } from "@codemirror/lang-css";
import { html } from "@codemirror/lang-html";
import { markdown } from "@codemirror/lang-markdown";
import { python } from "@codemirror/lang-python";
import { rust } from "@codemirror/lang-rust";
import { useSession } from "../session";
import "./git-editor.css";

type GitEntry = { kind: "directory" | "file" | "submodule"; name: string; path: string };
type GitFile = { item: string; content: string };
type Replacement = GitFile & { count: number; before: string; after: string };
type SearchHit = { item: string; line: number; text: string };
type GitResult = { text?: string | null; size?: number; entries?: { kind: GitEntry["kind"]; name: string }[] };
type OpenFile = { item: string; content: string; saved: string; state: EditorState; dirty: boolean };
type Panel = "find" | "replace" | "symbols" | "line" | null;

const MAX_TREE_FILES = 900;
const MAX_TREE_DIRS = 1600;
const MAX_BATCH_FILES = 100;
const MAX_SEARCH_FILE_BYTES = 1024 * 1024;
const SOURCE_EXTENSIONS = new Set([
  "c", "cc", "cpp", "cs", "css", "go", "h", "hpp", "htm", "html", "java", "js", "jsx", "json", "kt",
  "md", "mjs", "mts", "php", "py", "rb", "rs", "scss", "sh", "sql", "svelte", "toml", "ts", "tsx", "txt",
  "vue", "xml", "yaml", "yml", "zsh",
]);

function extension(item: string) {
  return item.split("/").at(-1)?.split(".").at(-1)?.toLowerCase() ?? "";
}

function language(item: string) {
  switch (extension(item)) {
    case "js": case "jsx": case "mjs": case "cjs": return javascript();
    case "ts": case "tsx": case "mts": case "cts": return javascript({ typescript: true, jsx: extension(item).endsWith("x") });
    case "json": case "jsonc": return json();
    case "css": case "scss": return css();
    case "html": case "htm": case "xml": case "svg": return html();
    case "md": case "markdown": return markdown();
    case "py": case "pyw": return python();
    case "rs": return rust();
    default: return [];
  }
}

function escapeRegExp(value: string) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function shortName(item: string) {
  return item.split("/").at(-1) || item;
}

function fileQuery(path: string, revision: string, item = "") {
  const query = new URLSearchParams({ path, view: "browse", revision });
  if (item) query.set("item", item);
  return `/api/fs/git?${query}`;
}

export default function GitEditor(props: {
  repositoryPath: string;
  revision: string;
  text: string;
  item: string;
  onCancel: () => void;
  onSave: (item: string, content: string) => void;
  onSaveBatch: (edits: GitFile[]) => void;
  onOpenHistory: (item: string) => void;
}) {
  const session = useSession();
  let host!: HTMLDivElement;
  let view: EditorView | undefined;
  let findInput!: HTMLInputElement;
  let lineInput!: HTMLInputElement;
  const [tabs, setTabs] = createSignal<OpenFile[]>([]);
  const [activeItem, setActiveItem] = createSignal(props.item);
  const [tree, setTree] = createSignal<GitEntry[]>([]);
  const [folderEntries, setFolderEntries] = createSignal<Record<string, GitEntry[]>>({});
  const [expanded, setExpanded] = createSignal(new Set<string>());
  const [folderBusy, setFolderBusy] = createSignal(new Set<string>());
  const [loadingFile, setLoadingFile] = createSignal("");
  const [panel, setPanel] = createSignal<Panel>(null);
  const [searchText, setSearchText] = createSignal("");
  const [replaceText, setReplaceText] = createSignal("");
  const [caseSensitive, setCaseSensitive] = createSignal(false);
  const [searchBusy, setSearchBusy] = createSignal(false);
  const [searchHits, setSearchHits] = createSignal<SearchHit[]>([]);
  const [searchMessage, setSearchMessage] = createSignal("");
  const [searchTruncated, setSearchTruncated] = createSignal(false);
  const [searchDocuments, setSearchDocuments] = createSignal<Map<string, string>>(new Map());
  const [replacementPreview, setReplacementPreview] = createSignal<Replacement[]>([]);
  const [symbolText, setSymbolText] = createSignal("");
  const [cursor, setCursor] = createSignal({ line: 1, column: 1 });

  const activeFile = createMemo(() => tabs().find((tab) => tab.item === activeItem()));
  const dirtyCount = createMemo(() => tabs().filter((tab) => tab.dirty).length);
  const symbols = createMemo(() => {
    const content = activeFile()?.content ?? "";
    const pattern = /^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?(?:function|class|interface|type|enum|const|let|var|def|fn|pub\s+fn)\s+([A-Za-z_$][\w$]*)/;
    return content.split("\n").flatMap((line, index) => {
      const match = pattern.exec(line);
      const name = match?.[1];
      return name && (!symbolText() || name.toLowerCase().includes(symbolText().toLowerCase()))
        ? [{ name, line: index + 1, text: line.trim() }]
        : [];
    }).slice(0, 100);
  });

  const apiFile = async (item: string) => session.client.json<GitResult>(fileQuery(props.repositoryPath, props.revision, item));
  const stateFor = (item: string, content: string) => EditorState.create({
    doc: content,
    extensions: [
      lineNumbers(), foldGutter(), highlightActiveLine(), drawSelection(), history(), bracketMatching(),
      EditorState.allowMultipleSelections.of(true),
      syntaxHighlighting(defaultHighlightStyle, { fallback: true }), language(item), EditorView.lineWrapping,
      keymap.of([
        { key: "Mod-s", run: saveActive },
        { key: "Mod-f", run: () => { openPanel("find"); return true; } },
        { key: "Mod-h", run: () => { openPanel("replace"); return true; } },
        { key: "Mod-g", run: () => { openPanel("line"); return true; } },
        { key: "Mod-Shift-o", run: () => { openPanel("symbols"); return true; } },
        ...foldKeymap, ...historyKeymap, ...defaultKeymap, indentWithTab,
      ]),
      EditorView.updateListener.of((update) => {
        if (update.docChanged) {
          const content = update.state.doc.toString();
          setTabs((current) => current.map((tab) => tab.item === item
            ? { ...tab, content, state: update.state, dirty: content !== tab.saved }
            : tab));
        }
        if (update.docChanged || update.selectionSet) {
          const line = update.state.doc.lineAt(update.state.selection.main.head);
          setCursor({ line: line.number, column: update.state.selection.main.head - line.from + 1 });
        }
      }),
      EditorView.theme({
        "&": { minHeight: "440px", fontSize: "13px" },
        ".cm-scroller": { fontFamily: "var(--mono)", lineHeight: "1.75", overflow: "auto" },
        ".cm-gutters": { backgroundColor: "var(--bg-sidebar)", borderRight: "1px solid var(--border)", color: "var(--fg-faint)" },
        ".cm-activeLineGutter": { backgroundColor: "color-mix(in srgb, var(--accent) 10%, var(--bg-sidebar))" },
        ".cm-activeLine": { backgroundColor: "color-mix(in srgb, var(--accent) 5%, transparent)" },
        "&.cm-focused": { outline: "none" },
      }),
    ],
  });

  const focusPanel = (kind: Panel) => {
    setPanel(kind);
    requestAnimationFrame(() => {
      if (kind === "line") lineInput?.focus();
      else if (kind) findInput?.focus();
    });
  };

  const openPanel = (kind: Panel) => {
    setSearchMessage("");
    setReplacementPreview([]);
    focusPanel(kind);
  };

  const goToLine = (line: number) => {
    const state = view?.state;
    if (!state || !view) return;
    const safeLine = Math.max(1, Math.min(line, state.doc.lines));
    const position = state.doc.line(safeLine).from;
    view.dispatch({ selection: { anchor: position }, scrollIntoView: true });
    view.focus();
    setPanel(null);
  };

  const goToSymbol = (line: number) => goToLine(line);

  const findNext = (direction: 1 | -1 = 1) => {
    const needle = searchText();
    const state = view?.state;
    if (!needle || !state || !view) return;
    const content = state.doc.toString();
    const match = caseSensitive() ? needle : needle.toLowerCase();
    const text = caseSensitive() ? content : content.toLowerCase();
    const cursor = state.selection.main.head;
    let index = direction === 1 ? text.indexOf(match, cursor + 1) : text.lastIndexOf(match, Math.max(0, cursor - 1));
    if (index < 0) index = direction === 1 ? text.indexOf(match) : text.lastIndexOf(match);
    if (index < 0) { setSearchMessage("No matches in this file."); return; }
    view.dispatch({ selection: { anchor: index, head: index + needle.length }, scrollIntoView: true });
    view.focus();
    setSearchMessage("");
  };

  function saveActive() {
    if (dirtyCount() > 1) {
      saveChanges();
      return true;
    }
    const current = activeFile();
    if (!current?.dirty) return true;
    const content = formattedContent(current.item, current.content);
    if (content !== current.content) {
      const state = stateFor(current.item, content);
      setTabs((all) => all.map((tab) => tab.item === current.item ? { ...tab, content, state, dirty: content !== tab.saved } : tab));
      if (view && activeItem() === current.item) view.setState(state);
    }
    props.onSave(current.item, content);
    return true;
  }

  function saveChanges() {
    const changes = tabs().filter((tab) => tab.dirty).map((tab) => ({ item: tab.item, content: formattedContent(tab.item, tab.content) }));
    if (changes.length === 0) return;
    const first = changes[0];
    if (changes.length === 1 && first) props.onSave(first.item, first.content);
    else props.onSaveBatch(changes);
  }

  const formattedContent = (item: string, content: string) => {
    if (extension(item) !== "json") return content;
    try { return `${JSON.stringify(JSON.parse(content), null, 2)}\n`; }
    catch { return content; }
  };

  const loadFolder = async (item: string) => {
    if (folderEntries()[item]) return folderEntries()[item];
    setFolderBusy((current) => new Set(current).add(item));
    try {
      const result = await apiFile(item);
      const entries = (result.entries ?? []).map((entry) => ({ ...entry, path: [item, entry.name].filter(Boolean).join("/") }));
      if (!item) setTree(entries);
      setFolderEntries((current) => ({ ...current, [item]: entries }));
      return entries;
    } finally {
      setFolderBusy((current) => { const next = new Set(current); next.delete(item); return next; });
    }
  };

  const toggleFolder = async (item: string) => {
    if (expanded().has(item)) {
      setExpanded((current) => { const next = new Set(current); next.delete(item); return next; });
      return;
    }
    try { await loadFolder(item); }
    catch (error) { setSearchMessage(error instanceof Error ? error.message : "Could not load this folder."); }
    setExpanded((current) => new Set(current).add(item));
  };

  const openFile = async (item: string) => {
    const existing = tabs().find((tab) => tab.item === item);
    if (existing) { setActiveItem(item); return; }
    setLoadingFile(item);
    try {
      const result = await apiFile(item);
      if (typeof result.text !== "string") throw new Error("This file is not available in the text editor.");
      const state = stateFor(item, result.text);
      setTabs((current) => [...current, { item, content: result.text!, saved: result.text!, state, dirty: false }]);
      setActiveItem(item);
    } catch (error) { setSearchMessage(error instanceof Error ? error.message : "Could not open this file."); }
    finally { setLoadingFile(""); }
  };

  const closeTab = (item: string) => {
    const current = tabs().find((tab) => tab.item === item);
    if (current?.dirty && !window.confirm(`Discard unsaved changes to ${shortName(item)}?`)) return;
    const remaining = tabs().filter((tab) => tab.item !== item);
    setTabs(remaining);
    if (activeItem() === item) {
      const next = remaining.at(-1);
      if (next) setActiveItem(next.item);
      else props.onCancel();
    }
  };

  const scanRepository = async (needle: string) => {
    const queue = [""];
    const files: string[] = [];
    let cursor = 0;
    let truncated = false;
    while (cursor < queue.length && files.length < MAX_TREE_FILES && cursor < MAX_TREE_DIRS) {
      const dir = queue[cursor++];
      if (dir === undefined) continue;
      const entries = (await loadFolder(dir)) ?? [];
      for (const entry of entries) {
        if (entry.kind === "directory") queue.push(entry.path);
        else if (entry.kind === "file" && SOURCE_EXTENSIONS.has(extension(entry.path))) files.push(entry.path);
        if (files.length >= MAX_TREE_FILES) { truncated = true; break; }
      }
    }
    if (cursor < queue.length) truncated = true;
    const documents = new Map<string, string>();
    const hits: SearchHit[] = [];
    let next = 0;
    const workers = Array.from({ length: 6 }, async () => {
      while (next < files.length) {
        const index = next++;
        const item = files[index];
        if (item === undefined) continue;
        try {
          const local = tabs().find((tab) => tab.item === item);
          const result = local ? { text: local.content, size: 0 } : await apiFile(item);
          const content = result.text;
          if (typeof content !== "string" || (result.size ?? 0) > MAX_SEARCH_FILE_BYTES || !includes(content, needle)) continue;
          documents.set(item, content);
          content.split("\n").forEach((line, lineIndex) => {
            if (includes(line, needle)) hits.push({ item, line: lineIndex + 1, text: line.trim().slice(0, 220) });
          });
        } catch { /* Binary, oversized, and unreadable files are skipped. */ }
      }
    });
    await Promise.all(workers);
    return { hits: hits.sort((a, b) => a.item.localeCompare(b.item) || a.line - b.line), documents, truncated };
  };

  const includes = (text: string, needle: string) => caseSensitive()
    ? text.includes(needle)
    : text.toLocaleLowerCase().includes(needle.toLocaleLowerCase());

  const searchWorkspace = async () => {
    const needle = searchText();
    if (!needle) { setSearchHits([]); setSearchMessage("Enter text to search across source files."); return; }
    setSearchBusy(true); setSearchMessage(""); setSearchTruncated(false);
    try {
      const result = await scanRepository(needle);
      setSearchHits(result.hits); setSearchDocuments(result.documents); setSearchTruncated(result.truncated);
      setSearchMessage(result.hits.length ? `${result.hits.length} matching lines` : "No matching lines found.");
    } catch (error) { setSearchMessage(error instanceof Error ? error.message : "Repository search failed."); }
    finally { setSearchBusy(false); }
  };

  const replaceWorkspace = async () => {
    const needle = searchText();
    if (!needle) { setSearchMessage("Enter text to replace across source files."); return; }
    setSearchBusy(true); setSearchMessage(""); setSearchTruncated(false);
    try {
      const result = await scanRepository(needle);
      const matchingFiles = [...new Set(result.hits.map((hit) => hit.item))];
      if (matchingFiles.length > MAX_BATCH_FILES) {
        setSearchTruncated(true);
        setSearchMessage(`This replacement touches ${matchingFiles.length} files. Narrow the search to 100 files or fewer, then try again.`);
        return;
      }
      const edits = matchingFiles.flatMap((item) => {
        const content = item === activeItem() && view ? view.state.doc.toString() : result.documents.get(item);
        if (content === undefined) return [];
        const flags = caseSensitive() ? "g" : "gi";
        const matcher = new RegExp(escapeRegExp(needle), flags);
        const count = [...content.matchAll(matcher)].length;
        const replaced = content.replace(matcher, () => replaceText());
        if (replaced === content) return [];
        const first = new RegExp(escapeRegExp(needle), caseSensitive() ? "" : "i").exec(content);
        const start = first?.index ?? 0;
        const lineStart = content.lastIndexOf("\n", Math.max(0, start - 1)) + 1;
        const lineEnd = content.indexOf("\n", start);
        const line = content.slice(lineStart, lineEnd < 0 ? undefined : lineEnd);
        const column = start - lineStart;
        const previewStart = Math.max(0, column - 42);
        const previewEnd = Math.min(line.length, column + needle.length + 48);
        const prefix = previewStart ? "…" : "";
        const suffix = previewEnd < line.length ? "…" : "";
        const before = `${prefix}${line.slice(previewStart, previewEnd)}${suffix}`.trim();
        const after = `${prefix}${line.slice(previewStart, column)}${replaceText()}${line.slice(column + needle.length, previewEnd)}${suffix}`.trim();
        return [{ item, content: replaced, count, before, after }];
      });
      if (!edits.length) { setSearchMessage("No changes to commit."); return; }
      const bytes = edits.reduce((sum, edit) => sum + new TextEncoder().encode(edit.content).byteLength, 0);
      if (bytes > 16 * 1024 * 1024) {
        setSearchMessage("This replacement exceeds the 16 MiB multi-file commit limit. Narrow the search and try again.");
        return;
      }
      setReplacementPreview(edits);
      setSearchMessage(`${edits.reduce((sum, edit) => sum + edit.count, 0)} replacements across ${edits.length} files. Review before committing.`);
    } catch (error) { setSearchMessage(error instanceof Error ? error.message : "Could not prepare this replacement."); }
    finally { setSearchBusy(false); }
  };

  const applyReplacement = () => {
    const edits = new Map(replacementPreview().map(({ item, content }) => [item, content]));
    if (!edits.size) return;
    for (const tab of tabs()) {
      if (tab.dirty && !edits.has(tab.item)) edits.set(tab.item, formattedContent(tab.item, tab.content));
    }
    const batch = [...edits].map(([item, content]) => ({ item, content }));
    if (batch.length === 1) props.onSave(batch[0]!.item, batch[0]!.content);
    else props.onSaveBatch(batch);
  };

  const openSearchHit = async (hit: SearchHit) => {
    await openFile(hit.item);
    const file = tabs().find((tab) => tab.item === hit.item);
    const content = file?.content ?? searchDocuments().get(hit.item);
    if (!content) return;
    setActiveItem(hit.item);
    requestAnimationFrame(() => {
      const offset = content.split("\n").slice(0, hit.line - 1).reduce((sum, line) => sum + line.length + 1, 0);
      view?.dispatch({ selection: { anchor: offset }, scrollIntoView: true });
      view?.focus();
    });
  };

  const discardAll = () => {
    if (dirtyCount() && !window.confirm("Discard all unsaved editor changes?")) return;
    props.onCancel();
  };

  const openHistory = () => {
    if (dirtyCount() && !window.confirm("Discard unsaved editor changes and open file history?")) return;
    props.onOpenHistory(activeItem());
  };

  const TreeNode: Component<{ entry: GitEntry; depth?: number }> = (nodeProps) => {
    const depth = () => nodeProps.depth ?? 0;
    const isOpen = () => expanded().has(nodeProps.entry.path);
    const children = () => folderEntries()[nodeProps.entry.path] ?? [];
    const isFolder = () => nodeProps.entry.kind === "directory";
    return <>
      <div class="git-editor-tree-row" style={{ "--tree-depth": depth() }}>
        <button type="button" class={activeItem() === nodeProps.entry.path ? "git-editor-tree-item active" : "git-editor-tree-item"}
          aria-expanded={isFolder() ? (isOpen() ? "true" : "false") : undefined} title={nodeProps.entry.path}
          onClick={() => isFolder() ? void toggleFolder(nodeProps.entry.path) : void openFile(nodeProps.entry.path)}>
          <span class="git-editor-tree-caret">{isFolder() ? (folderBusy().has(nodeProps.entry.path) ? "·" : isOpen() ? "⌄" : "›") : ""}</span>
          <span class="git-editor-tree-icon" aria-hidden="true">{isFolder() ? (isOpen() ? "▾" : "▸") : loadingFile() === nodeProps.entry.path ? "…" : extension(nodeProps.entry.path).toUpperCase().slice(0, 1) || "·"}</span>
          <span class="git-editor-tree-name">{nodeProps.entry.name}</span>
          <Show when={tabs().find((tab) => tab.item === nodeProps.entry.path)?.dirty}><i class="git-editor-dirty-dot" aria-label="Unsaved changes" /></Show>
        </button>
      </div>
      <Show when={isFolder() && isOpen()}>
        <Show when={children().length} fallback={folderBusy().has(nodeProps.entry.path) ? <div class="git-editor-tree-empty" style={{ "--tree-depth": depth() + 1 }}>Loading…</div> : <div class="git-editor-tree-empty" style={{ "--tree-depth": depth() + 1 }}>Empty folder</div>}>
          <For each={children()}>{(entry) => <TreeNode entry={entry} depth={depth() + 1} />}</For>
        </Show>
      </Show>
    </>;
  };

  onSettled(() => {
    const first = { item: props.item, content: props.text, saved: props.text, state: stateFor(props.item, props.text), dirty: false };
    setTabs([first]);
    view = new EditorView({ parent: host, state: first.state });
    void loadFolder("").catch((error) => setSearchMessage(error instanceof Error ? error.message : "Repository tree is unavailable."));
    return () => { view?.destroy(); view = undefined; };
  });

  createEffect(() => tabs().find((entry) => entry.item === activeItem()), (tab) => {
    if (view && tab && view.state !== tab.state) {
      view.setState(tab.state);
      const line = tab.state.doc.lineAt(tab.state.selection.main.head);
      setCursor({ line: line.number, column: tab.state.selection.main.head - line.from + 1 });
    }
  });

  return <section class="git-editor-workbench" aria-label="Code editor">
    <header class="git-editor-header">
      <div class="git-editor-heading">
        <span class="git-editor-mark" aria-hidden="true">{`</>`}</span>
        <div><strong>Code workspace</strong><small title={props.repositoryPath}>{props.repositoryPath}</small></div>
        <span class="git-editor-ref"><span />{props.revision.replace(/^refs\/heads\//, "")}</span>
        <span class="git-editor-local-state" title="Changes stay in this editor until you commit them. Live co-editing is not available for Git files yet."><i />Local draft</span>
      </div>
      <div class="git-editor-actions">
        <button type="button" class="git-editor-button quiet" onClick={openHistory}>History</button>
        <span class="git-editor-save-state">{dirtyCount() ? `${dirtyCount()} unsaved` : "All changes saved"}</span>
        <button type="button" class="git-editor-button quiet" onClick={discardAll}>Close editor</button>
        <button type="button" class="git-editor-button primary" disabled={!dirtyCount()} onClick={saveChanges}>Commit {dirtyCount() || "changes"}</button>
      </div>
    </header>

    <div class="git-editor-layout">
      <aside class="git-editor-sidebar" aria-label="Repository files">
        <div class="git-editor-sidebar-title"><span>EXPLORER</span><span>{tree().length ? `${tree().length} items` : ""}</span></div>
        <div class="git-editor-tree">
          <Show when={tree().length} fallback={<div class="git-editor-tree-empty root">{folderBusy().has("") ? "Loading repository…" : "No files in this revision."}</div>}>
            <For each={tree()}>{(entry) => <TreeNode entry={entry} />}</For>
          </Show>
        </div>
        <button type="button" class="git-editor-search-launch" onClick={() => openPanel("find")}>
          <span aria-hidden="true">⌕</span><span>Search in files</span><kbd>Ctrl ⇧ F</kbd>
        </button>
      </aside>

      <main class="git-editor-main">
        <div class="git-editor-toolbar">
          <div class="git-editor-tabs" role="tablist" aria-label="Open files">
            <For each={tabs()}>{(tab) => <div class="git-editor-tab-wrap">
              <button type="button" role="tab" aria-selected={activeItem() === tab.item ? "true" : "false"}
                class={activeItem() === tab.item ? "git-editor-tab active" : "git-editor-tab"}
                onClick={() => setActiveItem(tab.item)} title={tab.item}>
                <span class="git-editor-file-icon">{extension(tab.item).toUpperCase().slice(0, 2) || "TX"}</span>
                <span>{shortName(tab.item)}</span>{tab.dirty && <i class="git-editor-dirty-dot" aria-label="Unsaved" />}
              </button>
              <button type="button" class="git-editor-tab-close" aria-label={`Close ${shortName(tab.item)}`} onClick={() => closeTab(tab.item)}>×</button>
            </div>}</For>
          </div>
          <div class="git-editor-toolbar-tools">
            <button type="button" class="git-editor-tool" onClick={() => openPanel("find")} title="Find in file (Ctrl+F)">Find</button>
            <button type="button" class="git-editor-tool" onClick={() => openPanel("replace")} title="Replace across repository (Ctrl+H)">Replace</button>
            <button type="button" class="git-editor-tool" onClick={() => openPanel("symbols")} title="Go to symbol (Ctrl+Shift+O)">Symbols</button>
            <button type="button" class="git-editor-tool" onClick={() => openPanel("line")} title="Go to line (Ctrl+G)">Go to line</button>
          </div>
        </div>

        <Show when={panel()}>
          <div class="git-editor-command" aria-label="Editor command panel">
            <Show when={panel() === "find" || panel() === "replace"}>
              <div class="git-editor-search-fields">
                <label class="git-editor-searchbox"><span aria-hidden="true">⌕</span><input ref={findInput} value={searchText()} placeholder={panel() === "replace" ? "Find across files…" : "Find in file…"}
                  onInput={(event) => { setSearchText(event.currentTarget.value); setSearchMessage(""); setReplacementPreview([]); }}
                  onKeyDown={(event) => { if (event.key === "Enter" && panel() === "find") findNext(event.shiftKey ? -1 : 1); if (event.key === "Escape") setPanel(null); }} /></label>
                <Show when={panel() === "replace"}><input class="git-editor-replacebox" value={replaceText()} placeholder="Replace with…" onInput={(event) => { setReplaceText(event.currentTarget.value); setReplacementPreview([]); }} /></Show>
                <label class="git-editor-case"><input type="checkbox" checked={caseSensitive()} onChange={(event) => { setCaseSensitive(event.currentTarget.checked); setReplacementPreview([]); }} />Aa</label>
                <Show when={panel() === "find"}><button type="button" class="git-editor-tool" onClick={() => findNext(-1)} aria-label="Previous match">↑</button><button type="button" class="git-editor-tool" onClick={() => findNext()} aria-label="Next match">↓</button></Show>
                <Show when={panel() === "replace"}><button type="button" class="git-editor-button primary compact" disabled={searchBusy()} onClick={() => void replaceWorkspace()}>{searchBusy() ? "Searching…" : replacementPreview().length ? "Refresh preview" : "Preview replacement"}</button></Show>
                <button type="button" class="git-editor-dismiss" onClick={() => setPanel(null)} aria-label="Close search">×</button>
              </div>
              <Show when={panel() === "find" && searchText()}>
                <div class="git-editor-search-results-head"><span>Repository matches</span><button type="button" class="git-editor-tool" disabled={searchBusy()} onClick={() => void searchWorkspace()}>{searchBusy() ? "Searching…" : "Search files"}</button></div>
        <Show when={searchTruncated()}><p class="git-editor-search-note">Search reached its repository scan limit. Refine your query for a complete result set.</p></Show>
                <div class="git-editor-search-results">
                  <For each={searchHits()}>{(hit) => <button type="button" class="git-editor-hit" onClick={() => void openSearchHit(hit)}>
                    <span><strong>{shortName(hit.item)}</strong><small>{hit.item}:{hit.line}</small></span><code>{hit.text || "(blank line)"}</code>
                  </button>}</For>
                  <Show when={!searchBusy() && searchMessage()}><p class="git-editor-search-note">{searchMessage()}</p></Show>
                </div>
              </Show>
            </Show>
            <Show when={panel() === "replace" && replacementPreview().length}>
              <div class="git-editor-replace-preview">
                <div class="git-editor-replace-preview-head"><span><strong>{replacementPreview().reduce((sum, edit) => sum + edit.count, 0)}</strong> replacements in <strong>{replacementPreview().length}</strong> files</span><button type="button" class="git-editor-tool" onClick={() => setReplacementPreview([])}>Clear preview</button></div>
                <div class="git-editor-replace-files"><For each={replacementPreview()}>{(edit) => <div>
                  <span class="git-editor-file-icon">{extension(edit.item).toUpperCase().slice(0, 2) || "TX"}</span><code class="git-editor-replace-path">{edit.item}</code><small>{edit.count} changes</small>
                  <code class="git-editor-replace-diff"><span>{edit.before || "(blank line)"}</span><i aria-hidden="true">→</i><strong>{edit.after || "(blank line)"}</strong></code>
                </div>}</For></div>
                <div class="git-editor-replace-footer"><span>These edits will be grouped into one commit.</span><button type="button" class="git-editor-button primary compact" onClick={applyReplacement}>Review commit</button></div>
              </div>
            </Show>
            <Show when={panel() === "line"}>
              <form class="git-editor-line-form" onSubmit={(event) => { event.preventDefault(); goToLine(Number(lineInput.value)); }}>
                <label for="git-editor-line">Go to line</label><input id="git-editor-line" ref={lineInput} type="number" min="1" max={activeFile()?.state.doc.lines ?? 1} placeholder="Line number" />
                <button type="submit" class="git-editor-button primary compact">Open</button><button type="button" class="git-editor-dismiss" onClick={() => setPanel(null)} aria-label="Close">×</button>
              </form>
            </Show>
            <Show when={panel() === "symbols"}>
              <div class="git-editor-symbols"><input ref={findInput} value={symbolText()} placeholder="Filter symbols…" onInput={(event) => setSymbolText(event.currentTarget.value)} onKeyDown={(event) => { if (event.key === "Escape") setPanel(null); }} />
                <button type="button" class="git-editor-dismiss" onClick={() => setPanel(null)} aria-label="Close">×</button></div>
              <div class="git-editor-symbol-results"><For each={symbols()}>{(symbol) => <button type="button" onClick={() => goToSymbol(symbol.line)}><strong>{symbol.name}</strong><small>line {symbol.line}</small><code>{symbol.text}</code></button>}</For></div>
            </Show>
          </div>
        </Show>

        <div class="git-editor-breadcrumb"><For each={activeItem().split("/")}>{(part, index) => <><span>{part}</span><Show when={index() < activeItem().split("/").length - 1}><i>/</i></Show></>}</For></div>
        <div class="git-editor-surface" ref={host} />
        <footer class="git-editor-status"><span>{activeFile()?.dirty ? "Modified" : "Read from selected revision"}</span><span>{extension(activeItem()).toUpperCase() || "PLAIN TEXT"}</span><span>UTF-8</span><span>Ln {cursor().line}, Col {cursor().column}</span>
          <Show when={searchMessage() && panel() !== "find"}><span class="git-editor-status-message">{searchMessage()}</span></Show>
        </footer>
      </main>
    </div>
  </section>;
}
