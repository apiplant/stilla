import { For, Match, Show, Switch, createEffect, createMemo, createSignal, lazy, onSettled } from "solid-js";
import { ApiError } from "@stilla/sdk";
import { Button, Dialog, EmptyState, Icon, Spinner, toast } from "@stilla/ui";
import { Portal } from "@solidjs/web";
import { formatSize, nameOf, parentOf } from "../format";
import { highlight } from "../highlight";
import { renderMarkdown } from "../markdown";
import { fileHref, location, navigate } from "../router";
import { useSession } from "../session";
import { Breadcrumbs } from "../Folder";
import { GitCardLinks } from "./GitCardLinks";
import "./git.css";

type View = "browse" | "history" | "commit" | "compare" | "pulls" | "graphs";
type Ref = { name: string; label: string; kind: "branch" | "tag" | "remote" };
type CommitRef = { name: string; label: string; kind: "branch" | "tag" | "remote" };
type Commit = { id: string; summary: string; message: string | null; author: string; time: number; parents: string[]; refs?: CommitRef[] };
type Hunk = { id: string; start: number; lines: number; author: string | null; time: number };
type Entry = { kind: "directory" | "file" | "submodule"; name: string };
type Result = {
  refs: Ref[];
  ssh?: { host: string | null; port: number; fingerprint: string } | null;
  head?: string;
  commit?: Commit;
  empty?: boolean;
  kind?: Entry["kind"];
  entries?: Entry[];
  readme?: { name: string; text: string };
  text?: string | null;
  size?: number;
  target?: string;
  hunks?: Hunk[];
  commits?: Commit[];
  fileHistory?: { text: string; hunks: Hunk[] };
  next?: number | null;
  base?: Commit | null;
  count?: number;
  patch?: string;
  truncated?: boolean;
  compareError?: string;
};
type PullRequest = {
  id: string; title: string; body: string; source_branch: string; target_branch: string; state: "open" | "closed" | "merged";
  created_at: string; updated_at: string; merged_at: string | null; merge_commit: string | null; author: string | null;
};
type PendingGitCommit = { kind: "edit" | "delete"; item: string; content?: string }
  | { kind: "batch"; edits: { item: string; content: string }[] }
  | { kind: "upload"; item: string; file: File };

function pendingCommitTitle(change: PendingGitCommit) {
  switch (change.kind) {
    case "delete": return "Delete file and commit";
    case "upload": return "Add file and commit";
    case "batch": return `Commit ${change.edits.length} file changes`;
    default: return "Commit changes";
  }
}

const short = (id: string) => id.slice(0, 8);
const date = (unix: number) => new Date(unix * 1000).toLocaleDateString();
const EDITOR_EXTENSIONS = new Set([
  "c", "cc", "cpp", "cs", "css", "go", "h", "hpp", "html", "java", "js", "jsx", "json",
  "kt", "md", "mjs", "mts", "php", "py", "rb", "rs", "scss", "sh", "sql", "toml",
  "ts", "tsx", "txt", "xml", "yaml", "yml",
]);
function preferredEditorFile(entries: Entry[]) {
  const files = entries.filter((entry) => entry.kind === "file");
  const textFiles = files.filter((entry) => EDITOR_EXTENSIONS.has(entry.name.split(".").at(-1)?.toLowerCase() ?? ""));
  return namedEditorFile(files)
    ?? textFiles[0]
    ?? files[0];
}
function namedEditorFile(entries: Entry[]) {
  return entries.find((entry) => entry.kind === "file" && entry.name.toLowerCase() === "readme.md")
    ?? entries.find((entry) => entry.kind === "file" && /^index(?:\.|$)/i.test(entry.name));
}
const CodeEditor = lazy(() => import("./GitEditor"));
function query(values: Record<string, string | undefined>) {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(values)) if (value !== undefined && (value !== "" || key === "path_filter")) params.set(key, value);
  return params.toString();
}

function GitLink(props: { href: string; children: import("@solidjs/web").JSX.Element; class?: string; current?: boolean; title?: string }) {
  return (
    <a class={props.class} href={props.href} aria-current={props.current ? "page" : undefined} title={props.title} onClick={(e) => {
      if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
      e.preventDefault();
      navigate(props.href);
    }}>{props.children}</a>
  );
}

