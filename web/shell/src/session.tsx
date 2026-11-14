// Who is signed in, and which workspace they are in.

import { createContext, createSignal, useContext } from "solid-js";
import type { JSX } from "@solidjs/web";
import { ApiError, Client, type Organization, type PluginInfo, type User } from "@stilla/sdk";

const WORKSPACE_KEY = "stilla.workspace";

export interface Session {
  client: Client;
  user: () => User | null | undefined; // undefined = still checking
  orgs: () => Organization[];
  workspace: () => Organization | undefined;
  admin: () => boolean;
  plugins: () => PluginInfo[];
  selectWorkspace: (id: string) => void;
  signedIn: () => Promise<void>;
  logout: () => Promise<void>;
}

export const SessionContext = createContext<Session>();

export function SessionProvider(props: { children: JSX.Element }) {
  const client = new Client();
  const [user, setUser] = createSignal<User | null | undefined>(undefined);
  const [orgs, setOrgs] = createSignal<Organization[]>([]);
  const [workspaceId, setWorkspaceId] = createSignal<string | undefined>(undefined);
  const [admin, setAdmin] = createSignal(false);
  const [plugins, setPlugins] = createSignal<PluginInfo[]>([]);

  const remembered = () => {
    try {
      return localStorage.getItem(WORKSPACE_KEY) ?? undefined;
    } catch {
      return undefined;
    }
  };

  const selectWorkspace = (id: string) => {
    client.workspace = id;
    setWorkspaceId(id);
    setAdmin(false);
    void client.json<{ admin: boolean }>("/api/access?path=/").then(
      (access) => { if (client.workspace === id) setAdmin(access.admin); },
      () => {},
    );
    try {
      localStorage.setItem(WORKSPACE_KEY, id);
    } catch {
      /* private mode */
    }
  };

  const load = async () => {
    try {
      const me = await client.me();
      const [list, ps] = await Promise.all([client.organizations(), client.plugins()]);
      setOrgs(list);
      setPlugins(ps.plugins);
      const pick = list.find((o) => o.id === remembered()) ?? list[0];
      if (pick) selectWorkspace(pick.id);
      setUser(me);
    } catch (e) {
      if (e instanceof ApiError && e.status === 401) setUser(null);
      else throw e;
    }
  };
  void load().catch(() => setUser(null));

  const session: Session = {
    client,
    user,
    orgs,
    workspace: () => orgs().find((o) => o.id === workspaceId()),
    plugins,
    admin,
    selectWorkspace,
    signedIn: load,
    logout: async () => {
      await client.logout();
      setUser(null);
      setOrgs([]);
    },
  };
  return <SessionContext value={session}>{props.children}</SessionContext>;
}

export const useSession = () => useContext(SessionContext);
