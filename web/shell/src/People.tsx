// Members of a workspace and who may see what (doc 12). Admins add people
// by email with a role, change roles and remove them; anyone may leave.
// The access dialog sets path grants on one folder or file.

import { For, Show, createMemo, createSignal, onSettled } from "solid-js";
import { Button, ConfirmDialog, Dialog, EmptyState, Icon, Spinner, toast } from "@stilla/ui";
import { navigate } from "./router";
import { useSession } from "./session";

export interface Member {
  user_id: string;
  name: string;
  email: string;
  avatar_url?: string | null;
  role: string;
}

interface MembersAnswer {
  members: Member[];
  roles: string[];
  you: { user_id: string; admin: boolean };
}

const roleLabel = (role: string) => role.charAt(0).toUpperCase() + role.slice(1);

const ROLE_HELP: Record<string, string> = {
  admin: "Everything, including members and access",
  member: "Reads and changes files",
  viewer: "Reads files, changes nothing",
  guest: "Only what access settings open",
};

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

async function call<T>(session: ReturnType<typeof useSession>, url: string, init?: RequestInit): Promise<T> {
  const res = await session.client.fetch(url, init?.body ? { ...init, headers: { "content-type": "application/json", ...(init.headers ?? {}) } } : init);
  if (!res.ok) {
    const body = await res.json().catch(() => undefined);
    throw new Error(body?.error ?? body?.message ?? `HTTP ${res.status}`);
  }
  return res.json() as Promise<T>;
}

export function MembersPage(props: { embedded?: boolean } = {}) {
  const session = useSession();
  const [data, setData] = createSignal<MembersAnswer>();
  const [email, setEmail] = createSignal("");
  const [role, setRole] = createSignal("member");
  const [removing, setRemoving] = createSignal<Member>();
  const load = async () => {
    try {
      setData(await call<MembersAnswer>(session, "/api/workspace/members"));
    } catch (e) {
      toast(message(e), { error: true });
    }
  };
  onSettled(() => void load());

  const add = async (e: SubmitEvent) => {
    e.preventDefault();
    try {
      await call(session, "/api/workspace/members", { method: "POST", body: JSON.stringify({ email: email().trim(), role: role() }) });
      toast(`${email().trim()} added as ${role()}`);
      setEmail("");
      await load();
    } catch (err) {
      toast(message(err), { error: true });
    }
  };
  const setRoleOf = async (m: Member, r: string) => {
    try {
      await call(session, `/api/workspace/members/${m.user_id}`, { method: "PATCH", body: JSON.stringify({ role: r }) });
      toast(`${m.name} is now ${r}`);
    } catch (e) {
      toast(message(e), { error: true });
    }
    await load();
  };
  const remove = async (m: Member) => {
    try {
      await call(session, `/api/workspace/members/${m.user_id}`, { method: "DELETE" });
      if (m.user_id === data()?.you.user_id) {
        toast(`You left ${session.workspace()?.name ?? "the workspace"}`);
        await session.signedIn();
        navigate("/f/");
        return;
      }
      toast(`${m.name} removed`);
      await load();
    } catch (e) {
      toast(message(e), { error: true });
    }
  };

  return (
    <section class={["folder people-page", { "settings-embedded": props.embedded }]}>
      <Show when={!props.embedded}><header class="toolbar">
        <h1 class="page-title">
          <Icon name="users" /> Members of {session.workspace()?.name ?? "this workspace"}
        </h1>
      </header></Show>
      <Show when={data()} fallback={<div class="center"><Spinner /></div>}>
        {(d) => (
          <div class="people-body">
            <Show when={d().you.admin}>
              <form class="people-add" onSubmit={add}>
                <input class="ui-input" type="email" required placeholder="Email of someone with an account" value={email()} onInput={(e) => setEmail(e.currentTarget.value)} aria-label="Email" />
                <select class="ui-input" value={role()} onChange={(e) => setRole(e.currentTarget.value)} aria-label="Role">
                  <For each={d().roles}>{(r) => <option value={r}>{roleLabel(r)}</option>}</For>
                </select>
                <Button type="submit" variant="primary" icon="plus">
                  Add
                </Button>
              </form>
              <p class="muted small">{Object.entries(ROLE_HELP).map(([r, h]) => `${roleLabel(r)}: ${h}`).join(" · ")}. Folders can open or close further with Access… in their menu.</p>
            </Show>
            <Show when={d().members.length} fallback={<EmptyState icon="users" title="Nobody here yet" />}>
              <div class="table people-table">
                <For each={d().members}>
                  {(m) => (
                    <div class="row static people-member">
                      <span class="name">
                        <span class="avatar small">{m.name.slice(0, 1).toUpperCase()}</span>
                        <span class="ellipsis">
                          {m.name}
                          <span class="muted small"> {m.email}</span>
                          <Show when={m.user_id === d().you.user_id}>
                            <span class="muted small"> (you)</span>
                          </Show>
                        </span>
                      </span>
                      <span class="people-member-role">
                        <Show when={d().you.admin} fallback={<span class="muted">{roleLabel(m.role)}</span>}>
                          <select class="ui-input people-role" value={m.role} onChange={(e) => void setRoleOf(m, e.currentTarget.value)} aria-label={`Role of ${m.name}`}>
                            <For each={d().roles}>{(r) => <option value={r}>{roleLabel(r)}</option>}</For>
                          </select>
                        </Show>
                      </span>
                      <span class="row-actions visible people-member-actions">
                        <Show when={d().you.admin || m.user_id === d().you.user_id}>
                          <Button title={m.user_id === d().you.user_id ? "Leave workspace" : `Remove ${m.name}`} variant="ghost" icon={m.user_id === d().you.user_id ? "logout" : "x"} onClick={() => setRemoving(m)}>
                            <span class="people-remove-label">{m.user_id === d().you.user_id ? "Leave" : "Remove"}</span>
                          </Button>
                        </Show>
                      </span>
                    </div>
                  )}
                </For>
              </div>
            </Show>
          </div>
        )}
      </Show>
      <Show when={removing()}>
        {(m) => (
          <ConfirmDialog
            title={m().user_id === data()?.you.user_id ? "Leave this workspace?" : `Remove ${m().name}?`}
            message={m().user_id === data()?.you.user_id ? "You lose access to its files until an admin adds you again." : "They lose access to its files. Their files stay."}
            confirm={m().user_id === data()?.you.user_id ? "Leave" : "Remove"}
            danger
            onConfirm={() => void remove(m())}
            onClose={() => setRemoving(undefined)}
          />
        )}
      </Show>
    </section>
  );
}