export function GitFolder(props: { path: string; fallback: () => import("@solidjs/web").JSX.Element }) {
  const session = useSession();
  const params = new URLSearchParams(location().search);
  const explicit = params.has("git");
  const requestedView = params.get("git") || "browse";
  // Older links opened blame as a separate code view; keep them landing in History.
  const view = (requestedView === "blame" ? "history" : requestedView) as View;
  const revision = params.get("rev") ?? undefined;
  const item = params.get("item") ?? "";
  const base = params.get("base") ?? undefined;
  const offset = params.get("offset") ?? undefined;
  const historyFilters = {
    author: params.get("author") ?? "",
    message: params.get("message") ?? "",
    path_filter: params.get("path_filter") ?? item,
  };
  const [data, setData] = createSignal<Result>();
  const [canWrite, setCanWrite] = createSignal(false);
  const [accessReady, setAccessReady] = createSignal(false);
  const [autoEditInitialized, setAutoEditInitialized] = createSignal(false);
  const [error, setError] = createSignal("");
  const [ordinary, setOrdinary] = createSignal(false);
  const [downloads, setDownloads] = createSignal(false);
  const [editing, setEditing] = createSignal(false);
  const [pendingCommit, setPendingCommit] = createSignal<PendingGitCommit>();
  const [commitMessage, setCommitMessage] = createSignal("");
  const [commitBusy, setCommitBusy] = createSignal(false);
  const [commitError, setCommitError] = createSignal("");
  const [codeOpening, setCodeOpening] = createSignal(false);
  const abort = new AbortController();
  const endpoint = () => "/api/fs/git?" + query({ path: props.path, view: view === "pulls" ? "browse" : view === "graphs" ? "history" : view, revision, item, base, offset,
    author: view === "history" ? historyFilters.author : undefined,
    message: view === "history" ? historyFilters.message : undefined,
    path_filter: view === "history" ? historyFilters.path_filter : undefined });
  onSettled(() => {
    void session.client.json<Result>(endpoint(), { signal: abort.signal }).then(setData, (err: unknown) => {
      if (abort.signal.aborted) return;
      if (!explicit && err instanceof ApiError && err.status === 404) setOrdinary(true);
      else setError(err instanceof Error ? err.message : String(err));
    });
    void session.client.fetch(`/api/access?path=${encodeURIComponent(props.path)}`).then((response) => response.ok ? response.json() : undefined)
      .then((access: { access?: string } | undefined) => setCanWrite(access?.access === "write")).catch(() => {}).finally(() => setAccessReady(true));
    return () => abort.abort();
  });

  const href = (next: View, entry = item, ref = revision, page?: number, line?: string, pull?: string, compareBase?: string,
    filters?: { author: string; message: string; path_filter: string }) =>
    fileHref(props.path) + "?" + query({ git: next, ws: session.workspace()?.id, rev: ref, item: entry, offset: page?.toString(), line, pull,
      base: compareBase,
      author: next === "history" ? (filters?.author ?? historyFilters.author) : undefined,
      message: next === "history" ? (filters?.message ?? historyFilters.message) : undefined,
      path_filter: next === "history" ? (filters?.path_filter ?? historyFilters.path_filter) : undefined });
  const root = () => href("browse", "");
  const [cloneOpen, setCloneOpen] = createSignal(false);
  const revisionId = () => data()?.commit?.id;
  const pinned = (next: View = view, line?: string) => href(next, item, revisionId(), offset === undefined ? undefined : Number(offset), line);
  const copy = (text: string, message: string) => void navigator.clipboard.writeText(text)
    .then(() => toast(message), () => toast("Clipboard unavailable"));
  const download = async () => {
    setDownloads(true);
    try {
      const response = await session.client.fetch("/api/fs/git?" + query({ path: props.path, view: "raw", item, revision: revisionId() }));
      if (!response.ok) throw new Error((await response.json()).error ?? response.statusText);
      const url = URL.createObjectURL(await response.blob());
      const link = document.createElement("a");
      link.href = url;
      link.download = nameOf(item);
      link.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch (err) {
      toast(err instanceof Error ? err.message : String(err));
    } finally {
      setDownloads(false);
    }
  };

  const repositoryPath = () => props.path === "/" ? "repo.git" : props.path.replace(/^\/+/, "").split("/").map(encodeURIComponent).join("/") + ".git";
  const shellArg = (value: string) => "'" + value.replaceAll("'", "'\\''") + "'";
  const sshUrl = () => {
    const ssh = data()?.ssh;
    if (!ssh) return "";
    const hostname = ssh.host || window.location.hostname;
    const host = hostname.includes(":") && !hostname.startsWith("[") ? "[" + hostname + "]" : hostname;
    return "ssh://" + encodeURIComponent(session.workspace()?.slug ?? "workspace") + "@" + host + ":" + ssh.port + "/" + repositoryPath();
  };
  const sshCloneCommand = () => "git clone " + shellArg(sshUrl()) + " " + shellArg("./" + title());
  const remoteCommands = () => 'git remote add stilla ' + shellArg(sshUrl()) + '\ngit fetch stilla\ngit push -u stilla HEAD';
  const currentPath = item.split("/").filter(Boolean);
  const title = () => nameOf(props.path) || session.workspace()?.name || "Repository";
  const selectedRevision = () => revision ?? "HEAD";
  const extensions = () => nameOf(item).split(".").at(-1) ?? "";
  const writeBranch = () => {
    if (!canWrite()) return undefined;
    const selected = selectedRevision();
    if (selected === "HEAD") return data()?.head?.startsWith("refs/heads/") ? data()!.head : undefined;
    if (selected.startsWith("refs/heads/")) return selected;
    return undefined;
  };
  createEffect(
    () => [autoEditInitialized(), accessReady(), data(), view, writeBranch()] as const,
    ([initialized, ready, snapshot, currentView, branch]) => {
      if (initialized || !ready || !snapshot || currentView !== "browse") return;
      setAutoEditInitialized(true);
      if (snapshot.kind === "file" && branch && snapshot.text != null) setEditing(true);
    },
  );
  const askCommit = (change: PendingGitCommit) => {
    setCommitError("");
    setCommitMessage(change.kind === "delete" ? `Delete ${nameOf(change.item)}`
      : change.kind === "upload" ? `Add ${nameOf(change.item)}`
      : change.kind === "batch" ? `Update ${change.edits.length} files`
      : `Update ${nameOf(change.item)}`);
    setPendingCommit(change);
  };
  const uploadFile = (event: Event & { currentTarget: HTMLInputElement }) => {
    const file = event.currentTarget.files?.[0];
    event.currentTarget.value = "";
    if (!file) return;
    if (file.size > 32 * 1024 * 1024) { toast("Git uploads are limited to 32 MiB", { error: true }); return; }
    askCommit({ kind: "upload", item: [item, file.name].filter(Boolean).join("/"), file });
  };
  const openCodeEditor = async () => {
    const branch = writeBranch();
    if (!branch || codeOpening()) return;
    setCodeOpening(true);
    try {
      const first = data()?.entries ?? [];
      let target: string | undefined;
      let fallback: string | undefined;
      const pending: { folder: string; entries?: Entry[] }[] = [{ folder: item, entries: first }];
      const visited = new Set<string>();
      while (pending.length && visited.size < 200 && !target) {
        const current = pending.shift()!;
        if (visited.has(current.folder)) continue;
        visited.add(current.folder);
        const entries = current.entries ?? (await session.client.json<Result>("/api/fs/git?" + query({
          path: props.path,
          view: "browse",
          revision: revisionId() ?? revision,
          item: current.folder,
        }))).entries ?? [];
        const named = namedEditorFile(entries);
        if (named) {
          target = [current.folder, named.name].filter(Boolean).join("/");
          break;
        }
        const file = preferredEditorFile(entries);
        if (!fallback && file) fallback = [current.folder, file.name].filter(Boolean).join("/");
        for (const entry of entries) {
          if (entry.kind !== "directory") continue;
          const folder = [current.folder, entry.name].filter(Boolean).join("/");
          if (pending.length + visited.size >= 200) break;
          pending.push({ folder });
        }
      }
      target ??= fallback;
      if (!target) {
        toast("No source files are available in this folder or its subfolders.");
        return;
      }
      navigate(href("browse", target, branch));
    } catch (error) {
      toast(error instanceof Error ? error.message : "Could not find a source file to open.", { error: true });
    } finally {
      setCodeOpening(false);
    }
  };
  const commitPending = async (event: SubmitEvent) => {
    event.preventDefault();
    const change = pendingCommit();
    const branch = writeBranch();
    if (!change || !branch) return;
    setCommitBusy(true); setCommitError("");
    try {
      let response: Response | undefined;
      if (change.kind === "upload") {
        const params = new URLSearchParams({ path: props.path, item: change.item, branch, message: commitMessage().trim() });
        response = await session.client.fetch(`/api/fs/git/upload?${params}`, { method: "POST", headers: { "content-type": "application/octet-stream" }, body: change.file });
      } else if (change.kind === "batch") {
        await session.client.post("/api/fs/git/commit-batch", {
          path: props.path, branch, base_revision: revisionId(), message: commitMessage().trim(), edits: change.edits,
        });
      } else {
        await session.client.post("/api/fs/git/commit", {
          path: props.path, item: change.item, branch, message: commitMessage().trim(),
          base_revision: revisionId(),
          content: change.kind === "edit" ? change.content : undefined, delete: change.kind === "delete",
        });
      }
      if (response && !response.ok) throw new Error((await response.json().catch(() => ({}))).error ?? `HTTP ${response.status}`);
      const parent = change.kind === "delete" ? change.item.split("/").slice(0, -1).join("/") : item;
      setPendingCommit(undefined); setEditing(false);
      toast("Commit created");
      navigate(href("browse", parent, branch));
    } catch (err) { setCommitError(err instanceof Error ? err.message : String(err)); }
    finally { setCommitBusy(false); }
  };

  return (
    <Show when={!ordinary()} fallback={props.fallback()}>
      <>
      <header class="toolbar git-files-toolbar"><Breadcrumbs path={props.path} /></header>
      <section class="git-repo">
        <header class="git-top">
          <div class="git-identity">
            <span class="git-repo-mark"><Icon name="git" /></span>
            <div class="git-title-block">
              <h1><GitLink href={root()}>{title()}</GitLink></h1>
            </div>
            <Button class="git-clone-button" aria-expanded={cloneOpen()} onClick={() => setCloneOpen(!cloneOpen())}>Clone</Button>
            <div class="git-actions">
              <nav class="git-tabs git-view-tabs" aria-label="Repository views">
                <GitLink href={href("browse")} current={view === "browse"}><Icon name="code" />Code</GitLink>
                <GitLink href={href("history", "")} current={view === "history" || view === "commit" || view === "compare"}><Icon name="history" />History</GitLink>
                <GitLink href={href("pulls", "")} current={view === "pulls"}><Icon name="compare" />Pull requests</GitLink>
                <GitLink href={href("graphs", "")} current={view === "graphs"}><Icon name="chart" />Graphs</GitLink>
              </nav>
            </div>
          </div>
        </header>
        <Show when={cloneOpen()}>
          <section class="git-card git-instructions" aria-label="Clone using SSH">
            <h2>Clone using SSH</h2>
            <Show when={sshUrl()} fallback={<p class="muted">Git over SSH is disabled. Ask your Stilla administrator to enable it.</p>}>
              <p class="git-instructions-lead">Use your SSH key to clone this repository or connect an existing checkout.</p>
              <div class="git-command-block">
                <div><strong>Clone a copy</strong><GitLink href="/settings?tab=git">Manage SSH keys <Icon name="chevron" /></GitLink></div>
                <div class="git-copy-row"><pre>{sshCloneCommand()}</pre><Button icon="copy" title="Copy SSH clone command" onClick={() => copy(sshCloneCommand(), "SSH clone command copied")} /></div>
              </div>
              <div class="git-command-block">
                <div><strong>Connect an existing checkout</strong></div>
                <div class="git-copy-row"><pre>{remoteCommands()}</pre><Button icon="copy" title="Copy remote commands" onClick={() => copy(remoteCommands(), "Remote commands copied")} /></div>
              </div>
              <p class="muted git-fingerprint">SSH host fingerprint <code>{data()?.ssh?.fingerprint}</code></p>
            </Show>
          </section>
        </Show>
        <Show when={!error()} fallback={<div class="git-card git-notice" role="alert"><p>{error()}</p></div>}>
          <Show when={data()} fallback={<div class="center"><Spinner /></div>}>
            {(result) => (
              <Show when={view !== "browse" || !result().empty} fallback={<section class="git-card git-empty-repo">
                <span class="git-empty-mark"><Icon name="git" /></span>
                <div><h2>No commits yet</h2><p class="muted">Add a file to create the first commit on this repository’s default branch.</p></div>
                <Show when={writeBranch()}>
                  <label class="git-button git-upload-button"><Icon name="upload" /> Add file<input class="git-upload-input" type="file" onChange={(event) => uploadFile(event)} /></label>
                  <button type="button" class="git-button" disabled title="This repository has no files to open yet"><Icon name="text" /> Code Editor</button>
                </Show>
              </section>}>
                <Show when={view === "browse"}>
                  <div class="git-card git-code-toolbar">
                    <BranchPicker selected={selectedRevision()} head={result().head} refs={result().refs}
                      onSelect={(ref) => navigate(href("browse", item, ref))} createPath={props.path} canWrite={canWrite()}
                      onCreated={(ref) => navigate(href("browse", "", ref))} />
                    <Show when={result().commit}>{(commit) => (
                      <div class="git-current">
                        <div class="git-current-title">
                          <GitLink href={href("commit", "", commit().id)}>{commit().summary}</GitLink>
                          <small>{commit().author} · {date(commit().time)}</small>
                        </div>
                        <GitLink class="git-sha" href={href("commit", "", commit().id)}>{short(commit().id)}</GitLink>
                      </div>
                    )}</Show>
                  </div>
                </Show>
                <Show when={currentPath.length > 0}>
                  <nav class="git-path" aria-label="Repository path">
                    <GitLink href={root()}>{title()}</GitLink>
                    <For each={currentPath}>{(name, index) => (
                      <>
                        <span aria-hidden="true">/</span>
                        <GitLink href={href("browse", currentPath.slice(0, index() + 1).join("/"))}>{name}</GitLink>
                      </>
                    )}</For>
                  </nav>
                </Show>
                <Switch>
                  <Match when={view === "browse" && result().kind === "directory"}>
                    <div class="git-card git-directory">
                      <div class="git-directory-toolbar">
                        <span>{result().entries?.length ?? 0} items</span>
                        <Show when={writeBranch()}>
                          <div class="git-directory-actions">
                            <label class="git-button git-upload-button"><Icon name="upload" /> Add file<input class="git-upload-input" type="file" onChange={(event) => uploadFile(event)} /></label>
                            <button type="button" class="git-button" disabled={codeOpening()} onClick={() => void openCodeEditor()} title="Open README.md, an index file, or the first source file">
                              <Icon name="text" /> {codeOpening() ? "Finding file…" : "Code Editor"}
                            </button>
                          </div>
                        </Show>
                      </div>
                      <Show when={item}>
                        <GitLink class="git-entry" href={href("browse", parentOf("/" + item).slice(1))} title="Parent directory"><Icon name="folder" /> ..</GitLink>
                      </Show>
                      <For each={result().entries} fallback={<div class="git-notice muted">This directory is empty.</div>}>{(entry) => (
                        <GitLink class="git-entry" href={href("browse", [item, entry.name].filter(Boolean).join("/"))}>
                          <Icon name={entry.kind === "directory" ? "folder" : entry.kind === "submodule" ? "git" : "file"} />
                          <span>{entry.name}</span>
                        </GitLink>
                      )}</For>
                    </div>
                    <Show when={item}><GitLink class="git-button" href={href("history")}><Icon name="history" /> Folder history</GitLink></Show>
                    <Show when={result().readme}>{(readme) => (
                      <section class="git-card">
                        <h2 class="git-card-heading"><Icon name="text" /> <GitLink href={href("browse", [item, readme().name].filter(Boolean).join("/"))}>{readme().name}</GitLink></h2>
                        <Show when={/\.md$|\.markdown$/i.test(readme().name)} fallback={<pre class="git-readme git-pre">{readme().text}</pre>}>
                          <div class="git-readme prose" innerHTML={renderMarkdown(readme().text)} />
                        </Show>
                      </section>
                    )}</Show>
                  </Match>
                  <Match when={view === "browse" && result().kind === "submodule"}>
                    <EmptyState icon="git" title="Submodule"><code>{result().target}</code></EmptyState>
                  </Match>
                  <Match when={view === "browse" && result().kind === "file"}>
                    <section class="git-card">
                      <div class="git-file-bar">
                        <div class="git-actions">
                          <GitLink class="git-button" href={href("browse")} current={view === "browse"}>Code</GitLink>
                          <Show when={!editing()}><GitLink class="git-button" href={href("history")}><Icon name="history" /> History</GitLink></Show>
                          <Show when={!editing() && writeBranch() && result().text != null}><Button icon="pencil" onClick={() => setEditing(true)}>Edit</Button></Show>
                        </div>
                        <div class="git-actions">
                          <Show when={result().size !== undefined}><small class="muted">{formatSize(result().size!)}</small></Show>
                          <Show when={!editing() && writeBranch()}><Button icon="trash" title="Delete file" onClick={() => askCommit({ kind: "delete", item })} /></Show>
                          <Button icon="copy" title="Copy permanent link" onClick={() => copy(new URL(pinned(view, params.get("line") ?? undefined), window.location.origin).href, "Permanent link copied")} />
                          <Button icon="download" title="Download raw file" disabled={downloads()} onClick={download} />
                        </div>
                      </div>
                      <Show when={result().text != null} fallback={<div class="git-notice muted">Preview unavailable. Download the raw file to open it.</div>}>
                        <Show when={editing()} fallback={<SourceCode text={result().text!} hunks={result().hunks} extension={extensions()} selection={params.get("line")}
                          lineHref={(line) => pinned(view, line)} commitHref={(id) => href("commit", "", id)} />}>
                          <CodeEditor repositoryPath={props.path} revision={revisionId() ?? revision ?? "HEAD"} text={result().text!} item={item}
                            onCancel={() => setEditing(false)}
                            onSave={(path, content) => askCommit({ kind: "edit", item: path, content })}
                            onSaveBatch={(edits) => askCommit({ kind: "batch", edits })}
                            onOpenHistory={(path) => navigate(href("history", path))} />
                        </Show>
                      </Show>
                    </section>
                  </Match>
                  <Match when={view === "history"}>
                    <section class="git-card git-history">
                      <div class="git-history-heading"><h2>{item ? "History for " + nameOf(item) : "Commit history"}</h2>
                        <BranchPicker selected={selectedRevision()} head={result().head} refs={result().refs}
                          onSelect={(ref) => navigate(href("history", item, ref))} createPath={props.path} canWrite={canWrite()}
                          onCreated={(ref) => navigate(href("browse", "", ref))} />
                      </div>
                      <form class="git-history-filters" onSubmit={(event) => {
                        event.preventDefault();
                        const form = new FormData(event.currentTarget);
                        navigate(href("history", item, revision, undefined, undefined, undefined, undefined, {
                          author: String(form.get("author") ?? "").trim(),
                          message: String(form.get("message") ?? "").trim(),
                          path_filter: String(form.get("path_filter") ?? "").trim(),
                        }));
                      }}>
                        <label><span>Author</span><input name="author" aria-label="Filter commits by author" placeholder="Name or email" value={historyFilters.author} /></label>
                        <label><span>Path</span><input name="path_filter" aria-label="Filter commits by path" placeholder="All paths" value={historyFilters.path_filter} /></label>
                        <label><span>Message</span><input name="message" aria-label="Filter commits by message" placeholder="Search commit messages" value={historyFilters.message} /></label>
                        <Button type="submit" icon="search">Filter</Button>
                      </form>
                      <HistoryTimeline commits={result().commits ?? []}
                        commitHref={(id) => href("commit", item, id)} browseHref={(id) => href("browse", "", id)}
                        refHref={(ref) => href("browse", "", ref)}
                        compareHref={(id) => href("compare", item, id, undefined, undefined, undefined, revisionId() ?? selectedRevision())} />
                      <Show when={result().fileHistory}>{(fileHistory) => <aside class="git-file-history-panel">
                        <div class="git-file-history-heading"><span><Icon name="file" /><strong>{nameOf(item)}</strong></span><small>Current blame</small></div>
                        <SourceCode text={fileHistory().text} extension={extensions()} hunks={fileHistory().hunks} selection={params.get("line")}
                        lineHref={(line) => href("history", item, revisionId(), undefined, line)} commitHref={(id) => href("commit", item, id)} />
                      </aside>}</Show>
                    </section>
                    <div class="git-actions">
                      <Show when={offset}><GitLink class="git-button" href={href("history", item, revisionId(), Math.max(0, Number(offset) - 40))}>Newer</GitLink></Show>
                      <Show when={result().next != null}><GitLink class="git-button" href={href("history", item, revisionId(), result().next!)}>Older</GitLink></Show>
                    </div>
                  </Match>
                  <Match when={view === "pulls"}>
                    <PullRequests path={props.path} refs={result().refs} head={result().head} selectedId={params.get("pull")} canWrite={canWrite()}
                      onSelect={(pull) => navigate(href("pulls", "", revision, undefined, undefined, pull))} />
                  </Match>
                  <Match when={view === "graphs"}>
                    <section class="git-card git-insights">
                      <div class="git-insights-heading">
                        <div><span class="git-eyebrow">Repository insights</span><h2>Code graphs</h2><p class="muted">Commit activity, contributors and branch history for this repository.</p></div>
                        <BranchPicker selected={selectedRevision()} head={result().head} refs={result().refs}
                          onSelect={(ref) => navigate(href("graphs", "", ref))} createPath={props.path} canWrite={canWrite()}
                          onCreated={(ref) => navigate(href("graphs", "", ref))} />
                      </div>
                      <GitGraphs path={props.path} revision={revision} commits={result().commits ?? []} next={result().next ?? null} refs={result().refs}
                        commitHref={(id) => href("commit", "", id)} refHref={(ref) => href("graphs", "", ref)} />
                    </section>
                  </Match>
                  <Match when={view === "commit"}>
                    <section class="git-card git-commit">
                      <h2>{result().commit?.summary}</h2>
                      <Show when={result().commit?.message?.trim() !== result().commit?.summary}>
                        <pre class="git-pre">{result().commit?.message?.trim()}</pre>
                      </Show>
                      <GitCardLinks text={`${result().commit?.summary ?? ""}\n${result().commit?.message ?? ""}`} />
                      <div class="git-actions">
                        <GitLink class="git-button" href={href("browse", "", revisionId())}><Icon name="folder" /> Browse snapshot</GitLink>
                        <CommitActions path={props.path} commit={result().commit!} refs={result().refs} head={result().head} canWrite={canWrite()}
                          onReverted={(branch) => navigate(href("browse", "", branch))} />
                        <For each={result().commit?.parents}>{(parent) => (
                          <GitLink class="git-button" href={href("commit", "", parent)}>Parent <code>{short(parent)}</code></GitLink>
                        )}</For>
                      </div>
                    </section>
                    <Patch result={result()} />
                  </Match>
                  <Match when={view === "compare"}>
                    <section class="git-card git-compare-heading">
                      <div><h2>Compare revisions</h2><p class="muted">Review changes between any two branches, tags, or commit IDs.</p></div>
                      <form class="git-compare-controls" onSubmit={(event) => {
                        event.preventDefault();
                        const form = new FormData(event.currentTarget);
                        const from = String(form.get("from") ?? "").trim();
                        const to = String(form.get("to") ?? "").trim();
                        if (!from || !to) { toast("Choose both revisions to compare", { error: true }); return; }
                        navigate(href("compare", item, to, undefined, undefined, undefined, from));
                      }}>
                        <datalist id="git-revision-options"><For each={result().refs}>{(ref) => <option value={ref.name}>{ref.kind}: {ref.label}</option>}</For>
                          <For each={result().commits}>{(commit) => <option value={commit.id}>{commit.summary}</option>}</For></datalist>
                        <label><span>Base</span><input name="from" list="git-revision-options" value={base ?? result().refs.find((ref) => ref.kind === "branch")?.name ?? ""} placeholder="main or commit SHA" required /></label>
                        <Icon name="compare" />
                        <label><span>Compare to</span><input name="to" list="git-revision-options" value={revision ?? revisionId() ?? ""} placeholder="feature/branch or commit SHA" required /></label>
                        <Button type="submit" variant="primary">Compare</Button>
                      </form>
                    </section>
                    <Show when={!result().compareError} fallback={<div class="git-card git-notice" role="alert">{result().compareError}</div>}>
                      <Patch result={result()} />
                    </Show>
                  </Match>
                </Switch>
                <Show when={pendingCommit()}>{(change) => <Dialog title={pendingCommitTitle(change())} onClose={() => { if (!commitBusy()) setPendingCommit(undefined); }}>
                  <p class="muted small">Commit directly to <code>{writeBranch()}</code>.</p>
                  <form class="git-commit-form" onSubmit={commitPending}>
                    <label>Commit message<textarea class="ui-input" rows={2} value={commitMessage()} onInput={(event) => setCommitMessage(event.currentTarget.value)} required maxlength={10000} /></label>
                    <Show when={commitError()}><p class="settings-error" role="alert">{commitError()}</p></Show>
                    <div class="ui-actions"><Button disabled={commitBusy()} onClick={() => setPendingCommit(undefined)}>Cancel</Button><Button type="submit" variant="primary" disabled={commitBusy() || !commitMessage().trim()}>{commitBusy() ? "Committing…" : "Commit changes"}</Button></div>
                  </form>
                </Dialog>}</Show>
              </Show>
            )}
          </Show>
        </Show>
      </section>
      </>
    </Show>
  );
}

type NewRefKind = "branch" | "tag";

function ReferenceDialog(props: {
  path: string; selectedRevision: string; kind: NewRefKind; onClose: () => void; onCreated: (ref: string) => void;
}) {
  const session = useSession();
  const [name, setName] = createSignal("");
  const [message, setMessage] = createSignal("");
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const submit = async (event: SubmitEvent) => {
    event.preventDefault();
    const action = props.kind;
    setBusy(true); setError("");
    try {
      const result = await session.client.post<{ name: string }>(`/api/fs/git/${action}`, {
        path: props.path, name: name().trim(), revision: props.selectedRevision,
        ...(action === "tag" ? { message: message().trim() } : {}),
      });
      toast(action === "branch" ? "Branch created" : "Tag created"); props.onCreated(result.name);
    } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
    finally { setBusy(false); }
  };
  const action = () => props.kind;
  return <Dialog title={action() === "branch" ? "Create branch" : "Create annotated tag"} onClose={() => { if (!busy()) props.onClose(); }}>
    <form class="git-action-form" onSubmit={submit}>
      <p class="muted">Start from <code>{props.selectedRevision}</code>.</p>
      <label>{action() === "branch" ? "Branch name" : "Tag name"}<input class="ui-input" value={name()} onInput={(event) => setName(event.currentTarget.value)} required maxlength={200} placeholder={action() === "branch" ? "feature/search" : "v1.0.0"} /></label>
      <Show when={action() === "tag"}><label>Release note<textarea class="ui-input" rows={3} value={message()} onInput={(event) => setMessage(event.currentTarget.value)} required maxlength={10000} placeholder="Describe this release" /></label></Show>
      <Show when={error()}><p class="git-error" role="alert">{error()}</p></Show>
      <div class="ui-actions"><Button disabled={busy()} onClick={props.onClose}>Cancel</Button><Button type="submit" variant="primary" disabled={busy() || !name().trim() || (action() === "tag" && !message().trim())}>{busy() ? "Creating…" : action() === "branch" ? "Create branch" : "Create tag"}</Button></div>
    </form>
  </Dialog>;
}

function CommitActions(props: { path: string; commit: Commit; refs: Ref[]; head?: string; canWrite: boolean; onReverted: (branch: string) => void }) {
  const session = useSession();
  const branches = () => props.refs.filter((ref) => ref.kind === "branch");
  const defaultBranch = () => props.head?.startsWith("refs/heads/") ? props.head : branches()[0]?.name ?? "";
  const [open, setOpen] = createSignal(false);
  const [branch, setBranch] = createSignal(defaultBranch());
  const [message, setMessage] = createSignal(`Revert "${props.commit.summary}"`);
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const submit = async (event: SubmitEvent) => {
    event.preventDefault();
    if (!branch()) return;
    setBusy(true); setError("");
    try {
      await session.client.post("/api/fs/git/revert", { path: props.path, branch: branch(), commit: props.commit.id, message: message().trim() });
      const target = branch(); setOpen(false); toast("Revert commit created"); props.onReverted(target);
    } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
    finally { setBusy(false); }
  };
  return <Show when={props.canWrite && props.commit.parents.length === 1 && branches().length > 0}>
    <Button icon="restore" onClick={() => { setBranch(defaultBranch()); setMessage(`Revert "${props.commit.summary}"`); setError(""); setOpen(true); }}>Revert</Button>
    <Show when={open()}><Dialog title="Revert this commit" onClose={() => { if (!busy()) setOpen(false); }}>
      <form class="git-action-form" onSubmit={submit}>
        <p class="muted">Stilla will add a new commit that reverses these changes. Existing history stays intact.</p>
        <label>Target branch<select class="ui-input" value={branch()} onChange={(event) => setBranch(event.currentTarget.value)} required>
          <For each={branches()}>{(ref) => <option value={ref.name}>{ref.label}</option>}</For>
        </select></label>
        <label>Commit message<textarea class="ui-input" rows={2} value={message()} onInput={(event) => setMessage(event.currentTarget.value)} required maxlength={10000} /></label>
        <Show when={error()}><p class="git-error" role="alert">{error()}</p></Show>
        <div class="ui-actions"><Button disabled={busy()} onClick={() => setOpen(false)}>Cancel</Button><Button type="submit" variant="primary" disabled={busy() || !branch() || !message().trim()}>{busy() ? "Reverting…" : "Create revert commit"}</Button></div>
      </form>
    </Dialog></Show>
  </Show>;
}

function BranchPicker(props: {
  selected: string; head?: string; refs: Ref[]; label?: string; includeDefault?: boolean; onSelect: (ref: string) => void;
  createPath?: string; canWrite?: boolean; onCreated?: (ref: string) => void;
}) {
  const [open, setOpen] = createSignal(false);
  const [createKind, setCreateKind] = createSignal<NewRefKind>();
  const [position, setPosition] = createSignal({ top: 0, left: 0, width: 300 });
  let root!: HTMLDivElement;
  let trigger!: HTMLButtonElement;
  let menu: HTMLDivElement | undefined;
  const groups = [
    { kind: "branch", label: "Branches" },
    { kind: "tag", label: "Tags" },
    { kind: "remote", label: "Remote branches" },
  ] as const;
  const selectedLabel = () => {
    if (props.selected === "HEAD") return props.head?.startsWith("refs/heads/") ? props.head.slice(11) : "HEAD";
    return props.refs.find((ref) => ref.name === props.selected)?.label ?? short(props.selected);
  };
  const isExtra = () => props.selected !== "HEAD" && !props.refs.some((ref) => ref.name === props.selected);
  const toggle = () => {
    if (open()) { setOpen(false); return; }
    const rect = trigger.getBoundingClientRect();
    const width = Math.min(330, window.innerWidth - 24);
    const height = Math.min(420, window.innerHeight - 24);
    const top = rect.bottom + 7 + height > window.innerHeight ? Math.max(12, rect.top - height - 7) : rect.bottom + 7;
    const left = Math.min(Math.max(12, rect.left), window.innerWidth - width - 12);
    setPosition({ top, left, width });
    setOpen(true);
  };
  onSettled(() => {
    if (!open()) return;
    const outside = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!root.contains(target) && !menu?.contains(target)) setOpen(false);
    };
    const escape = (event: KeyboardEvent) => { if (event.key === "Escape") setOpen(false); };
    const resize = () => setOpen(false);
    window.addEventListener("pointerdown", outside);
    window.addEventListener("keydown", escape);
    window.addEventListener("resize", resize);
    return () => {
      window.removeEventListener("pointerdown", outside);
      window.removeEventListener("keydown", escape);
      window.removeEventListener("resize", resize);
    };
  });
  return <div class="git-ref-picker" ref={root}>
    <button type="button" class="git-ref-trigger" ref={trigger} aria-haspopup="menu" aria-expanded={open() ? "true" : "false"} onClick={toggle}>
      <Icon name="git" /><span class="git-control-label">{props.label ?? "Branch"}</span><strong>{selectedLabel()}</strong><Icon name="chevron" />
    </button>
    <Show when={open()}>
      <Portal><div class="git-ref-menu" role="menu" aria-label="Select branch or revision" ref={menu}
        style={{ top: `${position().top}px`, left: `${position().left}px`, width: `${position().width}px` }}>
          <div class="git-ref-menu-caption" role="presentation">Switch to</div>
          <Show when={props.includeDefault !== false}><button type="button" role="menuitemradio" aria-checked={props.selected === "HEAD" ? "true" : "false"} onClick={() => { props.onSelect("HEAD"); setOpen(false); }}>
            <Icon name="home" /><span><strong>Default branch</strong><small>{props.head?.startsWith("refs/heads/") ? props.head.slice(11) : "HEAD"}</small></span>
            <Show when={props.selected === "HEAD"}><Icon name="check" /></Show>
          </button></Show>
          <Show when={isExtra()}><button type="button" role="menuitemradio" aria-checked="true" onClick={() => { setOpen(false); }}>
            <Icon name="git" /><span><strong>Current revision</strong><small>{selectedLabel()}</small></span><Icon name="check" />
          </button></Show>
          <For each={groups}>{(group) => {
            const refs = () => props.refs.filter((ref) => ref.kind === group.kind);
            return <Show when={refs().length > 0}>
              <div class="git-ref-menu-caption" role="presentation">{group.label}</div>
              <For each={refs()}>{(ref) => <button type="button" role="menuitemradio" aria-checked={props.selected === ref.name ? "true" : "false"} onClick={() => { props.onSelect(ref.name); setOpen(false); }}>
                <Icon name={ref.kind === "branch" ? "git" : ref.kind === "tag" ? "tag" : "cloud"} /><span><strong>{ref.label}</strong></span>
                <Show when={props.selected === ref.name}><Icon name="check" /></Show>
              </button>}</For>
            </Show>;
          }}</For>
          <Show when={props.createPath && props.canWrite && props.onCreated}>
            <div class="git-ref-menu-actions">
              <div class="git-ref-menu-caption" role="presentation">Create reference</div>
              <button type="button" role="menuitem" onClick={() => { setCreateKind("branch"); setOpen(false); }}><Icon name="plus" /><span><strong>New branch</strong><small>Start from {selectedLabel()}</small></span></button>
              <button type="button" role="menuitem" onClick={() => { setCreateKind("tag"); setOpen(false); }}><Icon name="tag" /><span><strong>New tag</strong><small>Mark this revision</small></span></button>
            </div>
          </Show>
        </div></Portal>
    </Show>
    <Show when={!!createKind() && !!props.createPath && !!props.onCreated}>
      <ReferenceDialog path={props.createPath!} selectedRevision={props.selected} kind={createKind()!}
        onClose={() => setCreateKind(undefined)} onCreated={(ref) => { setCreateKind(undefined); props.onCreated!(ref); }} />
    </Show>
  </div>;
}

