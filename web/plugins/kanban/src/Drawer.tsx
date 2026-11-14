// A card in full: title, status, Markdown description, people, labels,
// priority, due date, checklist, links, comments and activity.

import { For, Show, createSignal } from "solid-js";
import type { Member, Sdk } from "@stilla/sdk";
import { formatDue, handle, hue, initials, openRef, renderMarkdown } from "../../shared/live";
import { COLORS, PRIORITIES, type Board, type Card, type Check } from "./types";

export function CardDrawer(p: {
  card: Card;
  board: Board;
  people: Member[];
  sdk: Sdk;
  run: (ops: unknown | unknown[]) => Promise<unknown[]>;
  onClose: () => void;
}) {
  const c = () => p.card;
  const archived = () => !p.board.cards.some((x) => x.id === c().id);
  const [editDesc, setEditDesc] = createSignal(false);
  const [newLabel, setNewLabel] = createSignal(false);
  const [saveTemplate, setSaveTemplate] = createSignal(false);
  const update = (patch: Record<string, unknown>) => p.run({ op: "update_card", id: c().id, ...patch });
  const setChecklist = (list: Check[]) => void update({ checklist: list });
  const toggle = (list: string[] | undefined, v: string) => {
    const l = list ?? [];
    return l.includes(v) ? l.filter((x) => x !== v) : [...l, v];
  };
  const name = (h: string) => {
    const m = p.people.find((m) => handle(m) === h || m.id === h);
    return m ? m.name || handle(m) : h;
  };

  return (
    <>
      <div class="kb-scrim" onClick={() => p.onClose()} />
      <aside
        class="kb-drawer"
        role="dialog"
        aria-label={`Card ${c().id}`}
        onKeyDown={(e) => {
          if (e.key === "Escape" && !(e.target instanceof HTMLTextAreaElement)) p.onClose();
        }}
      >
        <header class="kb-drawer-head">
          <span class="kb-id">{c().id}</span>
          <Show when={archived()}>
            <span class="kb-tag">Archived</span>
          </Show>
          <span class="kb-grow" />
          <Show
            when={saveTemplate()}
            fallback={
              <button type="button" title="Start new cards from this one" onClick={() => setSaveTemplate(true)}>
                Save as template
              </button>
            }
          >
            <input
              class="kb-template-name"
              placeholder="Template name, Enter"
              ref={(el) => requestAnimationFrame(() => el.focus())}
              onKeyDown={(e) => {
                if (e.key === "Escape") setSaveTemplate(false);
                if (e.key === "Enter" && e.currentTarget.value.trim()) {
                  void p.run({ op: "template_from_card", id: c().id, name: e.currentTarget.value.trim() });
                  setSaveTemplate(false);
                }
              }}
            />
          </Show>
          <Show
            when={!archived()}
            fallback={
              <button type="button" onClick={() => void p.run({ op: "restore_card", id: c().id })}>
                Restore
              </button>
            }
          >
            <button type="button" onClick={() => (void p.run({ op: "archive_card", id: c().id }), p.onClose())}>
              Archive
            </button>
          </Show>
          <button
            type="button"
            class="danger"
            onClick={(e) => {
              const btn = e.currentTarget;
              if (btn.dataset.armed) {
                void p.run({ op: "delete_card", id: c().id });
                p.onClose();
              } else {
                btn.dataset.armed = "1";
                btn.textContent = "Click again to delete";
                setTimeout(() => {
                  delete btn.dataset.armed;
                  btn.textContent = "Delete";
                }, 3000);
              }
            }}
          >
            Delete
          </button>
          <button type="button" class="kb-icon" title="Close (Esc)" onClick={() => p.onClose()}>
            ✕
          </button>
        </header>
        <textarea
          class="kb-drawer-title"
          rows={1}
          value={c().title}
          aria-label="Title"
          ref={(el) => requestAnimationFrame(() => el.focus())}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              e.currentTarget.blur();
            }
          }}
          onChange={(e) => {
            const t = e.currentTarget.value.trim();
            if (t && t !== c().title) void update({ title: t });
          }}
        />
        <div class="kb-props">
          <label>Status</label>
          <select
            value={c().column}
            disabled={archived()}
            onChange={(e) => void p.run({ op: "move_card", id: c().id, column: e.currentTarget.value })}
          >
            <For each={p.board.columns}>{(col) => <option value={col.id}>{col.name}</option>}</For>
          </select>

          <label>Assignees</label>
          <div class="kb-chips">
            <For each={p.people}>
              {(m) => (
                <button
                  type="button"
                  class={["kb-chip", { on: (c().assignees ?? []).includes(handle(m)) }]}
                  onClick={() => void update({ assignees: toggle(c().assignees, handle(m)) })}
                >
                  <span class="kb-avatar" style={{ background: `hsl(${hue(handle(m))} 55% 52%)` }}>
                    {initials(handle(m))}
                  </span>
                  {m.name || handle(m)}
                </button>
              )}
            </For>
            <For each={(c().assignees ?? []).filter((a) => !p.people.some((m) => handle(m) === a))}>
              {(a) => (
                <button type="button" class="kb-chip on" onClick={() => void update({ assignees: toggle(c().assignees, a) })}>
                  {name(a)}
                </button>
              )}
            </For>
          </div>

          <label>Labels</label>
          <div class="kb-chips">
            <For each={p.board.labels ?? []}>
              {(l) => (
                <button
                  type="button"
                  class={["kb-label", `c-${l.color}`, { off: !(c().labels ?? []).includes(l.id) }]}
                  onClick={() => void update({ labels: toggle(c().labels, l.id) })}
                >
                  {l.name ?? l.id}
                </button>
              )}
            </For>
            <Show
              when={newLabel()}
              fallback={
                <button type="button" class="kb-link" onClick={() => setNewLabel(true)}>
                  + label
                </button>
              }
            >
              <form
                class="kb-new-label"
                onSubmit={(e) => {
                  e.preventDefault();
                  const f = new FormData(e.currentTarget);
                  const name = String(f.get("name") ?? "").trim();
                  if (!name) return;
                  const id = name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "label";
                  void p.run([
                    { op: "set_label", id, name, color: String(f.get("color")) },
                    { op: "update_card", id: c().id, labels: [...(c().labels ?? []), id] },
                  ]);
                  setNewLabel(false);
                }}
              >
                <input name="name" placeholder="Label" ref={(el) => requestAnimationFrame(() => el.focus())} />
                <select name="color">
                  <For each={COLORS}>{(col) => <option value={col}>{col}</option>}</For>
                </select>
                <button type="submit">Add</button>
              </form>
            </Show>
          </div>

          <label>Priority</label>
          <select value={c().priority ?? ""} onChange={(e) => void update({ priority: e.currentTarget.value || null })}>
            <option value="">None</option>
            <For each={PRIORITIES}>{(pr) => <option value={pr}>{pr[0]!.toUpperCase() + pr.slice(1)}</option>}</For>
          </select>

          <label>Due</label>
          <span class="kb-due-row">
            <input type="date" value={c().due ?? ""} onChange={(e) => void update({ due: e.currentTarget.value || null })} />
            <Show when={c().due}>
              <span class="kb-muted">{formatDue(c().due!)}</span>
            </Show>
          </span>
        </div>

        <section class="kb-section">
          <h4>
            Description
            <button type="button" class="kb-link" onClick={() => setEditDesc(!editDesc())}>
              {editDesc() ? "Done" : "Edit"}
            </button>
          </h4>
          <Show
            when={editDesc() || !c().description}
            fallback={<div class="kb-md" innerHTML={renderMarkdown(c().description ?? "")} onDblClick={() => setEditDesc(true)} />}
          >
            <textarea
              class="kb-desc"
              rows={8}
              placeholder="Add a description (Markdown)…"
              value={c().description ?? ""}
              onChange={(e) => void update({ description: e.currentTarget.value })}
              onBlur={() => setEditDesc(false)}
            />
          </Show>
        </section>

        <section class="kb-section">
          <h4>
            Checklist
            <Show when={(c().checklist ?? []).length}>
              <span class="kb-muted">
                {(c().checklist ?? []).filter((x) => x.done).length}/{(c().checklist ?? []).length}
              </span>
            </Show>
          </h4>
          <Show when={(c().checklist ?? []).length}>
            <div class="kb-progress">
              <div style={{ width: `${(100 * (c().checklist ?? []).filter((x) => x.done).length) / (c().checklist ?? []).length}%` }} />
            </div>
          </Show>
          <For each={c().checklist ?? []}>
            {(item, i) => (
              <div class="kb-check-row">
                <input
                  type="checkbox"
                  checked={item.done}
                  onChange={(e) => setChecklist((c().checklist ?? []).map((x, j) => (j === i() ? { ...x, done: e.currentTarget.checked } : x)))}
                />
                <input
                  class={["kb-check-text", { done: item.done }]}
                  value={item.text}
                  onChange={(e) =>
                    setChecklist(
                      e.currentTarget.value.trim()
                        ? (c().checklist ?? []).map((x, j) => (j === i() ? { ...x, text: e.currentTarget.value } : x))
                        : (c().checklist ?? []).filter((_, j) => j !== i()),
                    )
                  }
                />
                <button type="button" class="kb-icon" title="Remove" onClick={() => setChecklist((c().checklist ?? []).filter((_, j) => j !== i()))}>
                  ✕
                </button>
              </div>
            )}
          </For>
          <input
            class="kb-check-add"
            placeholder="+ Add an item"
            onKeyDown={(e) => {
              if (e.key === "Enter" && e.currentTarget.value.trim()) {
                setChecklist([...(c().checklist ?? []), { text: e.currentTarget.value.trim(), done: false }]);
                e.currentTarget.value = "";
              }
            }}
          />
        </section>

        <Show when={(c().links ?? []).length}>
          <section class="kb-section">
            <h4>Links</h4>
            <For each={c().links ?? []}>
              {(l) => (
                <div class="kb-link-row">
                  <span class="kb-tag">{l.kind}</span>
                  <a href="#" onClick={(e) => (e.preventDefault(), void openRef(p.sdk, l.ref))}>
                    {l.ref.includes("#") ? l.ref.split("#").pop() : l.ref}
                  </a>
                </div>
              )}
            </For>
          </section>
        </Show>

        <section class="kb-section">
          <h4>Comments</h4>
          <For each={c().comments ?? []}>
            {(cm) => (
              <div class="kb-comment">
                <div class="kb-comment-head">
                  <b>{cm.by ? name(cm.by) : "Someone"}</b> <span class="kb-muted">{new Date(cm.at).toLocaleString()}</span>
                </div>
                <div class="kb-md" innerHTML={renderMarkdown(cm.body)} />
              </div>
            )}
          </For>
          <textarea
            class="kb-comment-input"
            rows={2}
            placeholder="Write a comment… (Ctrl+Enter to send)"
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && e.currentTarget.value.trim()) {
                void p.run({ op: "comment", id: c().id, body: e.currentTarget.value });
                e.currentTarget.value = "";
              }
            }}
          />
        </section>

        <section class="kb-section">
          <h4>Activity</h4>
          <ul class="kb-activity">
            <For each={[...(c().history ?? [])].reverse()}>
              {(h) => (
                <li>
                  {h.by ? name(h.by) + " " : ""}
                  {h.what} <span class="kb-muted">· {new Date(h.at).toLocaleString()}</span>
                </li>
              )}
            </For>
          </ul>
        </section>
      </aside>
    </>
  );
}
