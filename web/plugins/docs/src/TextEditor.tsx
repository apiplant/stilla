// Plain text (.txt), co-edited: CodeMirror 6 bound to a Y.Text.

import { Show, createSignal, onSettled } from "solid-js";
import { EditorState } from "@codemirror/state";
import { EditorView, keymap, lineNumbers, highlightActiveLine, drawSelection } from "@codemirror/view";
import { defaultKeymap, indentWithTab } from "@codemirror/commands";
import { yCollab, yUndoManagerKeymap } from "y-codemirror.next";
import * as Y from "yjs";
import type { AppProps } from "@stilla/sdk";
import { connect, synced, type Session } from "./collab";

export function TextEditor(props: AppProps) {
  const [status, setStatus] = createSignal("connecting");
  const [error, setError] = createSignal("");
  const [wrap, setWrap] = createSignal(true);
  let host: HTMLDivElement | undefined;
  let view: EditorView | undefined;
  let session: Session | undefined;

  onSettled(() => {
    let destroyed = false;
    void (async () => {
      try {
        session = await connect(props.sdk, props.path, (props as AppProps & { restart?: () => void }).restart);
        if (destroyed) return session.destroy();
        const { provider, ydoc } = session;
        provider.on("status", (e: { status: string }) => setStatus(e.status));
        await synced(provider);
        if (destroyed) return;
        const ytext = ydoc.getText("text");
        const undo = new Y.UndoManager(ytext);
        view = new EditorView({
          parent: host!,
          state: EditorState.create({
            doc: ytext.toString(),
            extensions: [
              lineNumbers(),
              highlightActiveLine(),
              drawSelection(),
              keymap.of([...yUndoManagerKeymap, ...defaultKeymap, indentWithTab]),
              EditorView.lineWrapping,
              yCollab(ytext, provider.awareness, { undoManager: undo }),
            ],
          }),
        });
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
      }
    })();
    return () => {
      destroyed = true;
      view?.destroy();
      session?.destroy();
    };
  });

  return (
    <div class={["text-app", { nowrap: !wrap() }]}>
      <div class="docs-toolbar">
        <button type="button" class={["tb", { on: wrap() }]} onClick={() => setWrap(!wrap())} title="Wrap long lines">
          ↩ Wrap
        </button>
        <div class="tb-right">
          <span class={["sync", status()]}>{status() === "connected" ? "Live" : "Connecting…"}</span>
        </div>
      </div>
      <Show when={!error()} fallback={<p class="docs-error">{error()}</p>}>
        <div class="text-host" ref={(e) => (host = e)} />
      </Show>
    </div>
  );
}
