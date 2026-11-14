import { For, Match, Show, Switch, createSignal, onSettled } from "solid-js";
import { Button, Icon, Spinner } from "@stilla/ui";
import { MembersPage } from "./People";
import { MountsPage } from "./Mounts";
import { location, navigate } from "./router";
import { useSession } from "./session";

import { FilesAppearance } from "./FilesAppearance";

type Key = { id: string; label: string; fingerprint: string; created_at: string };
type Transport = { host: string | null; port: number; fingerprint: string } | null;
type Data = { keys: Key[]; transport: Transport };
type Tab = "workspace" | "members" | "mounts" | "git" | "appearance";

const message = (err: unknown) => err instanceof Error ? err.message : String(err);

export function SettingsPage() {
  const session = useSession();
  const [data, setData] = createSignal<Data>();
  const [slug, setSlug] = createSignal("");
  const [name, setName] = createSignal("");
  const [key, setKey] = createSignal("");
  const [isAdmin, setIsAdmin] = createSignal(false);
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [removing, setRemoving] = createSignal<string>();
  const workspace = () => session.workspace();
  const tab = (): Tab => {
    const oldPath = location().pathname;
    const fromPath = oldPath === "/members" ? "members" : oldPath === "/mounts" ? "mounts" : undefined;
    const value = fromPath ?? new URLSearchParams(location().search).get("tab");
    return value === "members" || value === "mounts" || value === "git" || value === "appearance" ? value : "workspace";
  };
  const chooseTab = (value: Tab) => navigate(value === "workspace" ? "/settings" : `/settings?tab=${value}`);

  onSettled(() => {
    setSlug(workspace()?.slug ?? "");
    void session.client.json<Data>("/api/settings/git-ssh").then(setData, (err) => setError(message(err)));
    void session.client.fetch("/api/access?path=/").then((res) => res.ok ? res.json() : {}).then((result: { admin?: boolean }) => setIsAdmin(!!result.admin)).catch(() => {});
  });

  const tabs: { id: Tab; label: string; icon: "settings" | "users" | "cloud" | "git" }[] = [
    { id: "appearance", label: "Appearance", icon: "settings" },
    { id: "workspace", label: "Workspace", icon: "settings" },
    { id: "members", label: "Members", icon: "users" },
    ...(isAdmin() ? [{ id: "mounts" as const, label: "Mounts", icon: "cloud" as const }] : []),
    { id: "git", label: "Git & SSH", icon: "git" },
  ];

  return <>
    <header class="toolbar"><h1 class="page-title"><Icon name="settings" /> Settings</h1></header>
    <nav class="settings-tabs" aria-label="Settings sections">
      <For each={tabs}>{(item) => <a href={item.id === "workspace" ? "/settings" : `/settings?tab=${item.id}`} aria-current={tab() === item.id ? "page" : undefined} onClick={(event) => { event.preventDefault(); chooseTab(item.id); }}>
        <Icon name={item.icon} /> {item.label}
      </a>}</For>
    </nav>
    <Switch>
      <Match when={tab() === "appearance"}><FilesAppearance /></Match>
      <Match when={tab() === "members"}><MembersPage embedded /></Match>
      <Match when={tab() === "mounts"}><MountsPage embedded /></Match>
      <Match when={tab() === "git"}><GitSettings data={data} error={error} name={name} setName={setName} keyValue={key} setKey={setKey} busy={busy} setBusy={setBusy} removing={removing} setRemoving={setRemoving} setData={setData} setError={setError} /></Match>
      <Match when={true}><WorkspaceSettings slug={slug} setSlug={setSlug} isAdmin={isAdmin} busy={busy} setBusy={setBusy} error={error} setError={setError} transport={() => data()?.transport} /></Match>
    </Switch>
  </>;
}

