// Accounts and quotas (M4.5), for instance administrators: whether anyone
// may sign up, the quota new people start with, and each person's quota and
// what they use (live files of the workspaces they own; history does not
// count). Also the storage meter in the sidebar, for everyone.

import { For, Show, createSignal, onCleanup, onSettled } from "solid-js";
import { Button, Icon, Spinner, toast } from "@stilla/ui";
import { useSession } from "./session";

interface Settings {
  signup_open: boolean;
  default_quota_bytes: number;
}
interface User {
  user_id: string;
  email: string;
  name: string;
  quota_bytes: number;
  own_quota: boolean;
  used_bytes: number;
  workspaces: number;
}

const GB = 1024 ** 3;
const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

export function bytes(n: number): string {
  const u = ["B", "KB", "MB", "GB", "TB"];
  let v = n;
  let i = 0;
  while (v >= 1024 && i < u.length - 1) {
    v /= 1024;
    i++;
  }
  return i === 0 ? `${n} B` : `${v.toFixed(v >= 10 ? 0 : 1)} ${u[i]}`;
}

/** GB as typed (blank or 0 = unlimited) → bytes. */
const fromGb = (s: string) => Math.max(0, Math.round((parseFloat(s.replace(",", ".")) || 0) * GB));
const toGb = (b: number) => (b ? String(+(b / GB).toFixed(2)) : "");

function Meter(p: { used: number; quota: number }) {
  const pct = () => (p.quota ? Math.min(100, (100 * p.used) / p.quota) : 0);
  return (
    <div class="quota-meter" title={p.quota ? `${Math.round(pct())}% used` : "Unlimited"}>
      <div class={["quota-bar", { full: pct() >= 90 }]} style={{ width: `${pct()}%` }} />
    </div>
  );
}

