import { For, Match, Show, Switch, createEffect, createMemo, createSignal, onSettled, useContext } from "solid-js";
import { ApiError, type FileMeta } from "@stilla/sdk";
import { EmptyState, Icon, Spinner, Toasts, toast, type IconName } from "@stilla/ui";
import { FileCollection, SearchPage, TrashPage } from "./Collections";
import { UnlockFolder } from "./FolderPassword";
import { Folder } from "./Folder";
import { Flow } from "./Flow";
import { GitFolder } from "./files/GitRepository";
import { Inspector, type InspectorTab } from "./files/Inspector";
import { ServerPicker } from "./Servers";
import { MediaNavigation } from "./MediaNavigation";
import { Login } from "./Login";
import { Palette } from "./Palette";
import { PluginsPage } from "./Plugins";
import { SettingsPage } from "./Settings";
import { StreamingPage } from "./StreamingPage";
import { AccountsPage, StorageMeter } from "./Accounts";
import { SharePage } from "./Share";
import { Viewer } from "./Viewer";
import { fileHref, filePath, location, navigate } from "./router";
import { parentOf } from "./format";
import { SessionContext } from "./session";

export function App() {
  const session = useContext(SessionContext);
  return (
    <>
      <Switch>
        {/* A share link opens for anyone, signed in or not (doc 12). */}
        <Match when={location().pathname.startsWith("/s/") && location().pathname.split("/")[2]}>
          {(token) => <SharePage token={token()} />}
        </Match>
        <Match when={session.user() === undefined}>
          <div class="center full">
            <Spinner />
          </div>
        </Match>
        <Match when={session.user() === null}>
          <Login />
        </Match>
        <Match when={session.user()}>
          <Shell />
        </Match>
      </Switch>
      <Toasts />
    </>
  );
}

type Page =
  | { kind: "files"; path: string }
  | { kind: "starred" }
  | { kind: "recent" }
  | { kind: "trash" }
  | { kind: "search"; q: string }
  | { kind: "plugins" }
  | { kind: "streaming" }
  | { kind: "accounts" }
  | { kind: "settings" };

function page(pathname: string, search: string): Page | undefined {
  const p = filePath(pathname);
  if (p !== undefined) return { kind: "files", path: p };
  if (pathname === "/starred") return { kind: "starred" };
  if (pathname === "/recent") return { kind: "recent" };
  if (pathname === "/trash") return { kind: "trash" };
  if (pathname === "/streaming") return { kind: "streaming" };
  if (pathname === "/plugins") return { kind: "plugins" };
  if (pathname === "/members" || pathname === "/mounts") return { kind: "settings" };
  if (pathname === "/accounts") return { kind: "accounts" };
  if (pathname === "/settings") return { kind: "settings" };
  if (pathname === "/search") return { kind: "search", q: new URLSearchParams(search).get("q") ?? "" };
  return undefined;
}

