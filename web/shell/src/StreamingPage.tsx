import { Errored, Loading, createMemo, untrack } from "solid-js";
import { makeSdk } from "@stilla/sdk";
import { EmptyState, Spinner } from "@stilla/ui";
import { navigate } from "./router";
import { useSession } from "./session";
import { loadPlugin } from "./Viewer";

export function StreamingPage() {
  const session = useSession();
  const app = createMemo(async () => {
    const ui = session.plugins().find((plugin) => plugin.id === "media")?.ui;
    if (!ui) throw new Error("The Media plugin is unavailable.");
    const component = (await loadPlugin(ui)).workspaceApps?.["media.streaming"];
    if (!component) throw new Error("Streaming is unavailable on this server.");
    return { component };
  });
  const sdk = makeSdk(session.client, navigate);
  const render = () => {
    const { component } = app();
    return untrack(() => component({ sdk })) as never;
  };
  return <Errored fallback={(error) => <EmptyState icon="video" title="Streaming unavailable"><p>{String(error)}</p></EmptyState>}>
    <Loading fallback={<div class="center"><Spinner /></div>}>{render()}</Loading>
  </Errored>;
}