export function AccountsPage() {
  const session = useSession();
  const [settings, setSettings] = createSignal<Settings>();
  const [users, setUsers] = createSignal<User[]>([]);
  const [error, setError] = createSignal("");
  const call = async <T,>(url: string, body?: unknown): Promise<T> => {
    const res = await session.client.fetch(url, body === undefined ? undefined : { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
    const out = await res.json().catch(() => ({}));
    if (!res.ok) throw new Error(out?.error ?? out?.message ?? `HTTP ${res.status}`);
    return out as T;
  };
  const load = async () => {
    try {
      const r = await call<{ settings: Settings; users: User[] }>("/api/instance");
      setSettings(r.settings);
      setUsers(r.users);
    } catch (e) {
      setError(message(e));
    }
  };
  onSettled(() => void load());
  const save = async (body: Partial<Settings>, said: string) => {
    try {
      setSettings(await call<Settings>("/api/instance/settings", body));
      toast(said);
      await load();
    } catch (e) {
      toast(message(e), { error: true });
    }
  };
  const setQuota = async (u: User, q: number | null) => {
    try {
      await call(`/api/instance/users/${u.user_id}/quota`, { quota_bytes: q });
      toast(q === null ? `${u.name} is back on the default quota` : `${u.name} may now store ${q ? bytes(q) : "without limit"}`);
      await load();
    } catch (e) {
      toast(message(e), { error: true });
    }
  };

  return (
    <section class="folder accounts-page">
      <header class="toolbar">
        <h1 class="page-title">
          <Icon name="users" /> Accounts
        </h1>
      </header>
      <Show when={!error()} fallback={<p class="muted plugins-body">{error()}</p>}>
        <Show when={settings()} fallback={<div class="center"><Spinner /></div>}>
          {(s) => (
            <div class="plugins-body">
              <h2 class="plugins-h">Sign-up</h2>
              <article class="plugin-card">
                <div class="plugin-head">
                  <span>
                    <b>Anyone may create an account</b>
                    <br />
                    <span class="muted small">{s().signup_open ? "The sign-in page offers “Create one”, and first sign-ins with a provider make accounts." : "Closed: only people who already have an account get in."}</span>
                  </span>
                  <span class="grow" />
                  <label class="plugin-switch">
                    <input type="checkbox" checked={s().signup_open} onChange={(e) => void save({ signup_open: e.currentTarget.checked }, e.currentTarget.checked ? "Sign-up is open" : "Sign-up is closed")} />
                    {s().signup_open ? "Open" : "Closed"}
                  </label>
                </div>
              </article>
              <h2 class="plugins-h">Default quota</h2>
              <form
                class="plugin-card quota-form"
                onSubmit={(e) => {
                  e.preventDefault();
                  const q = fromGb(String(new FormData(e.currentTarget).get("q") ?? ""));
                  void save({ default_quota_bytes: q }, q ? `New people start with ${bytes(q)}` : "New people store without limit");
                }}
              >
                <span class="muted small">What everyone without a quota of their own may store, across the workspaces they own. History does not count; the trash does until it is emptied.</span>
                <span class="quota-input">
                  <input class="ui-input" name="q" inputmode="decimal" placeholder="Unlimited" value={toGb(s().default_quota_bytes)} aria-label="Default quota in GB" />
                  GB
                </span>
                <Button type="submit">Save</Button>
              </form>
              <h2 class="plugins-h">People · {users().length}</h2>
              <div class="quota-table">
                <For each={users()}>
                  {(u) => (
                    <div class="quota-row" data-user={u.email}>
                      <span class="avatar small">{u.name.slice(0, 1).toUpperCase()}</span>
                      <span class="quota-who">
                        <span class="ellipsis">{u.name}</span>
                        <span class="muted small ellipsis">{u.email}</span>
                      </span>
                      <span class="quota-use">
                        <span class="small">
                          {bytes(u.used_bytes)} of {u.quota_bytes ? bytes(u.quota_bytes) : "unlimited"}
                          <Show when={!u.own_quota}>
                            <span class="muted"> · default</span>
                          </Show>
                        </span>
                        <Meter used={u.used_bytes} quota={u.quota_bytes} />
                      </span>
                      <form
                        class="quota-input"
                        onSubmit={(e) => {
                          e.preventDefault();
                          void setQuota(u, fromGb(String(new FormData(e.currentTarget).get("q") ?? "")));
                        }}
                      >
                        <input class="ui-input" name="q" inputmode="decimal" placeholder="Unlimited" value={toGb(u.quota_bytes)} aria-label={`Quota of ${u.name} in GB`} />
                        GB
                        <Button type="submit" variant="ghost" title="Set this quota">
                          Set
                        </Button>
                        <Button variant="ghost" title="Double this person's quota" disabled={!u.quota_bytes} onClick={() => void setQuota(u, u.quota_bytes * 2)}>
                          ×2
                        </Button>
                        <Show when={u.own_quota}>
                          <Button variant="ghost" title="Back to the default quota" onClick={() => void setQuota(u, null)}>
                            Default
                          </Button>
                        </Show>
                      </form>
                    </div>
                  )}
                </For>
              </div>
            </div>
          )}
        </Show>
      </Show>
    </section>
  );
}

/** "1.2 GB of 10 GB" under the sidebar, when there is a quota. */
export function StorageMeter() {
  const session = useSession();
  const [s, setS] = createSignal<{ used_bytes: number; quota_bytes: number }>();
  const load = async () => {
    try {
      const res = await session.client.fetch("/api/me/storage");
      if (res.ok) setS(await res.json());
    } catch {
      // Only a hint.
    }
  };
  onSettled(() => void load());
  const t = setInterval(() => void load(), 60_000);
  onCleanup(() => clearInterval(t));
  return (
    <Show when={s()?.quota_bytes}>
      <div class="storage" title="What you store across the workspaces you own">
        <span class="small muted">
          {bytes(s()!.used_bytes)} of {bytes(s()!.quota_bytes)} used
        </span>
        <Meter used={s()!.used_bytes} quota={s()!.quota_bytes} />
      </div>
    </Show>
  );
}
