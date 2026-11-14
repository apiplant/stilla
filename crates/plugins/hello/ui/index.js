// The hello plugin's UI: one app, for the `hello.viewer` handler.
//
// A `.hello` file is plain text: the first line is the greeting, the rest a
// note. The app shows it as a card, edits it in place, and saves with
// If-Match through the SDK, so every save is a version in the file's history.
//
// Plugin UIs are ES modules loaded by the shell. `solid-js` comes from the
// shell's import map, so this shares the shell's runtime (doc 03). No build
// step: plain DOM, kept current by Solid effects.
import { createSignal } from "solid-js";

const el = (tag, props = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
};

const STYLE = `
.hello { min-height: 100%; display: grid; place-items: center; padding: 48px 24px;
  background: radial-gradient(1200px 500px at 50% -10%, color-mix(in srgb, var(--accent) 14%, transparent), transparent); }
.hello-card { width: min(560px, 100%); padding: 40px; border: 1px solid var(--border); border-radius: 16px;
  background: var(--bg); box-shadow: var(--shadow); text-align: center; }
.hello-wave { font-size: 44px; display: inline-block; animation: hello-wave 1.6s ease-in-out 1; transform-origin: 70% 70%; }
@keyframes hello-wave { 0%,60%,100% { transform: rotate(0) } 10%,30% { transform: rotate(14deg) } 20% { transform: rotate(-8deg) } 40% { transform: rotate(-4deg) } 50% { transform: rotate(10deg) } }
.hello-title { margin: 12px 0 8px; font-size: 30px; font-weight: 650; letter-spacing: -0.01em; outline: none; border-radius: 6px; }
.hello-note { margin: 0 0 24px; color: var(--fg-muted); white-space: pre-wrap; outline: none; border-radius: 6px; min-height: 1.5em; }
.hello [contenteditable="true"] { box-shadow: 0 0 0 1px var(--border); padding: 4px 8px; }
.hello [contenteditable="true"]:focus { box-shadow: 0 0 0 2px var(--accent); }
.hello-meta { display: flex; justify-content: center; gap: 8px; flex-wrap: wrap; font-size: 12px; color: var(--fg-muted); }
.hello-chip { padding: 2px 10px; border-radius: 99px; background: var(--bg-hover); }
.hello-actions { display: flex; justify-content: center; gap: 8px; margin-top: 24px; }
`;

function Greeting(props) {
  const { sdk, path } = props;
  const [title, setTitle] = createSignal("");
  const [note, setNote] = createSignal("");
  const [etag, setEtag] = createSignal(props.meta.etag);
  const [editing, setEditing] = createSignal(false);
  const [status, setStatus] = createSignal("");
  const [server, setServer] = createSignal(null);

  const parse = (text) => {
    const [first = "", ...rest] = text.replace(/\r\n?/g, "\n").split("\n");
    setTitle(first.trim());
    // Paragraphs are separated by blank lines; single line breaks are wrapping.
    setNote(rest.join("\n").trim().split(/\n{2,}/).map((p) => p.replace(/\n/g, " ")).join("\n\n"));
  };

  sdk.fetch(sdk.client.rawUrl(path)).then(async (res) => {
    setEtag(res.headers.get("etag") ?? etag());
    parse(await res.text());
  });
  // The plugin's own route: who and where, answered by the server.
  sdk.fetch("/p/hello/greet").then((r) => r.json()).then(setServer, () => {});

  const titleEl = el("h1", { className: "hello-title" });
  const noteEl = el("p", { className: "hello-note" });
  const editBtn = el("button", { className: "ui-button" });
  const saveBtn = el("button", { className: "ui-button primary", textContent: "Save" });
  const statusEl = el("span", { className: "hello-chip" });
  const whoEl = el("span", { className: "hello-chip" });
  const wsEl = el("span", { className: "hello-chip" });

  sdk.effect(title, (t) => { if (!editing()) titleEl.textContent = t || "Hello!"; });
  sdk.effect(note, (n) => { if (!editing()) noteEl.textContent = n; });
  sdk.effect(editing, (on) => {
    titleEl.contentEditable = noteEl.contentEditable = on ? "true" : "false";
    editBtn.textContent = on ? "Cancel" : "Edit";
    saveBtn.style.display = on ? "" : "none";
    if (on) titleEl.focus();
    else { titleEl.textContent = title() || "Hello!"; noteEl.textContent = note(); }
  });
  sdk.effect(status, (s) => { statusEl.textContent = s; statusEl.hidden = !s; });
  sdk.effect(server, (s) => {
    whoEl.textContent = s ? `served by the hello plugin` : "";
    wsEl.textContent = s ? `workspace ${s.workspace}` : "";
    whoEl.hidden = wsEl.hidden = !s;
  });

  editBtn.onclick = () => setEditing(!editing());
  saveBtn.onclick = async () => {
    const t = titleEl.innerText.trim();
    const n = noteEl.innerText.trim();
    try {
      const meta = await sdk.file(path).write(`${t}\n\n${n}\n`, etag());
      setEtag(meta.etag);
      setTitle(t);
      setNote(n);
      setEditing(false);
      setStatus("Saved · new version");
    } catch (e) {
      setStatus(e.status === 412 ? "Changed elsewhere — reload" : `Not saved: ${e.message}`);
    }
  };
  titleEl.onkeydown = (e) => { if (e.key === "Enter") { e.preventDefault(); noteEl.focus(); } };

  return el(
    "div",
    { className: "hello" },
    el("style", { textContent: STYLE }),
    el(
      "div",
      { className: "hello-card" },
      el("span", { className: "hello-wave", textContent: "👋" }),
      titleEl,
      noteEl,
      el("div", { className: "hello-meta" }, whoEl, wsEl, statusEl),
      el("div", { className: "hello-actions" }, editBtn, saveBtn),
    ),
  );
}

export default {
  id: "hello",
  apps: { "hello.viewer": Greeting },
};
