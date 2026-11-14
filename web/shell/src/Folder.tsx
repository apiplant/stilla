import { FolderPasswordDialog } from "./FolderPassword";
// The folder view (doc 05): list / grid / columns, selection, context menu,
// drag and drop (move, copy with Alt, upload from the desktop), live updates,
// and the folder as it was at a past date (doc 16).

import { For, Show, createMemo, createSignal, onSettled, untrack } from "solid-js";
import { ApiError, type AsOf, type FileMeta, type Template } from "@stilla/sdk";
import {
  Button,
  ConfirmDialog,
  EmptyState,
  Icon,
  Menu,
  PromptDialog,
  Spinner,
  toast,
  type MenuEntry,
  type IconName,
} from "@stilla/ui";
import { EntryView, type ViewMode } from "./files/EntryView";
import type { InspectorTab } from "./files/Inspector";
import { iconFor } from "./files/icons";
import { formatSize, formatTime, joinPath, nameOf } from "./format";
import { fileHref, navigate } from "./router";
import { AccessDialog } from "./People";
import { ShareDialog } from "./Share";
import { useSession } from "./session";

export { iconFor };

const DRAG_TYPE = "application/x-stilla-paths";
const VIEW_KEY = "stilla.view";
const [fileClipboard, setFileClipboard] = createSignal<{ workspace?: string; paths: string[]; move: boolean }>();
type Mode = ViewMode | "columns";

interface UploadState {
  name: string;
  sent: number;
  total: number;
}

type DialogState =
  | { kind: "mkdir" | "automation" }
  | { kind: "rename"; entry: FileMeta }
  | { kind: "delete"; entries: FileMeta[] }
  | { kind: "template"; template: Template }
  | { kind: "mount"; provider: MountProvider }
  | { kind: "access"; entry: FileMeta }
  | { kind: "share"; entry: FileMeta };

/** A kind of mount an installed plugin offers (`GET /api/mounts/providers`). */
interface MountProvider {
  id: string;
  name: string;
  description: string;
  example: string;
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

function savedMode(): Mode {
  try {
    const m = localStorage.getItem(VIEW_KEY);
    return m === "grid" || m === "columns" ? m : "list";
  } catch {
    return "list";
  }
}

/** A copy name that is free in `names`: `a.txt` → `a copy.txt`, `a copy 2.txt`, … */
function copyName(name: string, names: Set<string>): string {
  const dot = name.lastIndexOf(".");
  const [stem, ext] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ""];
  for (let i = 1; ; i++) {
    const candidate = `${stem} copy${i > 1 ? ` ${i}` : ""}${ext}`;
    if (!names.has(candidate)) return candidate;
  }
}

/** What a context menu and a drop do to entries; shared by the folder,
 * Starred, Recent and Search. */
