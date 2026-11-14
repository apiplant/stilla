// A todo list (doc 08): a fast keyboard list. Enter adds a task below,
// Tab / Shift+Tab nest, Ctrl+Enter ticks, Alt+↑/↓ reorder, Backspace on an
// empty task removes it; quick add understands "buy milk tomorrow #shop".

import { For, Show, createMemo, createSignal } from "solid-js";
import type { AppProps } from "@stilla/sdk";
import { dueClass, formatDue, hue, live, openRef, today } from "../../shared/live";

interface Task {
  id: string;
  depth: number;
  done: boolean;
  title: string;
  due: string | null;
  priority: string | null;
  tags: string[];
  assignees: string[];
  raw: string;
}
type Item = { kind: "section"; name: string } | ({ kind: "task" } & Task) | { kind: "note"; text: string };
interface List {
  title: string;
  items: Item[];
}
type Filter = "all" | "today" | "upcoming" | "done" | "agenda";

const focusTask = (id: string, atEnd = true) =>
  requestAnimationFrame(() => {
    const el = document.querySelector<HTMLInputElement>(`.td-text[data-id="${id}"]`);
    if (!el) return;
    el.focus();
    if (atEnd) el.setSelectionRange(el.value.length, el.value.length);
  });

export function TodoApp(props: AppProps) {
  const list = live<List>(props.sdk, "todo", "list", () => props.path);
  const [filter, setFilter] = createSignal<Filter>("all");
  const [error, setError] = createSignal("");
  const [section, setSection] = createSignal<string>("");
  const [dragging, setDragging] = createSignal<string>();
  const [over, setOver] = createSignal<string>();
  const [agenda, setAgenda] = createSignal<{ path: string; list: string; task: Task; editable: boolean }[]>();
  const [mineOnly, setMineOnly] = createSignal(false);
  const [me, setMe] = createSignal("");
  void props.sdk.client
    .me()
    .then((u) => setMe(u.email.split("@")[0] ?? ""))
    .catch(() => {});

  const run = async (ops: unknown | unknown[]) => {
    try {
      return (await list.op(ops)) as { task?: string | null }[];
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setTimeout(() => setError(""), 4000);
      return [];
    }
  };

  const tasks = createMemo(() => (list.data()?.items ?? []).filter((i): i is { kind: "task" } & Task => i.kind === "task"));
  const sections = createMemo(() => (list.data()?.items ?? []).filter((i) => i.kind === "section").map((i) => (i as { name: string }).name));

  const shown = (t: Task) => {
    const f = filter();
    if (f === "done") return t.done;
    if (f === "today") return !t.done && !!t.due && t.due <= today();
    if (f === "upcoming") return !t.done && !!t.due && t.due > today();
    return true;
  };
  /** Flat filters (today/upcoming/done) list tasks by date, not by section. */
  const flat = () => filter() !== "all";

  const counts = createMemo(() => {
    const t = tasks();
    return {
      open: t.filter((x) => !x.done).length,
      done: t.filter((x) => x.done).length,
      today: t.filter((x) => !x.done && x.due && x.due <= today()).length,
    };
  });

  const loadAgenda = async () => {
    const res = await props.sdk.fetch("/p/todo/agenda");
    if (res.ok) setAgenda((await res.json()).tasks);
  };

  const quickAdd = async (text: string) => {
    const out = await run({ op: "add", text, section: section() || (sections()[0] ?? null) });
    void out;
  };

  const onKey = async (e: KeyboardEvent, t: Task, input: HTMLInputElement) => {
    const visible = tasks();
    const i = visible.findIndex((x) => x.id === t.id);
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      await commit(t, input.value);
      void run({ op: "toggle", id: t.id, done: !t.done });
      return;
    }
    if (e.key === "Enter") {
      e.preventDefault();
      await commit(t, input.value);
      const out = await run({ op: "add", text: "", after: t.id });
      const id = out[0]?.task;
      if (id) {
        requestAnimationFrame(() => {
          const el = document.querySelector<HTMLInputElement>(`.td-text[data-id="${id}"]`);
          el?.focus();
          el?.select();
        });
      }
      return;
    }
    if (e.key === "Tab") {
      e.preventDefault();
      await commit(t, input.value);
      await run({ op: "indent", id: t.id, delta: e.shiftKey ? -1 : 1 });
      focusTask(t.id);
      return;
    }
    if (e.key === "Backspace" && input.value === "") {
      e.preventDefault();
      const prev = visible[i - 1];
      await run({ op: "delete", id: t.id });
      if (prev) focusTask(prev.id);
      return;
    }
    if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
      e.preventDefault();
      await commit(t, input.value);
      // Among tasks at the same depth.
      const peers = visible.filter((x) => x.depth === t.depth);
      const j = peers.findIndex((x) => x.id === t.id);
      if (e.key === "ArrowUp" && j > 0) await run({ op: "move", id: t.id, before: peers[j - 1]!.id });
      if (e.key === "ArrowDown" && j < peers.length - 1) {
        const after = peers[j + 2];
        await run(after ? { op: "move", id: t.id, before: after.id } : { op: "move", id: t.id, section: sectionOf(t.id) });
      }
      focusTask(t.id);
      return;
    }
    if (e.key === "ArrowUp" && i > 0) {
      e.preventDefault();
      focusTask(visible[i - 1]!.id);
    }
    if (e.key === "ArrowDown" && i < visible.length - 1) {
      e.preventDefault();
      focusTask(visible[i + 1]!.id);
    }
    if (e.key === "Escape") input.blur();
  };

  const sectionOf = (id: string): string | null => {
    let current: string | null = null;
    for (const it of list.data()?.items ?? []) {
      if (it.kind === "section") current = it.name;
      if (it.kind === "task" && it.id === id) return current;
    }
    return null;
  };

  const commit = async (t: Task, value: string) => {
    const text = value.trim();
    if (text === t.raw) return;
    if (!text) return;
    await run({ op: "edit", id: t.id, text });
  };

  const TaskRow = (p: { t: Task }) => {
    const t = () => p.t;
    let input!: HTMLInputElement;
    return (
      <div
        class={["td-task", { done: t().done, over: over() === t().id, dragging: dragging() === t().id }]}
        style={{ "padding-left": `${(flat() ? 0 : t().depth) * 26 + 8}px` }}
        onDragOver={(e) => {
          if (!dragging() || dragging() === t().id) return;
          e.preventDefault();
          setOver(t().id);
        }}
        onDragLeave={() => over() === t().id && setOver(undefined)}
        onDrop={(e) => {
          e.preventDefault();
          const id = dragging();
          setDragging(undefined);
          setOver(undefined);
          if (id && id !== t().id) void run({ op: "move", id, before: t().id });
        }}
      >
        <span
          class="td-grip"
          draggable="true"
          title="Drag to reorder"
          onDragStart={(e) => {
            e.dataTransfer!.setData("text/plain", t().id);
            setDragging(t().id);
          }}
          onDragEnd={() => (setDragging(undefined), setOver(undefined))}
        >
          ⋮⋮
        </span>
        <input
          type="checkbox"
          class="td-check"
          checked={t().done}
          aria-label={t().done ? "Mark as not done" : "Mark as done"}
          onChange={(e) => void run({ op: "toggle", id: t().id, done: e.currentTarget.checked })}
        />
        <div class="td-body">
          <input
            class="td-text"
            data-id={t().id}
            // Tokens show as chips; the text with them is edited on focus.
            value={t().title}
            placeholder={t().raw ? "" : "New task"}
            ref={(el) => (input = el)}
            onFocus={(e) => (e.currentTarget.value = t().raw)}
            onKeyDown={(e) => void onKey(e, t(), input)}
            onBlur={(e) => {
              const v = e.currentTarget.value;
              e.currentTarget.value = t().title;
              void commit(t(), v);
            }}
          />
          <div class="td-tokens">
            <Show when={t().due}>
              <label class={["td-due", dueClass(t().due, t().done)]} title="Due date">
                📅 {formatDue(t().due!)}
                <input type="date" value={t().due ?? ""} onChange={(e) => void run({ op: "set_due", id: t().id, due: e.currentTarget.value || null })} />
              </label>
            </Show>
            <Show when={t().priority}>
              <span class={`td-prio p-${t().priority}`}>!{t().priority}</span>
            </Show>
            <For each={t().tags}>
              {(g) => (
                <button type="button" class="td-tag" style={{ "--h": String(hue(g)) }} onClick={() => setQueryTag(g)}>
                  #{g}
                </button>
              )}
            </For>
            <For each={t().assignees}>{(a) => <span class="td-person">@{a}</span>}</For>
          </div>
        </div>
        <div class="td-actions">
          <Show when={!t().due}>
            <label class="td-act" title="Set a due date">
              📅
              <input type="date" onChange={(e) => void run({ op: "set_due", id: t().id, due: e.currentTarget.value || null })} />
            </label>
          </Show>
          <select
            class="td-act td-prio-select"
            title="Priority"
            value={t().priority ?? ""}
            onChange={(e) => void run({ op: "set_priority", id: t().id, priority: e.currentTarget.value || null })}
          >
            <option value="">–</option>
            <option value="high">!high</option>
            <option value="med">!med</option>
            <option value="low">!low</option>
          </select>
          <button type="button" class="td-act" title="Add a subtask" onClick={async () => {
            const out = await run({ op: "add", text: "", parent: t().id });
            const id = out[0]?.task;
            if (id) requestAnimationFrame(() => {
              const el = document.querySelector<HTMLInputElement>(`.td-text[data-id="${id}"]`);
              el?.focus();
              el?.select();
            });
          }}>
            ↳
          </button>
          <button type="button" class="td-act" title="Delete" onClick={() => void run({ op: "delete", id: t().id })}>
            ✕
          </button>
        </div>
      </div>
    );
  };

  const [tag, setQueryTag] = createSignal<string>();
  const tagged = (t: Task) => !tag() || t.tags.includes(tag()!);

  const flatTasks = createMemo(() =>
    tasks()
      .filter((t) => shown(t) && tagged(t))
      .sort((a, b) => (a.due ?? "9999").localeCompare(b.due ?? "9999")),
  );

  return (
    <div class="td-app">
      <div class="td-head">
        <Show when={list.data()}>
          {(l) => (
            <input
              class="td-title"
              value={l().title || props.meta.name.replace(/\.todo(\.md)?$/i, "")}
              aria-label="List title"
              onChange={(e) => void run({ op: "set_title", title: e.currentTarget.value })}
            />
          )}
        </Show>
        <div class="td-filters">
          {(
            [
              ["all", `All · ${counts().open}`],
              ["today", `Today · ${counts().today}`],
              ["upcoming", "Upcoming"],
              ["done", `Done · ${counts().done}`],
              ["agenda", "Everywhere"],
            ] as [Filter, string][]
          ).map(([f, label]) => (
            <button
              type="button"
              class={{ on: filter() === f }}
              onClick={() => {
                setFilter(f);
                if (f === "agenda") void loadAgenda();
              }}
            >
              {label}
            </button>
          ))}
          <Show when={tag()}>
            <button type="button" class="on" onClick={() => setQueryTag(undefined)} title="Clear the tag filter">
              #{tag()} ✕
            </button>
          </Show>
          <span class={["td-sync", { saving: list.saving() }]}>{list.saving() ? "Saving…" : ""}</span>
        </div>
        <form
          class="td-quick"
          onSubmit={(e) => {
            e.preventDefault();
            const input = e.currentTarget.elements.namedItem("q") as HTMLInputElement;
            const text = input.value.trim();
            if (text) void quickAdd(text);
            input.value = "";
          }}
        >
          <input name="q" class="td-quick-input" placeholder='Add a task — try "Call Ana tomorrow #work !high"' autocomplete="off" />
          <Show when={sections().length > 1}>
            <select value={section() || sections()[0]} onChange={(e) => setSection(e.currentTarget.value)} title="Section">
              <For each={sections()}>{(s) => <option value={s}>{s}</option>}</For>
            </select>
          </Show>
          <button type="submit">Add</button>
        </form>
      </div>
      <Show when={error() || list.error()}>
        <p class="td-error">{error() || list.error()}</p>
      </Show>
      <div class="td-list">
        <Show when={filter() === "agenda"}>
          <Show when={agenda()} fallback={<p class="td-muted">Loading…</p>}>
            {(a) => (
              <Show when={a().length} fallback={<p class="td-muted">Nothing open anywhere. 🎉</p>}>
                <label class="td-mine">
                  <input type="checkbox" checked={mineOnly()} onChange={(e) => setMineOnly(e.currentTarget.checked)} />
                  Only tasks for @{me() || "me"}
                </label>
                <For
                  each={[...a()]
                    .filter((r) => !mineOnly() || r.task.assignees.includes(me()))
                    .sort((x, y) => (x.task.due ?? "9999").localeCompare(y.task.due ?? "9999"))}
                >
                  {(row) => (
                    <div class="td-task td-agenda-row">
                      <Show when={row.editable} fallback={<span class="td-check-ro" title="In a document: open it to tick">☐</span>}>
                        <input
                          type="checkbox"
                          class="td-check"
                          aria-label="Mark as done"
                          onChange={async () => {
                            await props.sdk.fetch(`/p/todo/op?path=${encodeURIComponent(row.path)}`, {
                              method: "POST",
                              headers: { "content-type": "application/json" },
                              body: JSON.stringify({ op: "toggle", id: row.task.id, done: true }),
                            });
                            void loadAgenda();
                            if (row.path === props.path) void list.reload();
                          }}
                        />
                      </Show>
                      <span class="td-agenda-title">{row.task.title || row.task.raw}</span>
                      <Show when={row.task.due}>
                        <span class={["td-due", dueClass(row.task.due)]}>📅 {formatDue(row.task.due!)}</span>
                      </Show>
                      <a href="#" class="td-from" onClick={(e) => (e.preventDefault(), void openRef(props.sdk, row.path))}>
                        {row.list || row.path}
                      </a>
                    </div>
                  )}
                </For>
              </Show>
            )}
          </Show>
        </Show>
        <Show when={filter() !== "agenda"}>
          <Show when={list.data()} fallback={<p class="td-muted">Loading…</p>}>
            <Show
              when={!flat() && !tag()}
              fallback={
                <Show when={flatTasks().length} fallback={<p class="td-muted">Nothing here.</p>}>
                  <For each={flatTasks()}>{(t) => <TaskRow t={t} />}</For>
                </Show>
              }
            >
              <For each={list.data()!.items}>
                {(it) =>
                  it.kind === "section" ? (
                    <div class="td-section">
                      <input
                        class="td-section-name"
                        value={it.name}
                        onChange={(e) => void run({ op: "rename_section", from: it.name, to: e.currentTarget.value })}
                      />
                      <button
                        type="button"
                        class="td-act td-add-here"
                        title={`Add a task to ${it.name}`}
                        onClick={async () => {
                          const out = await run({ op: "add", text: "", section: it.name });
                          const id = out[0]?.task;
                          if (id)
                            requestAnimationFrame(() => {
                              const el = document.querySelector<HTMLInputElement>(`.td-text[data-id="${id}"]`);
                              el?.focus();
                              el?.select();
                            });
                        }}
                      >
                        +
                      </button>
                    </div>
                  ) : it.kind === "task" ? (
                    <TaskRow t={it} />
                  ) : (
                    <p class="td-note" innerHTML={escapeNote(it.text)} />
                  )
                }
              </For>
              <Show when={!tasks().length}>
                <p class="td-muted">No tasks yet. Type one above and press Enter.</p>
              </Show>
            </Show>
          </Show>
          <div class="td-foot">
            <input
              class="td-new-section"
              placeholder="+ New section"
              onKeyDown={(e) => {
                if (e.key === "Enter" && e.currentTarget.value.trim()) {
                  void run({ op: "add_section", name: e.currentTarget.value.trim() });
                  e.currentTarget.value = "";
                }
              }}
            />
            <Show when={counts().done}>
              <button type="button" class="td-link" onClick={() => void run({ op: "clear_done" })}>
                Clear {counts().done} done
              </button>
            </Show>
          </div>
        </Show>
      </div>
    </div>
  );
}

function escapeNote(s: string) {
  return s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);
}