type GraphRow = { lane: number; width: number; parents: number[]; continuing: number[]; incoming: boolean };

function graphLayout(commits: Commit[]): GraphRow[] {
  const lanes: (string | undefined)[] = [];
  return commits.map((commit) => {
    let lane = lanes.indexOf(commit.id);
    const incoming = lane >= 0;
    if (lane < 0) {
      lane = lanes.indexOf(undefined);
      if (lane < 0) lane = lanes.length;
    }
    if (lane >= lanes.length) lanes.push(commit.id);
    else lanes[lane] = commit.id;
    const previous = lanes.slice();
    lanes[lane] = undefined;
    const parents = commit.parents.map((parent, index) => {
      let parentLane = lanes.indexOf(parent);
      if (parentLane < 0) {
        parentLane = index === 0 && lanes[lane] === undefined ? lane : lanes.indexOf(undefined);
        if (parentLane < 0) parentLane = lanes.length;
        if (parentLane >= lanes.length) lanes.push(parent);
        else lanes[parentLane] = parent;
      }
      return parentLane;
    });
    const continuing = previous.map((id, index) => id && index !== lane ? index : -1).filter((index) => index >= 0);
    const width = Math.max(36, (Math.max(lane, ...parents, ...continuing, 0) + 1) * 14 + 8);
    return { lane, width, parents, continuing, incoming };
  });
}

