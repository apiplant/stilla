import { For, Show, createSignal } from "solid-js";
import { galleryHref, mediaGalleries, type MediaGallery } from "@stilla/sdk";
import { Icon, type IconName } from "@stilla/ui";
import { filePath, location, navigate } from "./router";
import { useSession } from "./session";

const icons: Record<MediaGallery["kind"], IconName> = {
  movies: "video", tv: "video", music: "music", videos: "video", photos: "image", games: "gamepad", ebooks: "book",
};

interface StreamingProvider { id: string; name: string }

export function MediaNavigation(props: { onNavigate: () => void }) {
  const session = useSession();
  const [expanded, setExpanded] = createSignal(false);
  const [galleries, setGalleries] = createSignal<MediaGallery[]>();
  const [providers, setProviders] = createSignal<StreamingProvider[]>();
  const [error, setError] = createSignal("");
  const [providerError, setProviderError] = createSignal("");
  const streamingHref = (provider: StreamingProvider) => {
    const params = new URLSearchParams({ provider: provider.id, path: "/", ws: session.workspace()?.id ?? session.client.workspace ?? "" });
    return `/streaming?${params}`;
  };
  const toggle = async () => {
    if (expanded()) { setExpanded(false); return; }
    setExpanded(true);
    setGalleries(undefined);
    setError("");
    setProviders(undefined);
    setProviderError("");
    void session.client.json<{ providers: StreamingProvider[] }>("/p/media/streaming/providers")
      .then(({ providers }) => setProviders(providers))
      .catch((err) => {
        setProviderError(err instanceof Error ? err.message : String(err));
        setProviders([]);
      });
    try {
      const result = await mediaGalleries(session.client, session.orgs());
      setGalleries(result.galleries);
      if (result.partial) setError("Some workspaces could not be loaded.");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      setGalleries([]);
    }
  };
  return <div class="sidebar-media">
    <button type="button" class="nav-item sidebar-media-toggle" aria-expanded={expanded() ? "true" : "false"}
      aria-controls="sidebar-media-galleries" onClick={() => void toggle()}>
      <Icon name="video" /> Media <Icon name="chevronDown" size={13} />
    </button>
    <div id="sidebar-media-galleries" class="sidebar-media-list" hidden={!expanded()}>
      <ul aria-label="Streaming providers">
        <Show when={providerError()}><li><p role="alert">{providerError()}</p></li></Show>
        <Show when={providers()} fallback={<Show when={!providerError()}><li><p role="status">Loading streaming sources…</p></li></Show>}>
          {(list) => <For each={list()} fallback={<Show when={!providerError()}><li><p>No streaming sources available.</p></li></Show>}>{(provider) => {
            const href = streamingHref(provider);
            const current = () => location().pathname === "/streaming"
              && new URLSearchParams(location().search).get("provider") === provider.id;
            return <li><a href={href} aria-current={current() ? "page" : undefined} onClick={(event) => {
              if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
              event.preventDefault();
              props.onNavigate();
              navigate(href);
            }}><Icon name="video" size={15} /><span><strong>Streaming · {provider.name}</strong></span></a></li>;
          }}</For>}
        </Show>
      </ul>
      <Show when={error()}><p role="alert">{error()}</p></Show>
      <Show when={galleries()} fallback={<p role="status">Loading galleries…</p>}>
        {(list) => <ul aria-label="Media galleries">
          <For each={list()} fallback={<li><p>No galleries found.</p></li>}>{(gallery) => {
            const href = galleryHref(gallery);
            const active = () => session.workspace()?.id === gallery.workspace && filePath(location().pathname) === gallery.path;
            const detail = gallery.workspaceName + " · " + gallery.path;
            return <li>
              <a href={href} aria-current={active() ? "page" : undefined} title={detail} onClick={(event) => {
                if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
                event.preventDefault();
                props.onNavigate();
                navigate(href);
              }}>
                <Icon name={icons[gallery.kind] ?? "video"} size={15} />
                <span><strong>{gallery.title}</strong><small>{detail}</small></span>
                <Show when={gallery.locked}><Icon name="lock" size={13} /><span class="sidebar-media-locked">Locked</span></Show>
              </a>
            </li>;
          }}</For>
        </ul>}
      </Show>
    </div>
  </div>;
}