export function useEntryActions(opts: {
  reload: () => Promise<void> | void;
  onInspect: (path: string, tab: InspectorTab) => void;
}) {
  const session = useSession();
  const client = session.client;
  const run = async (what: string, work: () => Promise<unknown>) => {
    try {
      await work();
      await opts.reload();
    } catch (e) {
      toast(`${what}: ${message(e)}`, { error: true });
    }
  };
  const trash = (list: FileMeta[]) =>
    run("Delete", async () => {
      const res = await client.delete(list.map((e) => e.path));
      const failed = res.results.filter((r) => !r.ok);
      if (failed.length) throw new Error(failed.map((f) => `${nameOf(f.path)}: ${f.error}`).join(", "));
      const ids = res.results.flatMap((r) => (r.trash_id ? [r.trash_id] : []));
      toast(list.length === 1 ? `Moved “${list[0]!.name}” to the trash` : `Moved ${list.length} items to the trash`, {
        action: {
          label: "Undo",
          run: async () => {
            await client.untrash(ids);
            await opts.reload();
          },
        },
      });
    });
  const move = (paths: string[], dir: string, copy: boolean) =>
    run(copy ? "Copy" : "Move", async () => {
      let done = 0;
      for (const p of paths) {
        const to = joinPath(dir, nameOf(p));
        if (to === p || dir === p || dir.startsWith(p + "/")) continue;
        if (copy) await client.copy(p, to);
        else await client.move(p, to);
        done++;
      }
      if (done)
        toast(
          `${copy ? "Copied" : "Moved"} ${done === 1 ? `“${nameOf(paths[0]!)}”` : `${done} items`} to ${dir === "/" ? "Home" : nameOf(dir)}`,
        );
    });
  const star = (entry: FileMeta) => run("Star", () => client.star(entry.path, !entry.starred));
  const download = (entry: FileMeta) => {
    const a = document.createElement("a");
    a.href = client.rawUrl(entry.path, true);
    a.download = entry.name;
    a.click();
  };
  // Media directories (doc 19): any folder can become one.
  const hasMedia = () => session.plugins().some((p) => p.id === "media");
  const mediaKinds: [string, string][] = [
    ["movies", "Movies"],
    ["tv", "TV shows"],
    ["music", "Music"],
    ["videos", "Clips"],
    ["photos", "Photos"],
    ["games", "Games"],
    ["ebooks", "eBooks"],
  ];
  const mediaMenu = (entry: FileMeta): MenuEntry[] => {
    if (entry.kind !== "dir" || !hasMedia()) return [];
    if (entry.mime === "inode/x-stilla-media")
      return [
        "separator",
        {
          label: "Stop being a media directory",
          icon: "folder",
          onSelect: () => void run("Stop being a media directory", () => client.post("/p/media/disable", { path: entry.path })),
        },
      ];
    if (entry.mime !== "inode/directory") return [];
    return [
      "separator",
      ...mediaKinds.map(([kind, label]) => ({
        label: `Make a media directory: ${label}`,
        icon: (kind === "music" ? "music" : kind === "games" ? "gamepad" : kind === "ebooks" ? "book" : "video") as IconName,
        onSelect: () =>
          void run("Make a media directory", async () => {
            await client.post("/p/media/enable", { path: entry.path, kind });
            navigate(fileHref(entry.path));
          }),
      })),
    ];
  };
  const menuFor = (entry: FileMeta, extra: { rename?: () => void; duplicate?: () => void; remove: () => void }): MenuEntry[] => [
    { label: "Open", icon: entry.kind === "dir" ? "folder" : "file", onSelect: () => navigate(fileHref(entry.path)) },
    ...(entry.kind === "file" ? [{ label: "Download", icon: "download" as const, onSelect: () => download(entry) }] : []),
    { label: entry.starred ? "Unstar" : "Star", icon: "star", onSelect: () => void star(entry) },
    "separator",
    ...(extra.rename ? [{ label: "Rename", icon: "pencil" as const, onSelect: extra.rename }] : []),
    ...(extra.duplicate ? [{ label: "Duplicate", icon: "copy" as const, onSelect: extra.duplicate }] : []),
    { label: "Details", icon: "info", onSelect: () => opts.onInspect(entry.path, "details") },
    ...(entry.kind === "file" ? [{ label: "History", icon: "history" as const, onSelect: () => opts.onInspect(entry.path, "history") }] : []),
    ...mediaMenu(entry),
    "separator",
    { label: "Move to trash", icon: "trash", danger: true, onSelect: extra.remove },
  ];
  return { run, trash, move, star, download, menuFor };
}

/** The paths an internal drag carries. */
export function dragPaths(e: DragEvent): string[] | undefined {
  const raw = e.dataTransfer?.getData(DRAG_TYPE);
  return raw ? (JSON.parse(raw) as string[]) : undefined;
}

