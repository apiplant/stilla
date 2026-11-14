// The command palette (⌘K / Ctrl+K, doc 04): search the workspace, jump to
// recent files, run commands. Keyboard first: ↑ ↓ Enter Esc.

import { For, Show, createSignal, onSettled } from "solid-js";
import { Portal } from "@solidjs/web";
import type { FileMeta, SearchHit } from "@stilla/sdk";
import { Icon, type IconName } from "@stilla/ui";
import { iconFor } from "./files/icons";
import { parentOf } from "./format";
import { fileHref, navigate } from "./router";
import { useSession } from "./session";

interface Item {
  key: string;
  icon: IconName;
  title: string;
  detail?: string;
  /** Trusted HTML from the server (escaped text with <b>). */
  snippetHtml?: string;
  run: () => void;
}

export function Palette(props: { onClose: () => void }) {
  const session = useSession();
  const [query, setQuery] = createSignal("");
  const [items, setItems] = createSignal<Item[]>([]);
  const [active, setActive] = createSignal(0);
  const [recent, setRecent] = createSignal<FileMeta[]>([]);
  let input: HTMLInputElement | undefined;
  let abort: AbortController | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const go = (path: string) => {
    props.onClose();
    navigate(fileHref(path));
  };
  const commands = (): Item[] => [
    { key: "c:home", icon: "home", title: "Go to Home", run: () => go("/") },
    { key: "c:recent", icon: "clock", title: "Recent files", run: () => (props.onClose(), navigate("/recent")) },
    { key: "c:starred", icon: "star", title: "Starred", run: () => (props.onClose(), navigate("/starred")) },
    { key: "c:trash", icon: "trash", title: "Trash", run: () => (props.onClose(), navigate("/trash")) },
    { key: "c:admin", icon: "settings", title: "Admin dashboard", run: () => (window.location.href = "/admin/") },
  ];
  const fromFile = (f: { path: string; name: string; kind: FileMeta["kind"]; mime: string }, detail?: string, snippetHtml?: string): Item => ({
    key: "f:" + f.path,
    icon: iconFor(f),
    title: f.name || "Home",
    detail: detail ?? (parentOf(f.path) === "/" ? "Home" : parentOf(f.path).slice(1)),
    snippetHtml,
    run: () => go(f.path),
  });

  const idle = () => {
    const q = query().trim().toLowerCase();
    const cmds = commands().filter((c) => !q || c.title.toLowerCase().includes(q));
    setItems([...recent().slice(0, 8).map((f) => fromFile(f)), ...cmds]);
    setActive(0);
  };

  const run = (q: string) => {
    abort?.abort();
    clearTimeout(timer);
    if (!q.trim()) return idle();
    timer = setTimeout(async () => {
      abort = new AbortController();
      try {
        const { hits } = await session.client.search(q, 20, abort.signal);
        const cmds = commands().filter((c) => c.title.toLowerCase().includes(q.trim().toLowerCase()));
        setItems([...hits.map((h: SearchHit) => fromFile(h, undefined, h.snippet || undefined)), ...cmds]);
        setActive(0);
      } catch {
        /* aborted or failed: keep what is shown */
      }
    }, 120);
  };

  onSettled(() => {
    input?.focus();
    void session.client.recent().then((r) => {
      setRecent(r.entries);
      if (!query()) idle();
    });
    idle();
  });

  const onKey = (e: KeyboardEvent) => {
    const n = items().length;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((a) => (n ? (a + 1) % n : 0));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((a) => (n ? (a - 1 + n) % n : 0));
    } else if (e.key === "Enter") {
      e.preventDefault();
      items()[active()]?.run();
    } else if (e.key === "Escape") {
      props.onClose();
    }
  };

  return (
    <Portal mount={document.body}>
      <div class="ui-backdrop palette-backdrop" onMouseDown={(e) => e.target === e.currentTarget && props.onClose()}>
        <div class="palette" role="dialog" aria-label="Search and commands">
          <div class="palette-input">
            <Icon name="search" />
            <input
              ref={(e) => (input = e)}
              placeholder="Search files and contents, or type a command…  (type:pdf  in:/Work)"
              value={query()}
              onInput={(e) => {
                setQuery(e.currentTarget.value);
                run(e.currentTarget.value);
              }}
              onKeyDown={onKey}
            />
            <kbd>esc</kbd>
          </div>
          <div class="palette-list" role="listbox">
            <Show when={items().length} fallback={<p class="muted pad">Nothing found.</p>}>
              <For each={items()}>
                {(item, i) => (
                  <div
                    class={["palette-item", { active: active() === i() }]}
                    role="option"
                    aria-selected={active() === i() ? "true" : "false"}
                    onMouseMove={() => setActive(i())}
                    onClick={() => item.run()}
                  >
                    <Icon name={item.icon} />
                    <div class="palette-text">
                      <div class="palette-title">
                        <span class="ellipsis">{item.title}</span>
                        <Show when={item.detail}>
                          <span class="muted small ellipsis">{item.detail}</span>
                        </Show>
                      </div>
                      <Show when={item.snippetHtml}>
                        <div class="palette-snippet muted small" innerHTML={item.snippetHtml} />
                      </Show>
                    </div>
                  </div>
                )}
              </For>
            </Show>
          </div>
          <div class="palette-foot muted small">
            <span>↑↓ to move · ↵ to open</span>
            <Show when={query().trim()}>
              <a
                href="#"
                onClick={(e) => {
                  e.preventDefault();
                  props.onClose();
                  navigate(`/search?q=${encodeURIComponent(query())}`);
                }}
              >
                All results for “{query()}”
              </a>
            </Show>
          </div>
        </div>
      </div>
    </Portal>
  );
}