function CommitGraph(props: { row: GraphRow }) {
  const x = (lane: number) => 8 + lane * 14;
  const color = (lane: number) => ["var(--accent)", "#34a36b", "#b98632", "#8c68c9", "#d46858"][lane % 5];
  return <svg class="git-graph" width={props.row.width} height="60" viewBox={`0 0 ${props.row.width} 60`} aria-hidden="true">
    <Show when={props.row.incoming}><line x1={x(props.row.lane)} y1="0" x2={x(props.row.lane)} y2="15" style={{ stroke: color(props.row.lane) }} /></Show>
    <For each={props.row.continuing}>{(lane) => <line x1={x(lane)} y1="0" x2={x(lane)} y2="60" style={{ stroke: color(lane) }} />}</For>
    <For each={props.row.parents}>{(lane) => <path d={`M ${x(props.row.lane)} 15 C ${x(props.row.lane)} 34 ${x(lane)} 36 ${x(lane)} 60`} style={{ stroke: color(lane) }} />}</For>
    <circle cx={x(props.row.lane)} cy="15" r="4" style={{ fill: color(props.row.lane) }} />
  </svg>;
}

function HistoryTimeline(props: {
  commits: Commit[];
  commitHref: (id: string) => string; browseHref: (id: string) => string; refHref: (ref: string) => string; compareHref: (id: string) => string;
}) {
  const graph = createMemo(() => graphLayout(props.commits));
  return <div class="git-history-list">
    <Show when={props.commits.length > 0} fallback={<div class="git-notice muted">No commits match these filters.</div>}>
      <For each={props.commits}>{(commit, index) => (
        <article class="git-history-row">
          <CommitGraph row={graph()[index()]!} />
          <div class="git-current-title">
            <GitLink href={props.commitHref(commit.id)}>{commit.summary}</GitLink>
            <small>{commit.author} · {date(commit.time)} · {short(commit.id)}</small>
            <Show when={commit.refs?.length}><span class="git-commit-refs"><For each={commit.refs}>{(ref) => <GitLink class={`git-ref-chip ${ref.kind}`} href={props.refHref(ref.name)}><Icon name={ref.kind === "tag" ? "tag" : "git"} />{ref.label}</GitLink>}</For></span></Show>
          </div>
          <div class="git-actions">
            <GitLink class="git-button" href={props.compareHref(commit.id)} title="Compare this commit with the selected revision"><Icon name="compare" /> Compare</GitLink>
            <GitLink class="git-button" href={props.browseHref(commit.id)} title="Browse snapshot"><Icon name="folder" /></GitLink>
          </div>
        </article>
      )}</For>
    </Show>
  </div>;
}