function WorkspaceSettings(props: {
  slug: () => string; setSlug: (value: string) => void; isAdmin: () => boolean; busy: () => boolean; setBusy: (value: boolean) => void;
  error: () => string; setError: (value: string) => void; transport: () => Transport | undefined;
}) {
  const session = useSession();
  const workspace = () => session.workspace();
  const host = () => props.transport()?.host || window.location.hostname;
  const exampleRemote = () => {
    const hostname = host().includes(":") && !host().startsWith("[") ? `[${host()}]` : host();
    return `ssh://${workspace()?.slug || "workspace-slug"}@${hostname}:${props.transport()?.port ?? 2222}/Projects/website.git`;
  };
  const save = async (event: SubmitEvent) => {
    event.preventDefault();
    props.setError("");
    props.setBusy(true);
    try {
      const normalized = props.slug().trim().toLowerCase();
      if (!/^[a-z0-9][a-z0-9-]{0,62}$/.test(normalized)) throw new Error("Use 1–63 lower-case letters, numbers, or dashes; start with a letter or number.");
      await session.client.json(`/api/platform/organization/${workspace()!.id}`, {
        method: "PATCH", headers: { "content-type": "application/json" }, body: JSON.stringify({ slug: normalized }),
      });
      props.setSlug(normalized);
      await session.signedIn();
    } catch (err) {
      props.setError(message(err));
    } finally {
      props.setBusy(false);
    }
  };
  return <section class="people-body personal-settings" aria-labelledby="workspace-settings-heading">
    <div class="settings-intro"><span class="settings-intro-icon"><Icon name="home" size={21} /></span><div>
      <div class="settings-eyebrow">Workspace settings</div><h2 id="workspace-settings-heading">{workspace()?.name ?? "Workspace"}</h2>
      <p>Manage its public identity and the address Git clients use to connect.</p>
    </div></div>
    <Show when={!workspace()}><p class="muted">Select or create a workspace to edit its settings.</p></Show>
    <Show when={workspace()}>
      <form class="ssh-key-form workspace-slug-form" onSubmit={save}>
        <div class="ssh-panel-heading"><div><h3>Workspace slug</h3><p>Used as the Git SSH username and in repository URLs.</p></div></div>
        <label>Slug<input class="ui-input" value={props.slug()} onInput={(event) => props.setSlug(event.currentTarget.value)} disabled={!props.isAdmin()} maxlength={63} pattern="[a-z0-9][a-z0-9-]{0,62}" required /></label>
        <Show when={props.isAdmin()}><div class="ssh-key-actions"><Button type="submit" variant="primary" disabled={props.busy() || props.slug() === workspace()?.slug}>Save slug</Button></div></Show>
        <Show when={!props.isAdmin()}><p class="muted small">Ask a workspace admin to change this slug.</p></Show>
      </form>
      <section class="git-endpoint-card">
        <div><span class="settings-eyebrow">SSH clone URL</span><h3>Clean, shareable repository addresses</h3>
          <p>Stilla serves Git SSH directly from its own process. It does not configure or use the machine’s OpenSSH service.</p></div>
        <pre>{exampleRemote()}</pre>
        <p class="muted small">Expose TCP port {props.transport()?.port ?? 2222} on this server, or set <code>git_ssh_host</code> in stilla.toml when it sits behind a proxy.</p>
      </section>
    </Show>
    <Show when={props.error()}><p class="settings-error" role="alert">{props.error()}</p></Show>
  </section>;
}

