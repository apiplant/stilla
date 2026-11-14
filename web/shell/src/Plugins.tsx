// Plugins (doc 03): what this Stilla is made of. Built-in plugins are part
// of the binary; installed ones are `.so` libraries in `<data_dir>/plugins`,
// added here from a `.tar.gz` (scripts/package-plugin.sh), turned on and off
// at once, and loaded at the next start. Instance administrators only.

import { For, Show, createSignal, onSettled } from "solid-js";
import { Button, ConfirmDialog, EmptyState, Icon, Spinner, toast } from "@stilla/ui";
import { useSession } from "./session";

interface Installed {
  id: string;
  name: string;
  version: string;
  description: string;
  enabled: boolean;
  loaded: boolean;
  error?: string;
  mounts: { id: string; name: string; description: string }[];
  metadata: string[];
  downloaders: string[];
  permissions: Record<string, unknown>;
}

interface Answer {
  builtin: { id: string; name: string; version: string }[];
  installed: Installed[];
  abi: number;
  dir: string;
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

export function PluginsPage() {
  const session = useSession();
  const [data, setData] = createSignal<Answer>();
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [removing, setRemoving] = createSignal<Installed>();
  let input: HTMLInputElement | undefined;

  const call = async (url: string, init?: RequestInit) => {
    const res = await session.client.fetch(url, init);
    if (!res.ok) {
      const body = await res.json().catch(() => undefined);
      throw new Error(body?.error ?? body?.message ?? `HTTP ${res.status}`);
    }
    return res.json();
  };
  const load = async () => {
    try {
      setData(await call("/api/admin/plugins"));
    } catch (e) {
      setError(message(e));
    }
  };
  onSettled(() => void load());

  const toggle = async (p: Installed) => {
    try {
      await call(`/api/admin/plugins/${p.id}/enable`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ on: !p.enabled }) });
      toast(`${p.name} ${p.enabled ? "turned off" : "turned on"}`);
      await load();
    } catch (e) {
      toast(message(e), { error: true });
    }
  };
  const install = async (file: File) => {
    setBusy(true);
    try {
      const r = await call("/api/admin/plugins/install", { method: "POST", headers: { "content-type": "application/gzip" }, body: file });
      toast(`${r.name} ${r.version} installed. Restart Stilla to load it.`);
      await load();
    } catch (e) {
      toast(`Not installed: ${message(e)}`, { error: true });
    } finally {
      setBusy(false);
      if (input) input.value = "";
    }
  };
  const uninstall = async (p: Installed) => {
    try {
      await call(`/api/admin/plugins/${p.id}/uninstall`, { method: "POST" });
      toast(`${p.name} removed`);
      await load();
    } catch (e) {
      toast(message(e), { error: true });
    }
  };

  return (
    <section class="folder plugins-page">
      <header class="toolbar">
        <h1 class="page-title">
          <Icon name="plug" /> Plugins
        </h1>
        <div class="toolbar-actions">
          <input ref={(e) => (input = e)} type="file" accept=".tar.gz,.tgz,application/gzip" hidden onChange={(e) => e.currentTarget.files?.[0] && void install(e.currentTarget.files[0])} />
          <Button icon="upload" disabled={busy() || !data()} onClick={() => input?.click()}>
            {busy() ? "Installing…" : "Install from file"}
          </Button>
        </div>
      </header>
      <Show when={!error()} fallback={<EmptyState icon="plug" title="Plugins">{error()}</EmptyState>}>
        <Show when={data()} fallback={<div class="center"><Spinner /></div>}>
          {(d) => (
            <div class="plugins-body">
              <p class="muted small">
                Installed plugins are native libraries that run inside Stilla with its permissions: install only plugins you trust. Pack one with{" "}
                <code>scripts/package-plugin.sh</code>; this server loads plugin ABI {d().abi} from <code>{d().dir}</code>.
              </p>
              <h2 class="plugins-h">Installed</h2>
              <For each={d().installed} fallback={<p class="muted">No plugins installed. The podcast mount example is in <code>examples/plugins</code>.</p>}>
                {(p) => (
                  <article class={["plugin-card", { off: !p.enabled }]}>
                    <div class="plugin-head">
                      <Icon name="plug" />
                      <b>{p.name}</b>
                      <span class="muted small">
                        {p.id} · {p.version}
                      </span>
                      <span class="grow" />
                      <label class="plugin-switch">
                        <input type="checkbox" checked={p.enabled} onChange={() => void toggle(p)} /> {p.enabled ? "On" : "Off"}
                      </label>
                      <Button variant="ghost" icon="trash" onClick={() => setRemoving(p)}>
                        Remove
                      </Button>
                    </div>
                    <Show when={p.description}>
                      <p class="small">{p.description}</p>
                    </Show>
                    <Show when={p.error}>
                      <p class="small plugin-error">{p.error}</p>
                    </Show>
                    <ul class="small muted plugin-adds">
                      <For each={p.mounts}>{(m) => <li>Mount: {m.name} — {m.description} (New → Mount)</li>}</For>
                      <For each={p.metadata}>{(m) => <li>Metadata provider: {m}</li>}</For>
                      <For each={p.downloaders}>{(m) => <li>Downloader: {m}</li>}</For>
                    </ul>
                    <Show when={Object.keys(p.permissions).length}>
                      <details class="small">
                        <summary>What it says it uses</summary>
                        <ul>
                          <For each={Object.entries(p.permissions)}>
                            {([k, v]) => (
                              <li>
                                <b>{k}</b>: {Array.isArray(v) ? v.join(", ") : String(v)}
                              </li>
                            )}
                          </For>
                        </ul>
                      </details>
                    </Show>
                  </article>
                )}
              </For>
              <h2 class="plugins-h">Built in</h2>
              <p class="small muted">{d().builtin.map((b) => b.name).join(" · ")}</p>
            </div>
          )}
        </Show>
      </Show>
      <Show when={removing()}>
        {(p) => (
          <ConfirmDialog
            title={`Remove ${p().name}?`}
            message="Its files are deleted. Mounts that use it stop working; it is gone after a restart."
            confirm="Remove"
            danger
            onConfirm={() => void uninstall(p())}
            onClose={() => setRemoving(undefined)}
          />
        )}
      </Show>
    </section>
  );
}
