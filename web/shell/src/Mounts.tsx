// The workspace's mounts (doc 02): folders whose contents come from a
// plugin. Admins add them here (the table in `.stilla/mounts.toml`); the
// `.mount` files anyone can drop into a folder are listed too.

import { For, Show, createSignal, onSettled } from "solid-js";
import { Button, EmptyState, Icon, Spinner, toast } from "@stilla/ui";
import { fileHref, navigate } from "./router";
import { useSession } from "./session";

interface Provider {
  id: string;
  name: string;
  description: string;
  example: string;
}
interface TableMount {
  path: string;
  provider: string;
  config: Record<string, unknown>;
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

export function MountsPage(props: { embedded?: boolean } = {}) {
  const session = useSession();
  const [data, setData] = createSignal<{ mounts: TableMount[]; files: string[] }>();
  const [providers, setProviders] = createSignal<Provider[]>([]);
  const [error, setError] = createSignal("");
  const [path, setPath] = createSignal("/");
  const [provider, setProvider] = createSignal("");
  const [settings, setSettings] = createSignal("");
  const call = async (url: string, init?: RequestInit) => {
    const res = await session.client.fetch(url, init);
    const body = await res.json().catch(() => ({}));
    if (!res.ok) throw new Error(body.error ?? `HTTP ${res.status}`);
    return body;
  };
  const load = async () => {
    try {
      const [m, p] = await Promise.all([call("/api/mounts"), call("/api/mounts/providers")]);
      setData(m);
      setProviders(p.providers);
      if (!provider() && p.providers[0]) pick(p.providers[0].id, p.providers);
    } catch (e) {
      setError(message(e));
    }
  };
  const pick = (id: string, list = providers()) => {
    setProvider(id);
    const p = list.find((x) => x.id === id);
    setSettings(p?.example ?? "");
    if (path() === "/" && p) setPath(`/${p.name.split(" ")[0]}`);
  };
  onSettled(() => void load());

  const add = async (e: SubmitEvent) => {
    e.preventDefault();
    try {
      await call("/api/mounts", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ path: path(), provider: provider(), settings: settings() }) });
      toast(`${path()} mounted`, { action: { label: "Open", run: () => navigate(fileHref(path())) } });
      setPath("/");
      await load();
    } catch (err) {
      toast(message(err), { error: true });
    }
  };
  const remove = async (m: TableMount) => {
    try {
      await call(`/api/mounts?path=${encodeURIComponent(m.path)}`, { method: "DELETE" });
      toast(`${m.path} unmounted`);
      await load();
    } catch (e) {
      toast(message(e), { error: true });
    }
  };

  return (
    <section class={["folder people-page", { "settings-embedded": props.embedded }]}>
      <Show when={!props.embedded}><header class="toolbar">
        <h1 class="page-title">
          <Icon name="cloud" /> Mounts
        </h1>
      </header></Show>
      <Show when={!error()} fallback={<EmptyState icon="cloud" title="Mounts">{error()}</EmptyState>}>
        <Show when={data()} fallback={<div class="center"><Spinner /></div>}>
          {(d) => (
            <div class="people-body">
              <p class="muted small">Folders whose contents come from a plugin: podcast feeds and other external files They are read-only and not searched.</p>
              <Show when={providers().length} fallback={<p class="muted">No mount providers: an instance admin installs them under Plugins.</p>}>
                <form class="mount-add" onSubmit={add}>
                  <input class="ui-input" required value={path()} onInput={(e) => setPath(e.currentTarget.value)} aria-label="Folder" placeholder="/Media/Podcasts" />
                  <select class="ui-input" value={provider()} onChange={(e) => pick(e.currentTarget.value)} aria-label="Provider">
                    <For each={providers()}>{(p) => <option value={p.id}>{p.name}</option>}</For>
                  </select>
                  <textarea class="ui-input mount-settings" rows="4" value={settings()} onInput={(e) => setSettings(e.currentTarget.value)} aria-label="Settings" spellcheck={false} />
                  <Button type="submit" variant="primary" icon="plus">
                    Mount
                  </Button>
                </form>
              </Show>
              <h2 class="plugins-h">In this workspace</h2>
              <div class="table">
                <For each={d().mounts}>
                  {(m) => (
                    <div class="row static">
                      <span class="name">
                        <Icon name="cloud" />
                        <a class="ellipsis" href={fileHref(m.path)} onClick={(e) => (e.preventDefault(), navigate(fileHref(m.path)))}>
                          {m.path}
                        </a>
                      </span>
                      <span class="muted small">{providers().find((p) => p.id === m.provider)?.name ?? `${m.provider} (not installed)`}</span>
                      <span class="row-actions visible">
                        <Button variant="ghost" icon="x" onClick={() => void remove(m)}>
                          Unmount
                        </Button>
                      </span>
                    </div>
                  )}
                </For>
                <For each={d().files}>
                  {(f) => (
                    <div class="row static">
                      <span class="name">
                        <Icon name="file" />
                        <a class="ellipsis" href={fileHref(f)} onClick={(e) => (e.preventDefault(), navigate(fileHref(f)))}>
                          {f}
                        </a>
                      </span>
                      <span class="muted small">mount file</span>
                      <span />
                    </div>
                  )}
                </For>
              </div>
              <Show when={!d().mounts.length && !d().files.length}>
                <p class="muted small">No mounts yet. You can also drop a <code>Name.mount</code> file into any folder (New → Mount).</p>
              </Show>
            </div>
          )}
        </Show>
      </Show>
    </section>
  );
}