export function Folder(props: { path: string; onInspect: (path: string, tab: InspectorTab) => void }) {
  const session = useSession();
  const client = session.client;

  const [entries, setEntries] = createSignal<FileMeta[] | undefined>(undefined);
  const [error, setError] = createSignal("");
  const [selected, setSelected] = createSignal<Set<string>>(new Set());
  const [anchor, setAnchor] = createSignal<string | undefined>();
  const [menu, setMenu] = createSignal<{ x: number; y: number; items: MenuEntry[] } | undefined>();
  const [folderPasswordPath, setFolderPasswordPath] = createSignal<string>();
  const [dialog, setDialog] = createSignal<DialogState | undefined>();
  const [uploads, setUploads] = createSignal<UploadState[]>([]);
  const [dragging, setDragging] = createSignal(false);
  const [dropTarget, setDropTarget] = createSignal<string | undefined>();
  const [mode, setModeSignal] = createSignal<Mode>(savedMode());
  const [asOf, setAsOf] = createSignal<string | undefined>();
  let fileInput: HTMLInputElement | undefined;

  const setMode = (m: Mode) => {
    setModeSignal(m);
    try {
      localStorage.setItem(VIEW_KEY, m);
    } catch {
      /* private mode */
    }
  };

  const templates = createMemo(() => session.plugins().flatMap((p) => p.templates));
  const [mountKinds, setMountKinds] = createSignal<MountProvider[]>([]);
  // What the caller may do here (doc 12): read-only folders hide New/Upload.
  const [here, setHere] = createSignal<{ access: "none" | "read" | "write"; admin: boolean }>({ access: "write", admin: false });
  void client
    .fetch(`/api/access?path=${encodeURIComponent(untrack(() => props.path))}`)
    .then((r) => (r.ok ? r.json() : undefined))
    .then((r) => r && setHere(r))
    .catch(() => {});
  const canWrite = () => here().access === "write";
  void client
    .fetch("/api/mounts/providers")
    .then((r) => (r.ok ? r.json() : { providers: [] }))
    .then((r: { providers: MountProvider[] }) => setMountKinds(r.providers))
    .catch(() => {});
  const names = () => new Set((entries() ?? []).map((e) => e.name));

  let loadSeq = 0;
  const load = async () => {
    const seq = ++loadSeq;
    const path = untrack(() => props.path);
    try {
      const all: FileMeta[] = [];
      let cursor: string | undefined;
      do {
        const page = await client.list(path, { cursor, limit: 100000 });
        all.push(...page.entries);
        cursor = page.next_cursor;
      } while (cursor);
      if (seq !== loadSeq) return;
      setEntries(all);
      setError("");
      const present = new Set(all.map((e) => e.path));
      setSelected((s) => new Set([...s].filter((p) => present.has(p))));
    } catch (e) {
      if (seq === loadSeq) setError(message(e));
    }
  };

  let pending: ReturnType<typeof setTimeout> | undefined;
  const soon = () => {
    clearTimeout(pending);
    pending = setTimeout(load, 150);
  };
  onSettled(() => {
    void load();
    const stop = client.events(() => soon(), { path: untrack(() => props.path), onReset: soon });
    return () => {
      stop();
      clearTimeout(pending);
    };
  });

  const actions = useEntryActions({ reload: load, onInspect: props.onInspect });
  const selectedEntries = () => (entries() ?? []).filter((e) => selected().has(e.path));

  const click = (e: MouseEvent, entry: FileMeta) => {
    const list = entries() ?? [];
    if (e.shiftKey && anchor()) {
      const a = list.findIndex((x) => x.path === anchor());
      const b = list.findIndex((x) => x.path === entry.path);
      const [from, to] = a < b ? [a, b] : [b, a];
      setSelected(new Set(list.slice(from, to + 1).map((x) => x.path)));
      return;
    }
    if (e.metaKey || e.ctrlKey) {
      setSelected((s) => {
        const next = new Set(s);
        if (next.has(entry.path)) next.delete(entry.path);
        else next.add(entry.path);
        return next;
      });
    } else {
      setSelected(new Set([entry.path]));
    }
    setAnchor(entry.path);
  };

  const open = (entry: FileMeta) => navigate(fileHref(entry.path));

  const mkdir = (name: string) => actions.run("New folder", () => client.mkdir(joinPath(props.path, name)));
  const rename = (entry: FileMeta, name: string) =>
    name === entry.name ? Promise.resolve() : actions.run("Rename", () => client.move(entry.path, joinPath(props.path, name)));
  const duplicate = (entry: FileMeta) =>
    actions.run("Duplicate", () => client.copy(entry.path, joinPath(props.path, copyName(entry.name, names()))));
  /** `<name>.mount` with the provider's example settings, opened to edit. */
  const newMount = (p: MountProvider, name: string) =>
    actions.run("New mount", async () => {
      const file = joinPath(props.path, `${name.replace(/\.mount$/i, "")}.mount`);
      const body = `# ${p.name}: ${p.description}\n# Save to update the folder next to this file.\nprovider = "${p.id}"\n${p.example}`;
      await client.write(file, body);
      navigate(fileHref(file));
    });

  const fromTemplate = (template: Template, name: string) =>
    actions.run(template.label, async () => {
      const created = await client.create(joinPath(props.path, name), template.id);
      navigate(fileHref(created.path));
    });

  const upload = async (files: File[], into = untrack(() => props.path)) => {
    for (const file of files) {
      const rel = (file as File & { webkitRelativePath?: string }).webkitRelativePath || file.name;
      const target = joinPath(into, rel);
      const state: UploadState = { name: rel, sent: 0, total: file.size };
      setUploads((u) => [...u, state]);
      try {
        await client.upload(target, file, {
          overwrite: false,
          onProgress: (p) => setUploads((u) => u.map((x) => (x.name === state.name ? { ...x, sent: p.sent } : x))),
        });
      } catch (e) {
        const exists = e instanceof ApiError && e.status === 409;
        toast(`${rel}: ${exists ? "a file with that name already exists" : message(e)}`, { error: true });
      } finally {
        setUploads((u) => u.filter((x) => x.name !== state.name));
      }
    }
    await load();
  };

  const clipboard = () => fileClipboard()?.workspace === session.workspace()?.id ? fileClipboard() : undefined;
  const paste = (dir = props.path) => {
    const pending = clipboard();
    if (!pending || !canWrite()) return;
    void actions.run(pending.move ? "Move" : "Copy", async () => {
      let clipboardVersion = pending;
      const occupied = new Set<string>();
      if (!pending.move) {
        let cursor: string | undefined;
        do {
          const page = await client.list(dir, { cursor, limit: 100000, hidden: true });
          for (const entry of page.entries) occupied.add(entry.name);
          cursor = page.next_cursor;
        } while (cursor);
      }
      for (const path of pending.paths) {
        const target = joinPath(dir, nameOf(path));
        if (dir === path || dir.startsWith(path + "/") || (pending.move && target === path)) continue;
        if (pending.move) {
          await client.move(path, target);
          if (fileClipboard() === clipboardVersion) {
            clipboardVersion = { ...clipboardVersion, paths: clipboardVersion.paths.filter((item) => item !== path) };
            setFileClipboard(clipboardVersion);
          }
        } else {
          const name = occupied.has(nameOf(path)) ? copyName(nameOf(path), occupied) : nameOf(path);
          await client.copy(path, joinPath(dir, name));
          occupied.add(name);
        }
      }
    });
  };
  const transferMenu = (items: FileMeta[]): MenuEntry[] => [
    { label: "Copy", icon: "copy", onSelect: () => setFileClipboard({ workspace: session.workspace()?.id, paths: items.map((item) => item.path), move: false }) },
    ...(canWrite() ? [{ label: "Move…", icon: "folder" as const, onSelect: () => {
      setFileClipboard({ workspace: session.workspace()?.id, paths: items.map((item) => item.path), move: true });
      toast("Open the destination folder and choose Paste");
    } }] : []),
  ];

  const itemMenu = (entry: FileMeta): MenuEntry[] => {
    if (selected().size > 1 && selected().has(entry.path)) {
      const list = selectedEntries();
      return [
        ...transferMenu(list),
        { label: `Move ${list.length} items to trash`, icon: "trash", danger: true, onSelect: () => setDialog({ kind: "delete", entries: list }) },
      ];
    }
    if (entry.mime === "inode/x-stilla-mount") {
      // A folder shown by `<name>.mount`: its settings are that file.
      const file = { ...entry, path: `${entry.path}.mount`, name: `${entry.name}.mount`, kind: "file" as const };
      return [
        { label: "Open", icon: "folder", onSelect: () => navigate(fileHref(entry.path)) },
        { label: "Mount settings", icon: "settings", onSelect: () => navigate(fileHref(file.path)) },
        { label: "Refresh", icon: "refresh", onSelect: () => void actions.run("Refresh", () => client.fetch(`/api/fs/list?path=${encodeURIComponent(entry.path)}&fresh=true`).then(load)) },
        "separator",
        { label: "Remove mount", icon: "trash", danger: true, onSelect: () => setDialog({ kind: "delete", entries: [file as FileMeta] }) },
      ];
    }
    const base = actions.menuFor(entry, {
      rename: canWrite() ? () => setDialog({ kind: "rename", entry }) : undefined,
      duplicate: canWrite() ? () => void duplicate(entry) : undefined,
      remove: () => setDialog({ kind: "delete", entries: [entry] }),
    });
    const extra: MenuEntry[] = [
      ...transferMenu([entry]),
      ...(entry.kind === "dir" && clipboard()?.paths.length && canWrite() ? [{ label: "Paste into folder", onSelect: () => paste(entry.path) }] : []),
      ...(entry.kind === "dir" && session.admin() ? [{ label: "Folder password", icon: "lock" as const, onSelect: () => setFolderPasswordPath(entry.path) }] : []),
      ...(canWrite() ? [{ label: "Share link…", icon: "upload" as const, onSelect: () => setDialog({ kind: "share", entry }) }] : []),
      ...(here().admin ? [{ label: "Access…", icon: "lock" as const, onSelect: () => setDialog({ kind: "access", entry }) }] : []),
    ];
    return [...base.slice(0, -2), ...extra, ...base.slice(-2)];
  };

  const newMenu = (): MenuEntry[] => [
    ...(clipboard()?.paths.length && canWrite() ? [{ label: "Paste", onSelect: () => paste() }] : []),
    { label: "Folder", icon: "folderPlus", onSelect: () => setDialog({ kind: "mkdir" }) },
    { label: "Upload files", icon: "upload", onSelect: () => fileInput?.click() },
    ...(templates().length ? (["separator"] as MenuEntry[]) : []),
    ...templates().map((t) => ({ label: t.label, icon: "sparkle" as const, onSelect: () => setDialog({ kind: "template", template: t }) })),
    ...(mountKinds().length ? (["separator"] as MenuEntry[]) : []),
    ...mountKinds().map((p) => ({ label: `Mount: ${p.name}`, icon: "cloud" as const, onSelect: () => setDialog({ kind: "mount", provider: p }) })),
  ];

  // --- drag and drop -------------------------------------------------------

  const dragStart = (e: DragEvent, entry: FileMeta) => {
    const paths = selected().has(entry.path) ? [...selected()] : [entry.path];
    if (!selected().has(entry.path)) setSelected(new Set([entry.path]));
    e.dataTransfer?.setData(DRAG_TYPE, JSON.stringify(paths));
    e.dataTransfer?.setData("text/plain", paths.join("\n"));
    if (e.dataTransfer) e.dataTransfer.effectAllowed = "copyMove";
  };
  const dragOverEntry = (e: DragEvent, entry: FileMeta) => {
    if (entry.kind !== "dir") return;
    const types = e.dataTransfer?.types ?? [];
    if (!types.includes(DRAG_TYPE) && !types.includes("Files")) return;
    if (types.includes(DRAG_TYPE) && selected().has(entry.path)) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.dataTransfer) e.dataTransfer.dropEffect = e.altKey ? "copy" : "move";
    setDropTarget(entry.path);
  };
  const dropOnEntry = (e: DragEvent, entry: FileMeta) => {
    if (entry.kind !== "dir") return;
    e.preventDefault();
    e.stopPropagation();
    setDropTarget(undefined);
    setDragging(false);
    const paths = dragPaths(e);
    if (paths) void actions.move(paths, entry.path, e.altKey);
    else {
      const files = [...(e.dataTransfer?.files ?? [])];
      if (files.length) void upload(files, entry.path);
    }
  };

  const onKey = (e: KeyboardEvent) => {
    if ((e.target as HTMLElement).closest("input, textarea, select, [contenteditable]") || dialog() || asOf()) return;
    const list = selectedEntries();
    if ((e.key === "Delete" || e.key === "Backspace") && list.length) {
      e.preventDefault();
      setDialog({ kind: "delete", entries: list });
    } else if (e.key === "F2" && list.length === 1) {
      setDialog({ kind: "rename", entry: list[0]! });
    } else if (e.key === "Enter" && list.length === 1) {
      open(list[0]!);
    } else if (e.key === "a" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      setSelected(new Set((entries() ?? []).map((x) => x.path)));
    } else if (e.key === "Escape") {
      setSelected(new Set<string>());
    } else if (e.key === " " && list.length === 1) {
      e.preventDefault();
      props.onInspect(list[0]!.path, "details");
    }
  };
  onSettled(() => {
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  return (
    <section
      class={["folder", { dragging: dragging() }]}
      onDragOver={(e) => {
        if (e.dataTransfer?.types.includes("Files")) {
          e.preventDefault();
          setDragging(true);
        }
      }}
      onDragLeave={(e) => {
        if (e.currentTarget === e.target) setDragging(false);
      }}
      onDrop={(e) => {
        e.preventDefault();
        setDragging(false);
        const files = [...(e.dataTransfer?.files ?? [])];
        if (files.length) void upload(files);
      }}
      onContextMenu={(e) => {
        if ((e.target as HTMLElement).closest(".row, .tile, .column-item")) return;
        e.preventDefault();
        setMenu({ x: e.clientX, y: e.clientY, items: newMenu() });
      }}
      onClick={(e) => {
        if (!(e.target as HTMLElement).closest(".row, .tile, .column-item")) setSelected(new Set<string>());
      }}
    >
      <header class="toolbar">
        <Breadcrumbs path={props.path} onDropPaths={(paths, dir, copy) => void actions.move(paths, dir, copy)} />
        <div class="toolbar-actions">
          <Show when={selected().size > 0}>
            <Button icon="more" title="File actions" onClick={(event) => {
              const entry = selectedEntries()[0];
              const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
              if (entry) setMenu({ x: rect.left, y: rect.bottom + 6, items: itemMenu(entry) });
            }} />
            <span class="muted small">{selected().size} selected</span>
          </Show>
          <div class="segmented" role="radiogroup" aria-label="View">
            <button class={{ on: mode() === "list" }} title="List" aria-label="List" onClick={() => setMode("list")}>
              <Icon name="list" />
            </button>
            <button class={{ on: mode() === "grid" }} title="Grid" aria-label="Grid" onClick={() => setMode("grid")}>
              <Icon name="grid" />
            </button>
            <button class={{ on: mode() === "columns" }} title="Columns" aria-label="Columns" onClick={() => setMode("columns")}>
              <Icon name="columns" />
            </button>
          </div>
          <Button
            icon="clock"
            title="This folder at an earlier date"
            onClick={() => setAsOf(asOf() ? undefined : localInput(new Date(Date.now() - 3600_000)))}
          />
          <Button icon="info" title="Details" onClick={() => props.onInspect(selectedEntries()[0]?.path ?? props.path, "details")} />
          <Show when={here().admin && props.path !== "/"}>
            <Button icon="lock" title="Who may see and change this folder" onClick={() => setDialog({ kind: "access", entry: { path: props.path, name: nameOf(props.path), kind: "dir" } as FileMeta })} />
          </Show>
          <Show
            when={canWrite()}
            fallback={
              <span class="muted small view-only" title="You can open and download files here, not change them">
                <Icon name="lock" /> View only
              </span>
            }
          >
            <Show when={clipboard()?.paths.length}><Button onClick={() => paste()}>Paste</Button></Show>
            <Button icon="upload" onClick={() => fileInput?.click()}>
              Upload
            </Button>
            <Button
              icon="plus"
              variant="primary"
              onClick={(e) => {
                const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
                setMenu({ x: r.right - 200, y: r.bottom + 6, items: newMenu() });
              }}
            >
              New
            </Button>
          </Show>
        </div>
        <input
          ref={(el) => (fileInput = el)}
          type="file"
          multiple
          hidden
          onChange={(e) => {
            const files = [...(e.currentTarget.files ?? [])];
            e.currentTarget.value = "";
            void upload(files);
          }}
        />
      </header>

      <Show when={asOf()}>{(at) => <AsOfView path={props.path} at={at()} onAt={setAsOf} onRestored={load} />}</Show>

      <Show when={!asOf()}>
        <Show when={!error()} fallback={<EmptyState icon="x" title="This folder could not be opened">{error()}</EmptyState>}>
          <Show when={entries()} fallback={<div class="center"><Spinner /></div>}>
            {(list) => (
              <Show
                when={mode() !== "columns"}
                fallback={<Columns path={props.path} onMenu={(x, y, e) => setMenu({ x, y, items: itemMenu(e) })} />}
              >
                <Show
                  when={list().length > 0}
                  fallback={
                    <EmptyState icon="folder" title="This folder is empty">
                      <span>Drop files here, or use New.</span>
                    </EmptyState>
                  }
                >
                  <EntryView
                    entries={list()}
                    mode={mode() === "grid" ? "grid" : "list"}
                    selected={selected()}
                    dropTarget={dropTarget()}
                    onClick={click}
                    onOpen={open}
                    onMenu={(x, y, entry) => {
                      if (!selected().has(entry.path)) setSelected(new Set([entry.path]));
                      setMenu({ x, y, items: itemMenu(entry) });
                    }}
                    onDragStart={dragStart}
                    onDragOverEntry={dragOverEntry}
                    onDragLeaveEntry={() => setDropTarget(undefined)}
                    onDropOnEntry={dropOnEntry}
                  />
                </Show>
              </Show>
            )}
          </Show>
        </Show>
      </Show>

      <Show when={uploads().length > 0}>
        <div class="uploads">
          <For each={uploads()}>
            {(u) => (
              <div class="upload">
                <span class="upload-name">{u.name}</span>
                <progress max={u.total || 1} value={u.sent} />
              </div>
            )}
          </For>
        </div>
      </Show>

      <Show when={dragging() && !dropTarget()}>
        <div class="dropzone">
          <Icon name="upload" size={28} />
          Drop to upload into {props.path === "/" ? "Home" : nameOf(props.path)}
        </div>
      </Show>

      <Show when={menu()}>{(m) => <Menu x={m().x} y={m().y} items={m().items} onClose={() => setMenu(undefined)} />}</Show>
      <Show when={folderPasswordPath()}>{(path) => <FolderPasswordDialog path={path()} onSaved={() => window.location.reload()} onClose={() => setFolderPasswordPath(undefined)} />}</Show>

      <Show when={dialog()}>
        {(d) => {
          const close = () => setDialog(undefined);
          const state = d();
          switch (state.kind) {
            case "automation":
              return <PromptDialog title="New automation" initial="Untitled automation" confirm="Create" onClose={close}
                onSubmit={(name) => actions.run("New automation", async () => {
                  const stem = name.replace(/\.flow$/i, "").trim();
                  if (!stem || /[/\\]/.test(stem) || stem === "." || stem === "..") throw new Error("Enter a folder name");
                  const path = joinPath(props.path, stem + ".flow");
                  await client.mkdir(path);
                  navigate(fileHref(path));
                })} />;
            case "mkdir":
              return <PromptDialog title="New folder" initial="Untitled folder" confirm="Create" onSubmit={mkdir} onClose={close} />;
            case "rename":
              return (
                <PromptDialog
                  title="Rename"
                  initial={state.entry.name}
                  confirm="Rename"
                  selectStem={state.entry.kind === "file"}
                  onSubmit={(name) => void rename(state.entry, name)}
                  onClose={close}
                />
              );
            case "template":
              return (
                <PromptDialog
                  title={`New ${state.template.label}`}
                  initial={state.template.file_name}
                  confirm="Create"
                  selectStem
                  onSubmit={(name) => void fromTemplate(state.template, name)}
                  onClose={close}
                />
              );
            case "share":
              return <ShareDialog path={state.entry.path} name={state.entry.name} onClose={close} />;
            case "access":
              return <AccessDialog path={state.entry.path} name={state.entry.name || "Home"} onClose={close} />;
            case "mount":
              return (
                <PromptDialog
                  title={`New mount: ${state.provider.name}`}
                  initial={state.provider.name.split(" ")[0] ?? "Mount"}
                  confirm="Create"
                  onSubmit={(name) => void newMount(state.provider, name)}
                  onClose={close}
                />
              );
            case "delete": {
              const n = state.entries.length;
              return (
                <ConfirmDialog
                  title={n === 1 ? `Move “${state.entries[0]!.name}” to the trash?` : `Move ${n} items to the trash?`}
                  message="You can restore it from the trash for 30 days."
                  confirm="Move to trash"
                  danger
                  onConfirm={() => void actions.trash(state.entries)}
                  onClose={close}
                />
              );
            }
          }
        }}
      </Show>
    </section>
  );
}

/** `<input type=datetime-local>` value for a date, in local time. */
function localInput(d: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/** Finder-style columns: one per folder from Home down to this one. */
function Columns(props: { path: string; onMenu: (x: number, y: number, entry: FileMeta) => void }) {
  const session = useSession();
  const chain = createMemo(() => {
    const segs = props.path.split("/").filter(Boolean);
    return ["/", ...segs.map((_, i) => "/" + segs.slice(0, i + 1).join("/"))];
  });
  const [lists, setLists] = createSignal<Record<string, FileMeta[]>>({});
  const [focus, setFocus] = createSignal<FileMeta | undefined>();
  let scroller: HTMLDivElement | undefined;
  onSettled(() => {
    for (const dir of untrack(chain)) {
      void session.client.list(dir, { limit: 10000 }).then((l) => {
        setLists((m) => ({ ...m, [dir]: l.entries }));
        requestAnimationFrame(() => scroller?.scrollTo({ left: scroller.scrollWidth }));
      });
    }
  });
  return (
    <div class="columns" ref={(e) => (scroller = e)}>
      <For each={chain()}>
        {(dir, i) => (
          <div class="column">
            <Show when={lists()[dir]} fallback={<div class="center"><Spinner /></div>}>
              {(entries) => (
                <For each={entries()}>
                  {(entry) => (
                    <div
                      class={["column-item", { open: chain()[i() + 1] === entry.path, selected: focus()?.path === entry.path }]}
                      onClick={() => (entry.kind === "dir" ? navigate(fileHref(entry.path)) : setFocus(entry))}
                      onDblClick={() => navigate(fileHref(entry.path))}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        props.onMenu(e.clientX, e.clientY, entry);
                      }}
                    >
                      <Icon name={iconFor(entry)} class={entry.kind === "dir" ? "icon-folder" : "icon-file"} />
                      <span class="ellipsis">{entry.name}</span>
                      <Show when={entry.kind === "dir"}>
                        <Icon name="chevron" class="column-chevron" />
                      </Show>
                    </div>
                  )}
                </For>
              )}
            </Show>
          </div>
        )}
      </For>
      <Show when={focus()}>
        {(f) => (
          <div class="column column-preview">
            <Show
              when={/^(image|video)\//.test(f().mime) || f().mime === "application/pdf"}
              fallback={<Icon name={iconFor(f())} size={64} class="icon-file" />}
            >
              <img alt="" src={session.client.thumbUrl(f(), 512)} />
            </Show>
            <strong class="ellipsis">{f().name}</strong>
            <span class="muted small">
              {formatSize(f().size)} · {formatTime(f().mtime)}
            </span>
            <Button onClick={() => navigate(fileHref(f().path))}>Open</Button>
          </div>
        )}
      </Show>
    </div>
  );
}

/** The folder as it was at `at`, from history; restore any file from it. */
function AsOfView(props: { path: string; at: string; onAt: (at: string | undefined) => void; onRestored: () => void }) {
  const session = useSession();
  const [data, setData] = createSignal<AsOf | undefined>();
  const [error, setError] = createSignal("");
  const load = (at: string) =>
    session.client.asOf(props.path, new Date(at).toISOString()).then(
      (d) => {
        setData(d);
        setError("");
      },
      (e) => setError(message(e)),
    );
  onSettled(() => void load(untrack(() => props.at)));
  const restore = async (path: string, versionId: number) => {
    try {
      await session.client.restore(versionId, path);
      toast(`Restored “${nameOf(path)}” as it was then`);
      props.onRestored();
    } catch (e) {
      toast(message(e), { error: true });
    }
  };
  return (
    <div class="asof">
      <div class="asof-bar">
        <Icon name="clock" />
        <span>This folder as it was on</span>
        <input
          class="ui-input"
          type="datetime-local"
          value={props.at}
          onChange={(e) => {
            props.onAt(e.currentTarget.value);
            void load(e.currentTarget.value);
          }}
        />
        <Button onClick={() => props.onAt(undefined)}>Back to now</Button>
      </div>
      <Show when={!error()} fallback={<p class="muted pad">{error()}</p>}>
        <Show when={data()} fallback={<div class="center"><Spinner /></div>}>
          {(d) => (
            <Show when={d().files.length || d().dirs.length} fallback={<EmptyState icon="clock" title="Nothing here at that time" />}>
              <div class="table">
                <For each={d().dirs}>
                  {(name) => (
                    <div class="row static">
                      <span class="name">
                        <Icon name="folder" class="icon-folder" />
                        <span class="ellipsis">{name}</span>
                      </span>
                      <span />
                      <span />
                      <span />
                    </div>
                  )}
                </For>
                <For each={d().files}>
                  {(f) => (
                    <div class="row static">
                      <span class="name">
                        <Icon name={iconFor({ kind: "file", mime: f.version.mime, name: f.name })} class="icon-file" />
                        <span class="ellipsis">{f.name}</span>
                        <span class="location">{f.version.label ?? `version ${f.version.seq}`}</span>
                      </span>
                      <span class="num muted">{formatSize(f.version.size)}</span>
                      <span class="muted">{formatTime(Date.parse(f.version.created_at))}</span>
                      <span class="row-actions visible">
                        <Button icon="restore" variant="ghost" title="Restore this version" onClick={() => void restore(f.path, f.version.id)} />
                      </span>
                    </div>
                  )}
                </For>
              </div>
            </Show>
          )}
        </Show>
      </Show>
    </div>
  );
}

export function Breadcrumbs(props: { path: string; onDropPaths?: (paths: string[], dir: string, copy: boolean) => void }) {
  const parts = createMemo(() => {
    const segs = props.path.split("/").filter(Boolean);
    return [{ name: "Home", path: "/" }, ...segs.map((name, i) => ({ name, path: "/" + segs.slice(0, i + 1).join("/") }))];
  });
  const [over, setOver] = createSignal<string | undefined>();
  return (
    <nav class="crumbs" aria-label="Breadcrumb">
      <For each={parts()}>
        {(p, i) => (
          <>
            <Show when={i() > 0}>
              <Icon name="chevron" class="crumb-sep" />
            </Show>
            <a
              href={fileHref(p.path)}
              class={{ "drop-target": over() === p.path }}
              onClick={(e) => {
                e.preventDefault();
                navigate(fileHref(p.path));
              }}
              onDragOver={(e) => {
                if (props.onDropPaths && e.dataTransfer?.types.includes(DRAG_TYPE) && p.path !== props.path) {
                  e.preventDefault();
                  setOver(p.path);
                }
              }}
              onDragLeave={() => setOver(undefined)}
              onDrop={(e) => {
                setOver(undefined);
                const paths = dragPaths(e);
                if (paths && props.onDropPaths) {
                  e.preventDefault();
                  e.stopPropagation();
                  props.onDropPaths(paths, p.path, e.altKey);
                }
              }}
            >
              <Show when={i() === 0}>
                <Icon name="home" />
              </Show>
              {p.name}
            </a>
          </>
        )}
      </For>
    </nav>
  );
}
