import { For, Show, createEffect, createSignal, onCleanup } from "solid-js";
import { Client, connectServer, galleryHref, mediaGalleries, savedServers, type MediaGallery, type Organization, type Sdk } from "@stilla/sdk";
import { Icon } from "./Icon";
import { Drawer } from "./Panels";

const kindIcons = { movies: "film", tv: "tv", music: "music", videos: "clips", photos: "image", games: "gamepad", ebooks: "book" } as const;

interface StreamingProvider { id: string; name: string }

export function GalleryBrowser(props: { sdk: Sdk; path: string; onClose: () => void }) {
  const [workspaces, setWorkspaces] = createSignal<Organization[]>([]);
  const [galleries, setGalleries] = createSignal<MediaGallery[]>();
  const [providers, setProviders] = createSignal<StreamingProvider[]>();
  const [scope, setScope] = createSignal("");
  const [expanded, setExpanded] = createSignal<"workspace" | "server">();
  const [error, setError] = createSignal("");
  const [providerError, setProviderError] = createSignal("");
  const [address, setAddress] = createSignal("");
  const [serverError, setServerError] = createSignal("");
  const servers = savedServers();
  const activeWorkspace = () => workspaces().find((workspace) => workspace.id === props.sdk.client.workspace);
  const workspaceName = () => workspaces().find((workspace) => workspace.id === scope())?.name
    ?? (activeWorkspace() ? activeWorkspace()!.name + (workspaces().length > 1 ? " · All galleries" : "") : "All workspaces");
  const toggle = (name: "workspace" | "server") => setExpanded(expanded() === name ? undefined : name);
  const select = (id: string) => { setScope(id); setExpanded(undefined); };
  const providerWorkspace = () => scope() || props.sdk.client.workspace || "";
  const streamingHref = (id: string) => {
    const path = providerWorkspace() === props.sdk.client.workspace ? props.path || "/" : "/";
    const params = new URLSearchParams({ provider: id, path, ws: providerWorkspace() });
    return `/streaming?${params}`;
  };
  const activeProvider = new URLSearchParams(window.location.search).get("provider");
  const activeStreamWorkspace = new URLSearchParams(window.location.search).get("ws") ?? props.sdk.client.workspace ?? "";
  const switchServer = (value: string) => {
    try {
      setServerError("");
      if (!connectServer(value)) setExpanded(undefined);
    } catch (err) {
      setServerError(err instanceof Error ? err.message : String(err));
    }
  };
  let disposed = false;
  onCleanup(() => { disposed = true; });
  void (async () => {
    try {
      const available = await props.sdk.client.organizations();
      if (disposed) return;
      setWorkspaces(available);
      const result = await mediaGalleries(props.sdk.client, available);
      if (disposed) return;
      setGalleries(result.galleries);
      if (result.partial) setError("Some workspaces could not be loaded.");
    } catch (err) {
      if (disposed) return;
      setError(err instanceof Error ? err.message : String(err));
      setGalleries([]);
    }
  })();
  createEffect(() => {
    const workspace = providerWorkspace();
    const client = workspace === props.sdk.client.workspace ? props.sdk.client : new Client(workspace);
    let disposed = false;
    setProviders(undefined);
    setProviderError("");
    void client.json<{ providers: StreamingProvider[] }>("/p/media/streaming/providers")
      .then(({ providers }) => { if (!disposed) setProviders(providers); })
      .catch((err) => {
        if (!disposed) {
          setProviderError(err instanceof Error ? err.message : String(err));
          setProviders([]);
        }
      });
    onCleanup(() => { disposed = true; });
  });

  return (
    <Drawer title="Media galleries" left onClose={props.onClose}>
      <div class="mc-gallery-context">
        <button type="button" class="mc-gallery-control" disabled={workspaces().length < 2}
          aria-label="Switch workspace" aria-expanded={expanded() === "workspace" ? "true" : "false"} onClick={() => toggle("workspace")}>
          <span class="mc-gallery-icon"><Icon name="files" size={19} /></span>
          <span class="mc-gallery-text"><small>Workspace</small><strong>{workspaceName()}</strong></span>
          <Show when={workspaces().length > 1}><Icon name={expanded() === "workspace" ? "up" : "down"} size={15} /></Show>
        </button>
        <Show when={expanded() === "workspace"}>
          <div class="mc-gallery-options" role="group" aria-label="Workspaces">
            <button type="button" aria-pressed={!scope() ? "true" : "false"} onClick={() => select("")}>All workspaces<Show when={!scope()}><Icon name="check" size={15} /></Show></button>
            <For each={workspaces()}>{(workspace) => (
              <button type="button" aria-pressed={scope() === workspace.id ? "true" : "false"} onClick={() => select(workspace.id)}>
                <span>{workspace.name}</span>
                <Show when={workspace.id === props.sdk.client.workspace}><small>Current</small></Show>
                <Show when={scope() === workspace.id}><Icon name="check" size={15} /></Show>
              </button>
            )}</For>
          </div>
        </Show>
        <button type="button" class="mc-gallery-control" aria-label="Switch server" aria-expanded={expanded() === "server" ? "true" : "false"} onClick={() => toggle("server")}>
          <span class="mc-gallery-icon"><Icon name="server" size={19} /></span>
          <span class="mc-gallery-text"><small>Server</small><strong title={window.location.origin}>{window.location.host}</strong></span>
          <Icon name={expanded() === "server" ? "up" : "down"} size={15} />
        </button>
        <Show when={expanded() === "server"}>
          <div class="mc-gallery-options" role="group" aria-label="Saved servers">
            <For each={servers}>{(server) => (
              <button type="button" aria-current={server === window.location.origin ? "true" : undefined} onClick={() => switchServer(server)}>
                <span class="mc-gallery-text"><strong>{new URL(server).host}</strong><small>{server}</small></span>
                <Show when={server === window.location.origin}><small>Current</small></Show>
              </button>
            )}</For>
            <form class="mc-gallery-connect" novalidate onSubmit={(event) => { event.preventDefault(); switchServer(address()); }}>
              <label for="gallery-server-address">Server address</label>
              <div><input id="gallery-server-address" type="url" value={address()} placeholder="http://localhost:8640"
                onInput={(event) => { setAddress(event.currentTarget.value); setServerError(""); }} />
                <button type="submit" disabled={!address().trim()}>Open</button></div>
              <Show when={serverError()}><p role="alert">{serverError()}</p></Show>
            </form>
          </div>
        </Show>
      </div>
      <nav class="mc-gallery-links" aria-label="Streaming providers">
        <Show when={providerError()}><p class="mc-error" role="alert">{providerError()}</p></Show>
        <Show when={providers()} fallback={<Show when={!providerError()}><p class="mc-muted" role="status">Loading streaming sources…</p></Show>}>
          {(list) => <For each={list()} fallback={<Show when={!providerError()}><p class="mc-muted">No streaming sources available.</p></Show>}>{(provider) => {
            const href = streamingHref(provider.id);
            const current = window.location.pathname === "/streaming"
              && activeProvider === provider.id && activeStreamWorkspace === providerWorkspace();
            return <a href={href} aria-current={current ? "page" : undefined} onClick={(event) => {
              if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
              event.preventDefault();
              props.onClose();
              props.sdk.navigate(href);
            }}>
              <span class="mc-gallery-icon"><Icon name="clips" size={18} /></span>
              <span class="mc-gallery-text"><strong>Streaming · {provider.name}</strong></span>
              <Show when={current}><Icon name="check" size={15} /></Show>
            </a>;
          }}</For>}
        </Show>
      </nav>
      <Show when={error()}><p class="mc-error" role="alert">{error()}</p></Show>
      <Show when={galleries()} fallback={<p class="mc-muted">Loading galleries…</p>}>
        {(list) => <nav class="mc-gallery-links" aria-label="Media galleries">
          <For each={list().filter((gallery) => !scope() || gallery.workspace === scope())} fallback={<p class="mc-muted">No galleries found.</p>}>{(gallery) => {
            const current = gallery.path === props.path && gallery.workspace === props.sdk.client.workspace;
            const href = galleryHref(gallery);
            return <a href={href} aria-current={current ? "page" : undefined} onClick={(event) => {
              if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
              event.preventDefault();
              props.onClose();
              if (!current) props.sdk.navigate(href);
            }}>
              <span class="mc-gallery-icon"><Icon name={kindIcons[gallery.kind]} size={18} /></span>
              <span class="mc-gallery-text"><strong>{gallery.title}</strong><small>{gallery.workspaceName} · {gallery.path}{gallery.locked ? " · Locked" : ""}</small></span>
              <Show when={gallery.locked || current}><Icon name={current ? "check" : "lock"} size={15} /></Show>
            </a>;
          }}</For>
        </nav>}
      </Show>
    </Drawer>
  );
}