function GitGraphs(props: {
  path: string; revision?: string; commits: Commit[]; next: number | null; refs: Ref[];
  commitHref: (id: string) => string; refHref: (ref: string) => string;
}) {
  const session = useSession();
  const [commits, setCommits] = createSignal(props.commits);
  const [loading, setLoading] = createSignal(!!props.next && props.commits.length < 240);
  const [error, setError] = createSignal("");
  onSettled(() => {
    const controller = new AbortController();
    void (async () => {
      let offset = props.next;
      let collected = props.commits;
      while (offset != null && collected.length < 240) {
        const params = new URLSearchParams({ path: props.path, view: "history", offset: String(offset) });
        if (props.revision) params.set("revision", props.revision);
        const page = await session.client.json<Result>(`/api/fs/git?${params}`, { signal: controller.signal });
        collected = [...collected, ...(page.commits ?? [])];
        setCommits(collected);
        offset = page.next ?? null;
      }
      setLoading(false);
    })().catch((reason) => {
      if (!controller.signal.aborted) {
        setError(reason instanceof Error ? reason.message : String(reason));
        setLoading(false);
      }
    });
    return () => controller.abort();
  });

  const activity = createMemo(() => {
    const today = new Date();
    const months = Array.from({ length: 8 }, (_, index) => {
      const date = new Date(today.getFullYear(), today.getMonth() - 7 + index, 1);
      return { key: `${date.getFullYear()}-${date.getMonth()}`, label: date.toLocaleDateString(undefined, { month: "short" }), count: 0 };
    });
    const indexes = new Map(months.map((month, index) => [month.key, index]));
    for (const commit of commits()) {
      const date = new Date(commit.time * 1000);
      const index = indexes.get(`${date.getFullYear()}-${date.getMonth()}`);
      if (index !== undefined) months[index]!.count += 1;
    }
    return months;
  });
  const contributors = createMemo(() => {
    const counts = new Map<string, number>();
    for (const commit of commits()) {
      const author = commit.author.trim() || "Unknown author";
      counts.set(author, (counts.get(author) ?? 0) + 1);
    }
    return [...counts].map(([author, count]) => ({ author, count }))
      .sort((a, b) => b.count - a.count || a.author.localeCompare(b.author)).slice(0, 6);
  });
  const maxActivity = () => Math.max(1, ...activity().map((month) => month.count));
  const maxContributor = () => Math.max(1, ...contributors().map((author) => author.count));
  const graphCommits = () => commits().slice(0, 12);
  const graphRows = createMemo(() => graphLayout(graphCommits()));
  const branches = () => props.refs.filter((ref) => ref.kind === "branch");
  const tags = () => props.refs.filter((ref) => ref.kind === "tag");

  return <div class="git-insights-content">
    <div class="git-insight-stats">
      <div><span>Recent commits</span><strong>{commits().length}{loading() ? "+" : commits().length === 240 ? "+" : ""}</strong><small>{loading() ? "Collecting history" : "up to 240 newest"}</small></div>
      <div><span>Contributors</span><strong>{contributors().length}</strong><small>in the loaded history</small></div>
      <div><span>Branches</span><strong>{branches().length}</strong><small>{tags().length} tags</small></div>
    </div>
    <div class="git-insight-grid">
      <section class="git-insight-panel git-insight-activity" aria-labelledby="git-activity-title">
        <div class="git-insight-panel-head"><div><h3 id="git-activity-title">Commit activity</h3><p>Commits by month over the last eight months</p></div><span class="git-insight-total">{commits().length} loaded</span></div>
        <Show when={commits().length > 0} fallback={<div class="git-insight-empty">No commit activity to chart yet.</div>}>
          <div class="git-activity-chart" role="img" aria-label="Monthly commit activity">
            <For each={activity()}>{(month) => <div class="git-activity-month" title={`${month.count} commits in ${month.label}`}>
              <div class="git-activity-track"><span style={{ height: `${Math.max(month.count ? 8 : 0, month.count / maxActivity() * 100)}%` }} /></div>
              <small>{month.label}</small>
            </div>}</For>
          </div>
        </Show>
      </section>
      <section class="git-insight-panel" aria-labelledby="git-contributors-title">
        <div class="git-insight-panel-head"><div><h3 id="git-contributors-title">Top contributors</h3><p>Commit authors in the loaded history</p></div></div>
        <Show when={contributors().length > 0} fallback={<div class="git-insight-empty">Contributor data will appear with the first commit.</div>}>
          <div class="git-contributor-chart"><For each={contributors()}>{(contributor) => <div class="git-contributor-row" title={`${contributor.count} commits`}>
            <span class="git-contributor-name">{contributor.author}</span><span class="git-contributor-meter"><i style={{ width: `${contributor.count / maxContributor() * 100}%` }} /></span><strong>{contributor.count}</strong>
          </div>}</For></div>
        </Show>
      </section>
      <section class="git-insight-panel git-insight-history" aria-labelledby="git-graph-title">
        <div class="git-insight-panel-head"><div><h3 id="git-graph-title">Commit graph</h3><p>Recent branch and merge lineage</p></div></div>
        <Show when={graphCommits().length > 0} fallback={<div class="git-insight-empty">No commits to graph.</div>}>
          <div class="git-insight-commit-list"><For each={graphCommits()}>{(commit, index) => <div class="git-insight-commit">
            <CommitGraph row={graphRows()[index()]!} />
            <span><GitLink href={props.commitHref(commit.id)}>{commit.summary}</GitLink><small>{commit.author} · {date(commit.time)}</small></span>
          </div>}</For></div>
        </Show>
      </section>
      <section class="git-insight-panel git-insight-refs" aria-labelledby="git-branches-title">
        <div class="git-insight-panel-head"><div><h3 id="git-branches-title">Branches &amp; tags</h3><p>References available in this repository</p></div></div>
        <div class="git-insight-ref-list">
          <For each={branches()}>{(ref) => <GitLink class="git-insight-ref" href={props.refHref(ref.name)}><Icon name="git" /><span>{ref.label}</span><small>Branch</small></GitLink>}</For>
          <For each={tags()}>{(ref) => <GitLink class="git-insight-ref" href={props.refHref(ref.name)}><Icon name="tag" /><span>{ref.label}</span><small>Tag</small></GitLink>}</For>
          <Show when={!branches().length && !tags().length}><div class="git-insight-empty">No local branches or tags.</div></Show>
        </div>
      </section>
    </div>
    <Show when={loading()}><p class="git-insight-loading" role="status"><Spinner /> Loading repository history…</p></Show>
    <Show when={commits().length >= 240}><p class="git-insight-note">Charts summarize the latest 240 commits.</p></Show>
    <Show when={error()}><p class="git-notice" role="status">Some older history could not be loaded: {error()}</p></Show>
  </div>;
}

