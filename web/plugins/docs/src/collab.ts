// The connection to a document's room (stilla-collab).

import * as Y from "yjs";
import { WebsocketProvider } from "y-websocket";
import type { Sdk } from "@stilla/sdk";

const COLORS = ["#2f6fe4", "#d9480f", "#2b8a3e", "#ae3ec9", "#e8590c", "#1098ad", "#c2255c", "#5f3dc4"];

export interface Session {
  ydoc: Y.Doc;
  provider: WebsocketProvider;
  fileId: string;
  user: { id: string; name: string; color: string };
  destroy(): void;
}

let me: Promise<{ id: string; name: string; color: string }> | undefined;

function colorFor(s: string) {
  let h = 0;
  for (const c of s) h = (h * 31 + c.charCodeAt(0)) | 0;
  return COLORS[Math.abs(h) % COLORS.length]!;
}

/** Close code for an editor whose document has another history than the
 * room's (the file was reloaded while it was away): merging would duplicate
 * everything, so it must start over with a fresh document. */
export const STALE = 4409;

export async function connect(sdk: Sdk, path: string, onStale?: () => void): Promise<Session> {
  me ??= sdk.client.me().then(
    (u) => ({ id: u.id, name: u.display_name || u.email.split("@")[0]!, color: colorFor(u.email) }),
    () => ({ id: "", name: "Guest", color: COLORS[0]! }),
  );
  const [user, idRes] = await Promise.all([me, sdk.client.json<{ id: string }>(`/api/fs/id?path=${encodeURIComponent(path)}`)]);
  const ydoc = new Y.Doc();
  const scheme = location.protocol === "https:" ? "wss" : "ws";
  // A share link's guest connects through the link (doc 12).
  const provider = new WebsocketProvider(sdk.client.collabBase ?? `${scheme}://${location.host}/api/collab`, idRes.id, ydoc, {
    params: sdk.client.collabParams ?? { ws: sdk.client.workspace ?? "" },
  });
  provider.awareness.setLocalStateField("user", user);
  provider.on("connection-close", (ev: CloseEvent | null) => {
    if (ev?.code !== STALE) return;
    provider.shouldConnect = false;
    onStale?.();
  });
  return {
    ydoc,
    provider,
    fileId: idRes.id,
    user,
    destroy() {
      provider.destroy();
      ydoc.destroy();
    },
  };
}

/** Resolves once the first sync with the server has happened. */
export function synced(provider: WebsocketProvider): Promise<void> {
  return provider.synced ? Promise.resolve() : new Promise((r) => provider.once("sync", () => r()));
}