function Shell() {
  const session = useContext(SessionContext);
  const current = createMemo(() => page(location().pathname, location().search) ?? ({ kind: "files", path: "/" } as Page));
  createEffect(
    () => current(),
    (p) => {
      if (p) document.title = p.kind === "files" ? `Stilla: ${p.path}` : "Stilla";
    },
  );
  // Anything that is not a known route (`/`, `/login`) lands on Home.
  createEffect(
    () => page(location().pathname, location().search),
    (p) => {
      if (p === undefined) navigate("/f/", { replace: true });
    },
  );
  const linkedWorkspace = createMemo(() => {
    const params = new URLSearchParams(location().search);
    const page = current().kind;
    const deepLink = (page === "files" || page === "streaming") && params.has("ws");
    return deepLink ? params.get("ws") : null;
  });
  createEffect(
    () => [linkedWorkspace(), session.orgs()] as const,
    ([id, orgs]) => {
      if (id && orgs.some((org) => org.id === id) && session.workspace()?.id !== id) session.selectWorkspace(id);
    },
  );
  const locationWorkspace = () => {
    const active = session.workspace();
    return !linkedWorkspace() || linkedWorkspace() === active?.id ? active : undefined;
  };
  const [inspect, setInspect] = createSignal<{ path: string; tab: InspectorTab } | undefined>();
  const [palette, setPalette] = createSignal(false);
  const [mobileNavOpen, setMobileNavOpen] = createSignal(false);
  onSettled(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMobileNavOpen(false);
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPalette((p) => !p);
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });
  const onInspect = (path: string, tab: InspectorTab) => setInspect({ path, tab });

  return (
    <div class={["layout", { "with-inspector": !!inspect() }]}>
      <header class="mobile-shell-header">
        <button
          class="mobile-menu-button"
          type="button"
          aria-label={mobileNavOpen() ? "Close navigation menu" : "Open navigation menu"}
          aria-expanded={mobileNavOpen() ? "true" : "false"}
          onClick={() => { setMobileNavOpen(!mobileNavOpen()); }}
        >
          <Icon name={mobileNavOpen() ? "x" : "menu"} />
        </button>
        <span class="mobile-shell-title">{session.workspace()?.name ?? "Stilla"}</span>
      </header>
      <Show when={mobileNavOpen()}>
        <button class="mobile-nav-backdrop" aria-label="Close navigation menu" onClick={() => setMobileNavOpen(false)} />
      </Show>
      <Sidebar
        onSearch={() => { setPalette(true); setMobileNavOpen(false); }}
        mobileOpen={mobileNavOpen()}
        onClose={() => setMobileNavOpen(false)}
      />
      <main class="content">
        <Show when={locationWorkspace()} fallback={
          <Show when={linkedWorkspace()} fallback={
            <Show when={current().kind === "settings"} fallback={<EmptyState icon="folder" title="You are not in a workspace yet" />}>
              <SettingsPage />
            </Show>
          }>
            <Show when={session.orgs().some((org) => org.id === linkedWorkspace())}
              fallback={<EmptyState icon="lock" title="You don’t have access to this workspace" />}>
              <div class="center"><Spinner /></div>
            </Show>
          </Show>
        }>
          {(ws) => (
            // Keyed on workspace + location: navigating builds the view afresh.
            <For each={[`${ws().id}:${location().pathname}${location().search}`]}>
              {() => {
                const p = current();
                switch (p.kind) {
                  case "files":
                    return <Location path={p.path} onInspect={onInspect} />;
                  case "starred":
                  case "recent":
                    return <FileCollection kind={p.kind} onInspect={onInspect} />;
                  case "trash":
                    return <TrashPage />;
                  case "search":
                    return <SearchPage query={p.q} />;
                  case "streaming":
                    return <StreamingPage />;
                  case "plugins":
                    return <PluginsPage />;
                  case "accounts":
                    return <AccountsPage />;
                  case "settings":
                    return <SettingsPage />;
                }
              }}
            </For>
          )}
        </Show>
      </main>
      <Show when={inspect()}>
        {(i) => (
          <For each={[i().path]}>
            {() => (
              <Inspector
                path={i().path}
                tab={i().tab}
                onTab={(tab) => setInspect({ path: i().path, tab })}
                onClose={() => setInspect(undefined)}
              />
            )}
          </For>
        )}
      </Show>
      <Show when={palette()}>
        <Palette onClose={() => setPalette(false)} />
      </Show>
    </div>
  );
}

/** Stat the path, then show a folder or a file. */
function Location(props: { path: string; onInspect: (path: string, tab: InspectorTab) => void }) {
  const session = useContext(SessionContext);
  const [meta, setMeta] = createSignal<FileMeta | undefined>();
  const [error, setError] = createSignal("");
  const params = new URLSearchParams(location().search);
  const [lockedPath, setLockedPath] = createSignal<string>();
  const load = () => {
    setError("");
    session.client.stat(props.path).then((meta) => {
      setLockedPath(undefined);
      setMeta(meta);
    }, (err) => {
      setLockedPath(err instanceof ApiError ? err.lockedPath : undefined);
      setError(err instanceof Error ? err.message : String(err));
    });
  };
  load();
  return (
    <Show when={!error()} fallback={
      <Show when={lockedPath()} fallback={<EmptyState icon="x" title="Not found">{error()}</EmptyState>}>
        {(path) => <UnlockFolder path={path()} onUnlocked={load} onCancel={() => navigate(fileHref(parentOf(path())))} />}
      </Show>
    }>
      <Show when={meta()} fallback={<div class="center"><Spinner /></div>}>
        {(m) => {
          const folder = () => <Folder path={m().path} onInspect={props.onInspect} />;
          if (m().kind === "dir" && /\.flow$/i.test(m().name) && !params.has("worktree")) return <Flow path={m().path} onInspect={props.onInspect} />;
          if (m().kind === "dir" && !params.has("worktree")) {
            const normal = () => (m().handlers ?? []).some((handler) => handler !== "files.raw")
              ? <Viewer meta={m()} onInspect={props.onInspect} />
              : folder();
            return <GitFolder path={m().path} fallback={normal} />;
          }
          return m().kind === "dir" ? folder() : <Viewer meta={m()} onInspect={props.onInspect} />;
        }}
      </Show>
    </Show>
  );
}

function NavItem(props: { href: string; icon: IconName; label: string; active: boolean; onNavigate?: () => void }) {
  return (
    <a
      class={["nav-item", { active: props.active }]}
      href={props.href}
      onClick={(e) => {
        e.preventDefault();
        props.onNavigate?.();
        navigate(props.href);
      }}
    >
      <Icon name={props.icon} /> {props.label}
    </a>
  );
}