interface Grant {
  id: string;
  path: string;
  subject: string;
  access: "none" | "read" | "write";
}

const ACCESS_LABEL = { none: "No access", read: "Can view", write: "Can edit" } as const;

/** Who may see and change one folder or file (workspace admins). */
export function AccessDialog(props: { path: string; name: string; onClose: () => void }) {
  const session = useSession();
  const [grants, setGrants] = createSignal<Grant[]>();
  const [members, setMembers] = createSignal<Member[]>([]);
  const [roles, setRoles] = createSignal<string[]>([]);
  const [subject, setSubject] = createSignal("everyone");
  const [level, setLevel] = createSignal<Grant["access"]>("read");
  const load = async () => {
    try {
      const [g, m] = await Promise.all([
        call<{ grants: Grant[] }>(session, `/api/access/grants?path=${encodeURIComponent(props.path)}`),
        call<MembersAnswer>(session, "/api/workspace/members"),
      ]);
      setGrants(g.grants);
      setMembers(m.members);
      setRoles(m.roles.filter((r) => r !== "admin"));
    } catch (e) {
      toast(message(e), { error: true });
      props.onClose();
    }
  };
  void load();
  const label = createMemo(() => (s: string) => {
    if (s === "everyone") return "Everyone in the workspace";
    if (s.startsWith("role:")) return `Every ${s.slice(5)}`;
    const m = members().find((x) => `user:${x.user_id}` === s);
    return m ? `${m.name} (${m.email})` : s;
  });
  const add = async () => {
    try {
      await call(session, "/api/access/grants", { method: "POST", body: JSON.stringify({ path: props.path, subject: subject(), access: level() }) });
      await load();
    } catch (e) {
      toast(message(e), { error: true });
    }
  };
  const remove = async (g: Grant) => {
    try {
      await call(session, `/api/access/grants/${g.id}`, { method: "DELETE" });
      await load();
    } catch (e) {
      toast(message(e), { error: true });
    }
  };
  return (
    <Dialog title={`Access to “${props.name}”`} wide onClose={props.onClose}>
      <p class="muted small">
        Members’ roles apply everywhere; these settings change it here and below. The most specific setting wins, a person’s over a role’s over everyone’s. Admins always have
        access.
      </p>
      <Show when={grants()} fallback={<Spinner />}>
        {(list) => (
          <ul class="access-list">
            <For each={list()} fallback={<li class="muted small">Nothing set here: everyone gets what their role gives.</li>}>
              {(g) => (
                <li>
                  <span class="grow">{label()(g.subject)}</span>
                  <span class={["access-level", g.access]}>{ACCESS_LABEL[g.access]}</span>
                  <Button variant="ghost" icon="x" title="Remove" onClick={() => void remove(g)} />
                </li>
              )}
            </For>
          </ul>
        )}
      </Show>
      <div class="access-add">
        <select class="ui-input" value={subject()} onChange={(e) => setSubject(e.currentTarget.value)} aria-label="Who">
          <option value="everyone">Everyone in the workspace</option>
          <For each={roles()}>{(r) => <option value={`role:${r}`}>Every {r}</option>}</For>
          <For each={members()}>{(m) => <option value={`user:${m.user_id}`}>{m.name} ({m.email})</option>}</For>
        </select>
        <select class="ui-input" value={level()} onChange={(e) => setLevel(e.currentTarget.value as Grant["access"])} aria-label="Access">
          <option value="write">Can edit</option>
          <option value="read">Can view</option>
          <option value="none">No access</option>
        </select>
        <Button variant="primary" onClick={() => void add()}>
          Set
        </Button>
      </div>
      <div class="ui-dialog-actions">
        <Button onClick={props.onClose}>Done</Button>
      </div>
    </Dialog>
  );
}
