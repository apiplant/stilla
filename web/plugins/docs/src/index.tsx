// The docs plugin's UI (doc 07). Loaded by the shell from
// /plugins/docs/ui/index.js; Solid and the SDK come from the shell.

import { For, createSignal, type Component } from "solid-js";
import type { AppProps, UiPlugin } from "@stilla/sdk";
import { DocEditor } from "./DocEditor";
import { TextEditor } from "./TextEditor";
import css from "./style.css?inline";
import katex from "katex/dist/katex.min.css?inline";

// One stylesheet per page, however many editors are opened.
if (!document.getElementById("stilla-docs-css")) {
  const style = document.createElement("style");
  style.id = "stilla-docs-css";
  style.textContent = katex + "\n" + css;
  document.head.append(style);
}

// An editor told by the server that its document is from another history
// starts over: a fresh mount, a fresh Yjs document.
function restartable(App: Component<AppProps & { restart?: () => void }>): Component<AppProps> {
  return (props) => {
    const [generation, setGeneration] = createSignal(0);
    const restart = () => setGeneration((g) => g + 1);
    return <For each={[generation()]}>{() => <App {...props} restart={restart} />}</For>;
  };
}

const plugin: UiPlugin = {
  id: "docs",
  apps: {
    "docs.editor": restartable(DocEditor),
    "docs.text": restartable(TextEditor),
  },
};

export default plugin;