function Sidebar(props: { onSearch: () => void; mobileOpen: boolean; onClose: () => void }) {
  const session = useContext(SessionContext);
  const [open, setOpen] = createSignal(false);
  const at = (prefix: string) => prefix === "/settings" && (location().pathname === "/members" || location().pathname === "/mounts")
    || location().pathname === prefix || location().pathname.startsWith(prefix + "/");
  const mac = navigator.platform.toLowerCase().includes("mac");
  // Instance administrators also manage plugins.
  const [admin, setAdmin] = createSignal(false);
  void session.client
    .fetch("/api/platform/auth/me")
    .then((r) => (r.ok ? r.json() : {}))
    .then((me: { global_admin?: boolean }) => setAdmin(!!me.global_admin))
    .catch(() => {});
  return (
    <nav class={["sidebar", { "mobile-nav-open": props.mobileOpen }]} aria-label="Workspace">
      <div class="workspace">
        <button class="workspace-button" onClick={() => setOpen(!open())} aria-expanded={open() ? "true" : "false"}>
          <span class="avatar">{(session.workspace()?.name ?? "?").slice(0, 1).toUpperCase()}</span>
          <span class="ellipsis">{session.workspace()?.name ?? "No workspace"}</span>
          <Icon name="chevronDown" />
        </button>
        <Show when={open()}>
          <div class="workspace-list">
            <For each={session.orgs()}>
              {(org) => (
                <button
                  class={["ui-menu-item", { active: org.id === session.workspace()?.id }]}
                  onClick={() => {
                    session.selectWorkspace(org.id);
                    setOpen(false);
                    props.onClose();
                    navigate("/f/");
                  }}
                >
                  <span class="avatar small">{org.name.slice(0, 1).toUpperCase()}</span>
                  <span class="ellipsis">{org.name}</span>
                  <Show when={org.id === session.workspace()?.id}>
                    <Icon name="check" />
                  </Show>
                </button>
              )}
            </For>
            <button
              class="ui-menu-item"
              onClick={async () => {
                setOpen(false);
                const name = window.prompt("Name of the new workspace")?.trim();
                if (!name) return;
                const slug = name.toLowerCase().normalize("NFKD").replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 40) || "workspace";
                const res = await session.client.fetch("/api/platform/organization", {
                  method: "POST",
                  headers: { "content-type": "application/json" },
                  body: JSON.stringify({ name, slug: `${slug}-${Math.random().toString(36).slice(2, 6)}` }),
                });
                if (!res.ok) {
                  const body = await res.json().catch(() => ({}));
                  toast(`Could not create it: ${body.error ?? body.message ?? res.status}`, { error: true });
                  return;
                }
                const org = await res.json();
                await session.signedIn();
                session.selectWorkspace(org.id);
                props.onClose();
                navigate("/f/");
              }}
            >
              <Icon name="plus" />
              <span class="ellipsis">New workspace…</span>
            </button>
          </div>
        </Show>
      </div>
      <button class="nav-item search-item" onClick={props.onSearch}>
        <Icon name="search" /> Search
        <kbd>{mac ? "⌘K" : "Ctrl K"}</kbd>
      </button>
      <NavItem href="/f/" icon="home" label="Home" active={at("/f")} onNavigate={props.onClose} />
      <NavItem href="/recent" icon="clock" label="Recent" active={at("/recent")} onNavigate={props.onClose} />
      <NavItem href="/starred" icon="star" label="Starred" active={at("/starred")} onNavigate={props.onClose} />
      <Show when={session.plugins().some((plugin) => plugin.id === "media")}>
        <MediaNavigation onNavigate={props.onClose} />
      </Show>
      <NavItem href="/trash" icon="trash" label="Trash" active={at("/trash")} onNavigate={props.onClose} />
      <div class="sidebar-foot">
        <Show when={admin()}>
          <NavItem href="/plugins" icon="plug" label="Plugins" active={at("/plugins")} onNavigate={props.onClose} />
          <NavItem href="/accounts" icon="users" label="Accounts" active={at("/accounts")} onNavigate={props.onClose} />
        </Show>
        <NavItem href="/settings" icon="settings" label="Settings" active={at("/settings")} onNavigate={props.onClose} />
        <a class="nav-item" href="/admin/">
          <Icon name="settings" /> Admin
        </a>
        <ServerPicker />
        <StorageMeter />
        <div class="account">
          <span class="avatar small">{(session.user()?.email ?? "?").slice(0, 1).toUpperCase()}</span>
          <span class="ellipsis muted small" title={session.user()?.email}>
            {session.user()?.email}
          </span>
          <button class="account-out" title="Sign out" aria-label="Sign out" onClick={() => void session.logout()}>
            <Icon name="logout" />
          </button>
        </div>
      </div>
    </nav>
  );
}