function GitSettings(props: {
  data: () => Data | undefined; error: () => string; name: () => string; setName: (value: string) => void; keyValue: () => string; setKey: (value: string) => void;
  busy: () => boolean; setBusy: (value: boolean) => void; removing: () => string | undefined; setRemoving: (value: string | undefined) => void;
  setData: (value: (previous: Data | undefined) => Data | undefined) => void; setError: (value: string) => void;
}) {
  const session = useSession();
  const endpoint = "/api/settings/git-ssh";
  const upload = async (event: Event & { currentTarget: HTMLInputElement }) => {
    const file = event.currentTarget.files?.[0];
    event.currentTarget.value = "";
    if (!file) return;
    props.setError("");
    try {
      if (file.size > 8192) throw new Error("Choose an OpenSSH public key file under 8 KiB.");
      const content = (await file.text()).trim();
      if (!/^(ssh-ed25519|ssh-rsa|ecdsa-sha2-nistp(?:256|384|521)) [A-Za-z0-9+/=]+(?: [^\r\n]*)?$/.test(content)) throw new Error("Choose an OpenSSH public key file ending in .pub.");
      props.setKey(content);
      if (!props.name()) props.setName(file.name.replace(/\.pub$/i, ""));
    } catch (err) { props.setError(message(err)); }
  };
  const add = async (event: SubmitEvent) => {
    event.preventDefault(); props.setError(""); props.setBusy(true);
    try {
      const saved = await session.client.post<Key>(endpoint, { label: props.name().trim(), key: props.keyValue().trim() });
      props.setData((previous) => previous && ({ ...previous, keys: [saved, ...previous.keys] }));
      props.setName(""); props.setKey("");
    } catch (err) { props.setError(message(err)); } finally { props.setBusy(false); }
  };
  const remove = async (item: Key) => {
    props.setError(""); props.setBusy(true);
    try {
      await session.client.json(endpoint + "/" + item.id, { method: "DELETE" });
      props.setData((previous) => previous && ({ ...previous, keys: previous.keys.filter((key) => key.id !== item.id) }));
      props.setRemoving(undefined);
    } catch (err) { props.setError(message(err)); } finally { props.setBusy(false); }
  };
  return <section class="people-body personal-settings" aria-labelledby="git-ssh-heading">
    <div class="settings-intro"><span class="settings-intro-icon"><Icon name="git" size={21} /></span><div>
      <div class="settings-eyebrow">Developer settings</div><h2 id="git-ssh-heading">Git SSH keys</h2>
      <p>Authenticate from your terminal to clone, fetch, and push repositories you can access.</p>
    </div><Show when={props.data()}>{(details) => <span class={"settings-status " + (details().transport ? "enabled" : "disabled")}><span /> {details().transport ? "SSH available" : "SSH unavailable"}</span>}</Show></div>
    <Show when={props.error()}><p class="settings-error" role="alert">{props.error()}</p></Show>
    <Show when={props.data()} fallback={<Show when={!props.error()}><Spinner /></Show>}>
      {(details) => <>
        <Show when={!details().transport}><p class="ssh-key-unavailable"><Icon name="info" /> SSH transport is disabled on this server. An administrator can enable it.</p></Show>
        <form class="ssh-key-form" onSubmit={add}>
          <div class="ssh-panel-heading"><div><h3>Add a public key</h3><p>Paste a key or upload an OpenSSH <code>.pub</code> file.</p></div></div>
          <label>Key name<input class="ui-input" value={props.name()} onInput={(event) => props.setName(event.currentTarget.value)} placeholder="Work laptop" required maxlength={100} /></label>
          <label>Public key<textarea class="ui-input" rows={3} placeholder="ssh-ed25519 …" value={props.keyValue()} onInput={(event) => props.setKey(event.currentTarget.value)} required maxlength={8192} /></label>
          <div class="ssh-key-actions"><label class="ssh-key-upload"><Icon name="upload" /> Upload .pub file<input aria-label="Upload public key file" type="file" accept=".pub,text/plain" onChange={(event) => void upload(event)} /></label>
            <Button type="submit" icon="plus" variant="primary" disabled={props.busy() || !props.name().trim() || !props.keyValue().trim()}>Add key</Button></div>
        </form>
        <div class="ssh-list-heading"><div><h3>Your keys</h3><p class="muted">Keys are private to your account and can be revoked at any time.</p></div><span>{details().keys.length}</span></div>
        <ul class="ssh-key-list"><For each={details().keys} fallback={<li class="ssh-key-empty"><Icon name="git" /><div><strong>No SSH keys yet</strong><span class="muted">Add a public key above to connect a Git client.</span></div></li>}>{(item) => <li>
          <span class="ssh-key-mark"><Icon name="git" /></span><div class="ssh-key-details"><strong>{item.label}</strong><code>{item.fingerprint}</code><small>Added {new Date(item.created_at).toLocaleDateString()}</small></div>
          <Show when={props.removing() === item.id} fallback={<Button disabled={props.busy()} onClick={() => props.setRemoving(item.id)} title={`Remove ${item.label}`}>Remove</Button>}>
            <div class="ssh-key-actions"><Button disabled={props.busy()} onClick={() => props.setRemoving(undefined)}>Cancel</Button><Button disabled={props.busy()} variant="danger" onClick={() => void remove(item)}>Revoke key</Button></div>
          </Show>
        </li>}</For></ul>
      </>}
    </Show>
  </section>;
}