function PullRequests(props: {
  path: string; refs: Ref[]; head?: string; selectedId: string | null; canWrite: boolean;
  onSelect: (id: string) => void;
}) {
  const session = useSession();
  const [pulls, setPulls] = createSignal<PullRequest[]>();
  const [loading, setLoading] = createSignal(false);
  const [creating, setCreating] = createSignal(false);
  const [editingPull, setEditingPull] = createSignal(false);
  const [title, setTitle] = createSignal("");
  const [customTitle, setCustomTitle] = createSignal(false);
  const [body, setBody] = createSignal("");
  const [source, setSource] = createSignal("");
  const [target, setTarget] = createSignal("");
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [pullDiff, setPullDiff] = createSignal<Result>();
  const [diffLoading, setDiffLoading] = createSignal(false);
  const [diffError, setDiffError] = createSignal("");
  let diffAbort: AbortController | undefined;
  const branches = () => props.refs.filter((ref) => ref.kind === "branch");
  const suggestedTitle = () => {
    if (!source() || source() === target()) return "";
    const name = source().replace(/^refs\/heads\//, "").replace(/[\/_-]+/g, " ").trim();
    return (name.charAt(0).toUpperCase() + name.slice(1)).slice(0, 200);
  };
  const draftTitle = () => customTitle() ? title() : suggestedTitle();
  const selected = () => pulls()?.find((pull) => pull.id === props.selectedId);
  const endpoint = () => `/api/fs/git/pulls?path=${encodeURIComponent(props.path)}`;
  const load = async () => {
    setLoading(true);
    try { const value = await session.client.json<{ pull_requests: PullRequest[] }>(endpoint()); setPulls(value.pull_requests); }
    catch (err) { setError(err instanceof Error ? err.message : String(err)); }
    finally { setLoading(false); }
  };
  onSettled(() => {
    const head = props.head?.startsWith("refs/heads/") ? props.head : branches()[0]?.name;
    const sourceDefault = branches().find((branch) => branch.name !== head)?.name ?? head ?? "";
    setSource(sourceDefault); setTarget(head ?? "");
    void load();
  });
  createEffect(() => selected(), (pull) => {
    diffAbort?.abort();
    setPullDiff(undefined);
    setDiffError("");
    if (!pull) { setDiffLoading(false); return; }
    const abort = new AbortController();
    diffAbort = abort;
    setDiffLoading(true);
    const params = new URLSearchParams({ path: props.path, view: "compare", revision: pull.source_branch, base: pull.target_branch });
    void session.client.json<Result>(`/api/fs/git?${params}`, { signal: abort.signal })
      .then((result) => {
        if (result.compareError) setDiffError(result.compareError);
        else setPullDiff(result);
      })
      .catch((err: unknown) => {
        if (!abort.signal.aborted) setDiffError(err instanceof Error ? err.message : String(err));
      })
      .finally(() => { if (!abort.signal.aborted) setDiffLoading(false); });
  });
  const act = async (pull: PullRequest, action: "close" | "reopen" | "merge") => {
    setBusy(true); setError("");
    try {
      const suffix = action === "merge" ? `/${pull.id}/merge` : `/${pull.id}`;
      const response = await session.client.fetch(`/api/fs/git/pulls${suffix}?path=${encodeURIComponent(props.path)}`, action === "merge"
        ? { method: "POST" }
        : { method: "PATCH", headers: { "content-type": "application/json" }, body: JSON.stringify({ state: action === "close" ? "closed" : "open" }) });
      const result = await response.json().catch(() => ({}));
      if (!response.ok) throw new Error(result.error ?? `HTTP ${response.status}`);
      toast(action === "merge" ? "Pull request merged" : action === "close" ? "Pull request closed" : "Pull request reopened");
      await load();
    } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
    finally { setBusy(false); }
  };
  const create = async (event: SubmitEvent) => {
    event.preventDefault(); setBusy(true); setError("");
    try {
      const result = await session.client.post<{ id: string }>(endpoint(), { title: draftTitle().trim(), body: body().trim(), source_branch: source(), target_branch: target() });
      setTitle(""); setBody(""); setCreating(false); await load(); props.onSelect(result.id);
      toast("Pull request created");
    } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
    finally { setBusy(false); }
  };
  const edit = async (event: SubmitEvent) => {
    event.preventDefault();
    const pull = selected();
    if (!pull) return;
    setBusy(true); setError("");
    try {
      await session.client.fetch(`/api/fs/git/pulls/${pull.id}?path=${encodeURIComponent(props.path)}`, {
        method: "PATCH", headers: { "content-type": "application/json" },
        body: JSON.stringify({ title: title().trim(), body: body().trim() }),
      }).then(async (response) => {
        const result = await response.json().catch(() => ({}));
        if (!response.ok) throw new Error(result.error ?? `HTTP ${response.status}`);
      });
      setEditingPull(false); await load(); toast("Pull request updated");
    } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
    finally { setBusy(false); }
  };
  return <section class="git-card git-pull-requests">
    <div class="git-pr-heading"><div><h2>Pull requests</h2><p class="muted">Propose and merge branch changes into this repository.</p></div>
      <Show when={!creating() && !props.selectedId && props.canWrite}><Button icon="plus" variant="primary" onClick={() => { setTitle(""); setCustomTitle(false); setBody(""); setCreating(true); }}>New pull request</Button></Show>
      <Show when={props.selectedId}><Button onClick={() => props.onSelect("")}>All requests</Button></Show>
    </div>
    <Show when={error()}><p class="git-notice git-error" role="alert">{error()}</p></Show>
    <Show when={creating()}>
      <form class="git-pr-form" onSubmit={create}>
        <label>Title<input class="ui-input" value={draftTitle()} onInput={(event) => { setTitle(event.currentTarget.value); setCustomTitle(true); }} required maxlength={200} placeholder="Describe the change" /></label>
        <div class="git-pr-branches"><div class="git-pr-branch-field"><span>Source branch</span><BranchPicker selected={source()} refs={branches()} label="Choose branch" includeDefault={false} onSelect={setSource} /></div>
          <Icon name="arrowLeft" /><div class="git-pr-branch-field"><span>Target branch</span><BranchPicker selected={target()} refs={branches()} label="Choose branch" includeDefault={false} onSelect={setTarget} /></div></div>
        <label>Description<textarea class="ui-input" rows={4} value={body()} onInput={(event) => setBody(event.currentTarget.value)} maxlength={20000} placeholder="What changed and why?" /></label>
        <div class="git-actions"><Button onClick={() => setCreating(false)}>Cancel</Button><Button type="submit" variant="primary" disabled={busy() || !source() || !target() || source() === target() || !draftTitle().trim()}>Create pull request</Button></div>
      </form>
    </Show>
    <Show when={editingPull() && selected()}>
      <form class="git-pr-form" onSubmit={edit}>
        <label>Title<input class="ui-input" value={title()} onInput={(event) => setTitle(event.currentTarget.value)} required maxlength={200} /></label>
        <label>Description<textarea class="ui-input" rows={4} value={body()} onInput={(event) => setBody(event.currentTarget.value)} maxlength={20000} /></label>
        <div class="git-actions"><Button disabled={busy()} onClick={() => setEditingPull(false)}>Cancel</Button><Button type="submit" variant="primary" disabled={busy() || !title().trim()}>Save pull request</Button></div>
      </form>
    </Show>
    <Show when={!creating()}>
      <Show when={selected()} fallback={<Show when={!props.selectedId}>
        <Show when={!loading()} fallback={<div class="center"><Spinner /></div>}>
          <Show when={pulls()?.length} fallback={<div class="git-pr-empty"><Icon name="git" /><strong>No pull requests yet</strong><span>Open a pull request to review a branch before merging.</span></div>}>
            <div class="git-pr-list"><For each={pulls()}>{(pull) => <button class="git-pr-row" onClick={() => props.onSelect(pull.id)}>
              <span class={"git-pr-state " + pull.state}><Icon name={pull.state === "merged" ? "check" : "git"} /></span>
              <span class="git-pr-title"><strong>{pull.title}</strong><small>#{pull.id.slice(0, 8)} · {pull.source_branch.replace("refs/heads/", "")} → {pull.target_branch.replace("refs/heads/", "")}{pull.author ? ` · ${pull.author}` : ""}</small></span>
              <span class="git-pr-state-label">{pull.state}</span>
            </button>}</For></div>
          </Show>
        </Show>
      </Show>}>
        {(pull) => <Show when={!editingPull()}><article class="git-pr-detail">
          <div class="git-pr-detail-heading"><span class={"git-pr-state " + pull().state}><Icon name={pull().state === "merged" ? "check" : "git"} /></span><div><span class="settings-eyebrow">Pull request · {pull().state} · #{pull().id.slice(0, 8)}</span><h3>{pull().title}</h3><p>Opened by {pull().author || "a workspace member"} on {new Date(pull().created_at).toLocaleDateString()}</p></div></div>
          <div class="git-pr-branch-summary"><span><small>FROM</small><strong>{pull().source_branch.replace("refs/heads/", "")}</strong></span><Icon name="arrowLeft" /><span><small>INTO</small><strong>{pull().target_branch.replace("refs/heads/", "")}</strong></span></div>
          <Show when={pull().body}><p class="git-pr-body">{pull().body}</p></Show>
          <GitCardLinks text={`${pull().title}\n${pull().body}`} />
          <div class="git-pr-detail-actions">
            <Show when={props.canWrite && !editingPull()}><Button icon="pencil" onClick={() => { setTitle(pull().title); setBody(pull().body); setEditingPull(true); }}>Edit</Button></Show>
            <Show when={pull().state === "open"}><Button icon="check" variant="primary" disabled={busy() || !props.canWrite} onClick={() => void act(pull(), "merge")}>Merge pull request</Button><Button disabled={busy() || !props.canWrite} onClick={() => void act(pull(), "close")}>Close</Button></Show>
            <Show when={pull().state === "closed"}><Button disabled={busy() || !props.canWrite} onClick={() => void act(pull(), "reopen")}>Reopen</Button></Show>
            <Show when={pull().state === "merged" && pull().merge_commit}><code class="git-sha">{short(pull().merge_commit!)}</code></Show>
          </div>
          <PullDiscussion path={props.path} id={pull().id} />
          <section class="git-pr-changes" aria-label="Pull request code changes">
            <div class="git-pr-changes-heading"><div><h4>Code changes</h4><p class="muted">Review the changes from {pull().source_branch.replace("refs/heads/", "")} into {pull().target_branch.replace("refs/heads/", "")}.</p></div>
              <Show when={pullDiff()?.count !== undefined}><span class="git-pr-change-count"><Icon name="file" /> {pullDiff()!.count} {pullDiff()!.count === 1 ? "file" : "files"}</span></Show>
            </div>
            <Show when={diffLoading()}><div class="git-diff-loading"><Spinner /> Loading pull request diff…</div></Show>
            <Show when={diffError()}><div class="git-notice git-error" role="alert">{diffError()}</div></Show>
            <Show when={!diffLoading() && pullDiff()}>{(diff) => <Patch result={diff()} />}</Show>
          </section>
        </article></Show>}
      </Show>
    </Show>
  </section>;
}

type PullComment = { id: string; author: string; body: string; created_at: string };

function PullDiscussion(props: { path: string; id: string }) {
  const session = useSession();
  const [comments, setComments] = createSignal<PullComment[]>();
  const [draft, setDraft] = createSignal("");
  const [error, setError] = createSignal("");
  const [sending, setSending] = createSignal(false);
  const endpoint = () => `/api/fs/git/pulls/${props.id}/comments?path=${encodeURIComponent(props.path)}`;
  const load = async () => {
    setError("");
    try {
      const result = await session.client.json<{ comments: PullComment[] }>(endpoint());
      setComments(result.comments);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };
  onSettled(() => { void load(); });
  const post = async (event: SubmitEvent) => {
    event.preventDefault();
    const body = draft().trim();
    if (!body || sending()) return;
    setSending(true);
    setError("");
    try {
      const comment = await session.client.post<PullComment>(endpoint(), { body });
      setDraft("");
      setComments((thread) => [...(thread ?? []), comment]);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setSending(false);
    }
  };
  return <section class="git-pr-discussion" aria-label="Pull request discussion">
    <h4>Discussion <Show when={comments()}><small>{comments()?.length}</small></Show></h4>
    <Show when={comments()} fallback={<Show when={!error()}><Spinner /></Show>}>
      <For each={comments()} fallback={<p class="muted">No comments yet.</p>}>{(comment) =>
        <article class="git-pr-comment">
          <header><strong>{comment.author}</strong><time>{new Date(comment.created_at).toLocaleString()}</time></header>
          <p>{comment.body}</p>
        </article>
      }</For>
    </Show>
    <Show when={error()}><p class="git-error" role="alert">{error()}</p></Show>
    <Show when={error() && !comments()}><Button onClick={() => void load()}>Retry loading comments</Button></Show>
    <form onSubmit={post}>
      <label for="git-pr-comment">Leave a comment</label>
      <textarea id="git-pr-comment" class="ui-input" rows={3} value={draft()} maxlength={10000}
        disabled={sending()} onInput={(event) => setDraft(event.currentTarget.value)} />
      <Button type="submit" variant="primary" disabled={sending() || !draft().trim()}>{sending() ? "Posting…" : "Comment"}</Button>
    </form>
  </section>;
}

function SourceCode(props: {
  text: string; extension: string; hunks?: Hunk[]; selection: string | null;
  lineHref: (line: string) => string; commitHref: (id: string) => string;
}) {
  let code!: HTMLDivElement;
  const selection = () => props.selection?.match(/^(\d+)(?:-(\d+))?$/)?.slice(1).map(Number) ?? [];
  const lines = createMemo(() => {
    const text = props.text;
    const numbers = text ? text.replace(/\r?\n$/, "").split(/\r?\n/) : [];
    let index = 0;
    return numbers.map((text, row) => {
      const hunk = props.hunks?.[index];
      if (hunk && row + 1 === hunk.start + hunk.lines) index++;
      const blame = props.hunks?.[index];
      return { text, blame: blame?.start === row + 1 ? blame : undefined };
    });
  });
  const [more, setMore] = createSignal(false);
  const visible = () => more() ? lines() : lines().slice(0, Math.max(2000, selection()[1] || selection()[0] || 0));
  onSettled(() => {
    const first = selection()[0];
    if (first) code.querySelector(`[data-line="${first}"]`)?.scrollIntoView({ block: "center" });
  });
  return <>
    <div class="git-code" ref={code}>
      <table aria-label={props.hunks ? "Blame annotations" : "Source code"}><tbody>
        <For each={visible()} fallback={<tr><td class="git-notice muted">Empty file</td></tr>}>{(row, index) => {
          const number = () => index() + 1;
          return <tr data-line={number()} class={{ "git-line-selected": number() >= (selection()[0] ?? Infinity) && number() <= (selection()[1] || selection()[0] || 0) }}>
            <Show when={props.hunks}><td class="git-blame">
              <Show when={row.blame}>{(hunk) => <GitLink href={props.commitHref(hunk().id)} title={date(hunk().time)}><code>{short(hunk().id)}</code> {hunk().author}</GitLink>}</Show>
            </td></Show>
            <td class="git-line-number"><a href={props.lineHref(String(number()))} onClick={(e) => {
              if (e.metaKey || e.ctrlKey || e.altKey || e.button !== 0) return;
              e.preventDefault();
              const previous = selection()[0];
              const range = e.shiftKey && previous ? [Math.min(previous, number()), Math.max(previous, number())].join("-") : String(number());
              navigate(props.lineHref(range));
            }}>{number()}</a></td>
            <td class="git-line-text"><code innerHTML={highlight(row.text || " ", props.extension)} /></td>
          </tr>;
        }}</For>
      </tbody></table>
    </div>
    <Show when={visible().length < lines().length}>
      <div class="git-notice"><Button onClick={() => setMore(true)}>Show all {lines().length} lines</Button></div>
    </Show>
  </>;
}

function Patch(props: { result: Result }) {
  const files = createMemo(() => {
    type Row = { text: string; kind: "add" | "delete" | "context" | "hunk" | "meta"; oldLine?: number; newLine?: number };
    type FileDiff = { name: string; rows: Row[]; added: number; deleted: number; status?: string };
    const output: FileDiff[] = [];
    let current: FileDiff | undefined;
    let oldLine = 0;
    let newLine = 0;
    const lines = props.result.patch?.replace(/\n$/, "").split("\n") ?? [];
    for (const line of lines) {
      if (line.startsWith("diff --git ")) {
        const boundary = line.lastIndexOf(" b/");
        let name = boundary >= 0 ? line.slice(boundary + 3) : line.slice("diff --git ".length);
        name = name.replace(/^"|"$/g, "");
        current = { name, rows: [], added: 0, deleted: 0 };
        output.push(current);
        continue;
      }
      if (!current) {
        current = { name: "Changes", rows: [], added: 0, deleted: 0 };
        output.push(current);
      }
      if (line.startsWith("@@")) {
        const hunk = line.match(/^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/);
        if (hunk) { oldLine = Number(hunk[1]); newLine = Number(hunk[2]); }
        current.rows.push({ text: line, kind: "hunk" });
      } else if (line.startsWith("new file mode ")) {
        current.status = "Added";
      } else if (line.startsWith("deleted file mode ")) {
        current.status = "Deleted";
      } else if (line.startsWith("rename from ")) {
        current.status = "Renamed";
      } else if (line.startsWith("index ") || line.startsWith("--- ") || line.startsWith("+++ ") || line.startsWith("similarity index ") || line.startsWith("rename to ")) {
        continue;
      } else if (line.startsWith("+") && !line.startsWith("+++")) {
        current.added++;
        current.rows.push({ text: line.slice(1), kind: "add", newLine: newLine++ });
      } else if (line.startsWith("-") && !line.startsWith("---")) {
        current.deleted++;
        current.rows.push({ text: line.slice(1), kind: "delete", oldLine: oldLine++ });
      } else if (line.startsWith(" ")) {
        current.rows.push({ text: line.slice(1), kind: "context", oldLine: oldLine++, newLine: newLine++ });
      } else {
        current.rows.push({ text: line, kind: "meta" });
      }
    }
    return output;
  });
  return (
    <section class="git-card git-diff-card">
      <h2 class="git-card-heading">
        {props.result.count ?? 0} {props.result.count === 1 ? "changed file" : "changed files"}
        <Show when={props.result.base}>{(base) => <small class="muted"> {short(base().id)} → {short(props.result.commit!.id)}</small>}</Show>
      </h2>
      <Show when={files().length > 0} fallback={<div class="git-notice muted">No changes between these snapshots.</div>}>
        <div class="git-diff-files"><For each={files()}>{(file) => <details class="git-diff-file" open>
          <summary><Icon name="chevron" /><Icon name="file" /><strong>{file.name}</strong><Show when={file.status}><span class="git-diff-file-status">{file.status}</span></Show><span class="git-diff-stats"><b>+{file.added}</b><i>−{file.deleted}</i></span></summary>
          <Show when={file.rows.length > 0} fallback={<div class="git-diff-empty">No text diff is available for this file.</div>}>
          <div class="git-diff-scroll"><table class="git-diff-table"><tbody><For each={file.rows}>{(row) => <tr class={"git-diff-row " + row.kind}>
            <td class="git-diff-number">{row.oldLine ?? ""}</td><td class="git-diff-number">{row.newLine ?? ""}</td><td class="git-diff-code"><code>{row.text || " "}</code></td>
          </tr>}</For></tbody></table></div>
          </Show>
        </details>}</For></div>
      </Show>
      <Show when={props.result.truncated}><div class="git-notice muted">Diff preview truncated.</div></Show>
    </section>
  );
}
