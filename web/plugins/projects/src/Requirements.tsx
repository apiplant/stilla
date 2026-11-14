// Requirements (doc 09): a hierarchical table with inline edits, filters,
// drag to re-parent (the code stays unless "Renumber" is chosen), and a
// detail panel with acceptance criteria, linked use cases and live issues.

import { For, Show, createMemo, createSignal } from "solid-js";
import { renderMarkdown, openRef } from "../../shared/live";
import type { Ctx } from "./ProjectApp";
import { DEFAULT_SYNC, PRIORITIES, STATUSES, TYPES, boardFor, flatReqs, productAt, type CardState, type Requirement } from "./types";

export function issueState(ctx: Ctx, path: string, id: string): CardState | undefined {
  const board = boardFor(ctx.project().product, path);
  return board ? ctx.issues()[board]?.[id] : undefined;
}

export function IssueChip(p: { ctx: Ctx; path: string; id: string }) {
  const s = () => issueState(p.ctx, p.path, p.id);
  return (
    <button
      type="button"
      class={["pj-issue", { done: s()?.done, archived: s()?.archived }]}
      title={s() ? `${s()!.title} — ${s()!.column_name}` : "Not found on the board"}
      onClick={() => {
        const b = boardFor(p.ctx.project().product, p.path);
        if (b) void openRef(p.ctx.sdk, b);
      }}
    >
      {p.id}
      <Show when={s()}>
        <span class="pj-issue-col">{s()!.column_name}</span>
      </Show>
    </button>
  );
}

/** "implemented" when every issue is done (what the server does on a move). */
export function suggested(ctx: Ctx, path: string, r: Requirement): string | undefined {
  const ids = r.issues ?? [];
  if (!ids.length) return undefined;
  const states = ids.map((id) => issueState(ctx, path, id));
  const allDone = states.every((s) => s && (s.done || s.archived));
  const sync = ctx.project().sync ?? DEFAULT_SYNC;
  if (allDone && sync.from.includes(r.status) && r.status !== sync.done) return sync.done;
  if (!allDone && r.status === sync.done && sync.reopened !== sync.done) return sync.reopened;
  return undefined;
}

export function RequirementsView(p: { ctx: Ctx; path: string; selected?: string; select: (code?: string) => void }) {
  const product = () => productAt(p.ctx.project().product, p.path);
  const [type, setType] = createSignal("");
  const [priority, setPriority] = createSignal("");
  const [status, setStatus] = createSignal("");
  const [q, setQ] = createSignal("");
  const [dragging, setDragging] = createSignal<string>();
  const [over, setOver] = createSignal<string>();
  /** Where a drop lands on the row under the pointer: above it, inside it
   * (as a child) or below it. */
  const [zone, setZone] = createSignal<"before" | "in" | "after">("in");
  const [pendingMove, setPendingMove] = createSignal<{ code: string; parent: string | null; before: string | null }>();
  const parentOf = (code: string) => flatReqs(product()?.requirements ?? []).find((x) => x.r.code === code)?.parent ?? null;
  const siblingsOf = (parent: string | null) =>
    parent ? (flatReqs(product()?.requirements ?? []).find((x) => x.r.code === parent)?.r.children ?? []) : (product()?.requirements ?? []);
  /** Drop `code` at `target`: a change of parent asks Keep code / Renumber;
   * a reorder among siblings just moves. */
  const dropAt = (code: string, target: string, where: "before" | "in" | "after") => {
    let parent: string | null;
    let before: string | null;
    if (where === "in") {
      parent = target;
      before = null;
    } else {
      parent = parentOf(target);
      const sibs = siblingsOf(parent).filter((x) => x.code !== code);
      const i = sibs.findIndex((x) => x.code === target);
      before = where === "before" ? target : (sibs[i + 1]?.code ?? null);
    }
    if (parent === parentOf(code)) void p.ctx.run({ op: "move_requirement", product: p.path, code, parent, before, renumber: false });
    else setPendingMove({ code, parent, before });
  };
  const [collapsed, setCollapsed] = createSignal<Set<string>>(new Set());

  const rows = createMemo(() => {
    const prod = product();
    if (!prod) return [];
    const filtered = !!(type() || priority() || status() || q());
    const hidden = collapsed();
    const all = flatReqs(prod.requirements);
    return all.filter(({ r, parent }) => {
      if (filtered) {
        const text = q().toLowerCase();
        return (
          (!type() || r.type === type()) &&
          (!priority() || r.priority === priority()) &&
          (!status() || r.status === status()) &&
          (!text || r.code.toLowerCase().includes(text) || r.title.toLowerCase().includes(text))
        );
      }
      // Hidden under a collapsed ancestor.
      let up = parent;
      while (up) {
        if (hidden.has(up)) return false;
        up = all.find((x) => x.r.code === up)?.parent;
      }
      return true;
    });
  });

  const coveredBy = (code: string) => (product()?.use_cases ?? []).filter((u) => (u.requirements ?? []).includes(code));
  const update = (code: string, patch: Record<string, unknown>) => p.ctx.run({ op: "update_requirement", product: p.path, code, ...patch });
  const fq = (code: string) => `${p.path}.${code}`;

  const add = async (parent?: string) => {
    const out = await p.ctx.run({ op: "add_requirement", product: p.path, parent: parent ?? null, title: "New requirement" });
    const code = out[0]?.code;
    if (code) {
      p.select(code);
      requestAnimationFrame(() => {
        const el = document.querySelector<HTMLInputElement>(`.pj-req-title[data-code="${code}"]`);
        el?.focus();
        el?.select();
      });
    }
  };

  const selected = () => {
    const code = p.selected;
    return code ? flatReqs(product()?.requirements ?? []).find((x) => x.r.code === code)?.r : undefined;
  };

  return (
    <div class="pj-split">
      <div class="pj-list">
        <div class="pj-filters">
          <input type="search" placeholder="Filter…" value={q()} onInput={(e) => setQ(e.currentTarget.value)} />
          <select value={type()} onChange={(e) => setType(e.currentTarget.value)} aria-label="Type">
            <option value="">All types</option>
            <For each={TYPES}>{(t) => <option value={t}>{t}</option>}</For>
          </select>
          <select value={priority()} onChange={(e) => setPriority(e.currentTarget.value)} aria-label="Priority">
            <option value="">All priorities</option>
            <For each={PRIORITIES}>{(t) => <option value={t}>{t}</option>}</For>
          </select>
          <select value={status()} onChange={(e) => setStatus(e.currentTarget.value)} aria-label="Status">
            <option value="">All statuses</option>
            <For each={STATUSES}>{(t) => <option value={t}>{t}</option>}</For>
          </select>
          <button type="button" class="pj-primary" onClick={() => void add()}>
            + Requirement
          </button>
        </div>
        <Show when={pendingMove()}>
          {(m) => (
            <div class="pj-confirm">
              Move <b>{m().code}</b> {m().parent ? <>under <b>{m().parent}</b></> : "to the top"}:
              <button type="button" onClick={() => (void p.ctx.run({ op: "move_requirement", product: p.path, ...m(), renumber: false }), setPendingMove(undefined))}>
                Keep code
              </button>
              <button type="button" onClick={() => (void p.ctx.run({ op: "move_requirement", product: p.path, ...m(), renumber: true }), setPendingMove(undefined))}>
                Renumber
              </button>
              <button type="button" class="pj-link" onClick={() => setPendingMove(undefined)}>
                Cancel
              </button>
            </div>
          )}
        </Show>
        <table class="pj-table pj-reqs">
          <thead>
            <tr>
              <th>Code</th>
              <th>Title</th>
              <th>Type</th>
              <th>Priority</th>
              <th>Status</th>
              <th>Use cases</th>
              <th>Issues</th>
            </tr>
          </thead>
          <tbody
            onDragOver={(e) => {
              // Below the rows: to the top level.
              if (dragging() && e.target === e.currentTarget) e.preventDefault();
            }}
          >
            <For each={rows()}>
              {({ r, depth }) => {
                const hasKids = () => (r.children ?? []).length > 0;
                const sugg = () => suggested(p.ctx, p.path, r);
                return (
                  <tr
                    class={["pj-req-row", { on: p.selected === r.code, over: over() === r.code && zone() === "in", "over-before": over() === r.code && zone() === "before", "over-after": over() === r.code && zone() === "after", uncovered: r.priority === "mandatory" && !coveredBy(r.code).length }]}
                    data-code={r.code}
                    draggable="true"
                    onDragStart={(e) => {
                      e.dataTransfer!.setData("text/plain", r.code);
                      setDragging(r.code);
                    }}
                    onDragEnd={() => (setDragging(undefined), setOver(undefined))}
                    onDragOver={(e) => {
                      const d = dragging();
                      if (!d || d === r.code) return;
                      e.preventDefault();
                      const box = e.currentTarget.getBoundingClientRect();
                      const y = (e.clientY - box.top) / box.height;
                      setZone(y < 0.28 ? "before" : y > 0.72 ? "after" : "in");
                      setOver(r.code);
                    }}
                    onDrop={(e) => {
                      e.preventDefault();
                      const d = dragging();
                      setDragging(undefined);
                      setOver(undefined);
                      if (d && d !== r.code) dropAt(d, r.code, zone());
                    }}
                    onClick={(e) => {
                      if ((e.target as HTMLElement).closest("input,select,button")) return;
                      p.select(r.code);
                    }}
                  >
                    <td class="pj-code" style={{ "padding-left": `${depth * 18 + 6}px` }}>
                      <Show when={hasKids()} fallback={<span class="pj-twisty" />}>
                        <button
                          type="button"
                          class="pj-twisty"
                          onClick={() => {
                            const s = new Set(collapsed());
                            if (s.has(r.code)) s.delete(r.code);
                            else s.add(r.code);
                            setCollapsed(s);
                          }}
                        >
                          {collapsed().has(r.code) ? "▸" : "▾"}
                        </button>
                      </Show>
                      {r.code}
                    </td>
                    <td>
                      <input
                        class="pj-req-title pj-inline"
                        data-code={r.code}
                        value={r.title}
                        onChange={(e) => e.currentTarget.value.trim() && void update(r.code, { title: e.currentTarget.value })}
                        onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
                      />
                    </td>
                    <td>
                      <select class={`pj-type t-${r.type}`} value={r.type} onChange={(e) => void update(r.code, { type: e.currentTarget.value })}>
                        <For each={TYPES}>{(t) => <option value={t}>{t}</option>}</For>
                      </select>
                    </td>
                    <td>
                      <select class={`pj-badge pr-${r.priority}`} value={r.priority} onChange={(e) => void update(r.code, { priority: e.currentTarget.value })}>
                        <For each={PRIORITIES}>{(t) => <option value={t}>{t}</option>}</For>
                      </select>
                    </td>
                    <td>
                      <select class={`pj-badge st-${r.status}`} value={r.status} onChange={(e) => void update(r.code, { status: e.currentTarget.value })}>
                        <For each={STATUSES}>{(t) => <option value={t}>{t}</option>}</For>
                      </select>
                      <Show when={sugg()}>
                        <button type="button" class="pj-suggest" title="Suggested by its issues" onClick={() => void update(r.code, { status: sugg() })}>
                          → {sugg()}
                        </button>
                      </Show>
                    </td>
                    <td class="pj-ucs">
                      <For each={coveredBy(r.code)}>
                        {(u) => (
                          <button type="button" class="pj-uc-chip" title={u.title} onClick={() => p.ctx.open(p.path, "use-cases", u.code)}>
                            {u.code}
                          </button>
                        )}
                      </For>
                    </td>
                    <td>
                      <For each={r.issues ?? []}>{(id) => <IssueChip ctx={p.ctx} path={p.path} id={id} />}</For>
                      <button type="button" class="pj-icon" title="Add a sub-requirement" onClick={() => void add(r.code)}>
                        +
                      </button>
                    </td>
                  </tr>
                );
              }}
            </For>
          </tbody>
        </table>
        <Show when={dragging()}>
          <div
            class={["pj-drop-top", { over: over() === "" }]}
            onDragOver={(e) => (e.preventDefault(), setOver(""))}
            onDrop={(e) => {
              e.preventDefault();
              const d = dragging();
              setDragging(undefined);
              setOver(undefined);
              if (d) {
                if (parentOf(d) === null) void p.ctx.run({ op: "move_requirement", product: p.path, code: d, parent: null, before: null, renumber: false });
                else setPendingMove({ code: d, parent: null, before: null });
              }
            }}
          >
            Drop here to put it last at the top level
          </div>
        </Show>
        <Show when={!rows().length}>
          <p class="pj-muted">No requirements{type() || priority() || status() || q() ? " match" : " yet"}.</p>
        </Show>
      </div>
      <Show when={selected()}>
        {(r) => <RequirementDetail ctx={p.ctx} path={p.path} r={r()} fq={fq(r().code)} onClose={() => p.select(undefined)} />}
      </Show>
    </div>
  );
}

function RequirementDetail(p: { ctx: Ctx; path: string; r: Requirement; fq: string; onClose: () => void }) {
  const r = () => p.r;
  const [edit, setEdit] = createSignal(false);
  const update = (patch: Record<string, unknown>) => p.ctx.run({ op: "update_requirement", product: p.path, code: r().code, ...patch });
  const product = () => productAt(p.ctx.project().product, p.path);
  const ucs = () => (product()?.use_cases ?? []).filter((u) => (u.requirements ?? []).includes(r().code));
  const board = () => boardFor(p.ctx.project().product, p.path);
  const [creating, setCreating] = createSignal(false);
  return (
    <aside class="pj-detail">
      <header class="pj-detail-head">
        <span class="pj-code">{p.fq}</span>
        <span class="pj-grow" />
        <button
          type="button"
          class="pj-danger"
          onClick={(e) => {
            const b = e.currentTarget;
            if (b.dataset.armed) {
              void p.ctx.run({ op: "delete_requirement", product: p.path, code: r().code });
              p.onClose();
            } else {
              b.dataset.armed = "1";
              b.textContent = "Delete with sub-requirements?";
              setTimeout(() => {
                delete b.dataset.armed;
                b.textContent = "Delete";
              }, 3000);
            }
          }}
        >
          Delete
        </button>
        <button type="button" class="pj-icon" onClick={() => p.onClose()} title="Close">
          ✕
        </button>
      </header>
      <textarea
        class="pj-detail-title"
        rows={1}
        value={r().title}
        onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), e.currentTarget.blur())}
        onChange={(e) => e.currentTarget.value.trim() && void update({ title: e.currentTarget.value })}
      />
      <div class="pj-props">
        <label>Type</label>
        <select value={r().type} onChange={(e) => void update({ type: e.currentTarget.value })}>
          <For each={TYPES}>{(t) => <option value={t}>{t}</option>}</For>
        </select>
        <label>Priority</label>
        <select value={r().priority} onChange={(e) => void update({ priority: e.currentTarget.value })}>
          <For each={PRIORITIES}>{(t) => <option value={t}>{t}</option>}</For>
        </select>
        <label>Status</label>
        <select value={r().status} onChange={(e) => void update({ status: e.currentTarget.value })}>
          <For each={STATUSES}>{(t) => <option value={t}>{t}</option>}</For>
        </select>
        <label>Source</label>
        <input value={r().source ?? ""} placeholder="Interview, regulation…" onChange={(e) => void update({ source: e.currentTarget.value })} />
        <label>Tags</label>
        <input
          value={(r().tags ?? []).join(", ")}
          placeholder="auth, billing"
          onChange={(e) => void update({ tags: e.currentTarget.value.split(",").map((s) => s.trim()).filter(Boolean) })}
        />
      </div>
      <section class="pj-section">
        <h4>
          Description
          <button type="button" class="pj-link" onClick={() => setEdit(!edit())}>
            {edit() ? "Done" : "Edit"}
          </button>
        </h4>
        <Show
          when={edit() || !r().description}
          fallback={<div class="pj-md" innerHTML={renderMarkdown(r().description ?? "")} onDblClick={() => setEdit(true)} />}
        >
          <textarea class="pj-area" rows={5} placeholder="What and why (Markdown)…" value={r().description ?? ""} onChange={(e) => void update({ description: e.currentTarget.value })} />
        </Show>
      </section>
      <section class="pj-section">
        <h4>Acceptance criteria</h4>
        <ListEditor items={r().acceptance ?? []} placeholder="Given … when … then …" onChange={(acceptance) => void update({ acceptance })} />
      </section>
      <section class="pj-section">
        <h4>Rationale</h4>
        <textarea class="pj-area" rows={2} value={r().rationale ?? ""} onChange={(e) => void update({ rationale: e.currentTarget.value })} />
      </section>
      <section class="pj-section">
        <h4>Use cases</h4>
        <Show when={ucs().length} fallback={<p class="pj-muted">Not covered by a use case yet.</p>}>
          <For each={ucs()}>
            {(u) => (
              <button type="button" class="pj-uc-chip" onClick={() => p.ctx.open(p.path, "use-cases", u.code)}>
                {u.code} {u.title}
              </button>
            )}
          </For>
        </Show>
      </section>
      <History ctx={p.ctx} fq={p.fq} />
      <section class="pj-section">
        <h4>Issues</h4>
        <For each={r().issues ?? []}>
          {(id) => {
            const s = () => issueState(p.ctx, p.path, id);
            return (
              <div class="pj-issue-row">
                <IssueChip ctx={p.ctx} path={p.path} id={id} />
                <span>{s()?.title ?? ""}</span>
              </div>
            );
          }}
        </For>
        <Show when={board()} fallback={<p class="pj-muted">Set a board in Overview to create issues.</p>}>
          <button
            type="button"
            class="pj-primary"
            disabled={creating()}
            onClick={async () => {
              setCreating(true);
              await p.ctx.post("issue", { product: p.path, code: r().code });
              setCreating(false);
            }}
          >
            {creating() ? "Creating…" : "Create issue"}
          </button>
        </Show>
      </section>
    </aside>
  );
}

/** A list of lines: edit in place, Enter for a new one, empty removes. */
export function ListEditor(p: { items: string[]; placeholder?: string; onChange: (items: string[]) => void }) {
  return (
    <div class="pj-list-editor">
      <For each={p.items}>
        {(item, i) => (
          <div class="pj-list-item">
            <span class="pj-bullet">•</span>
            <input
              value={item}
              onChange={(e) => {
                const v = e.currentTarget.value.trim();
                p.onChange(v ? p.items.map((x, j) => (j === i() ? v : x)) : p.items.filter((_, j) => j !== i()));
              }}
            />
            <button type="button" class="pj-icon" title="Remove" onClick={() => p.onChange(p.items.filter((_, j) => j !== i()))}>
              ✕
            </button>
          </div>
        )}
      </For>
      <input
        class="pj-list-add"
        placeholder={`+ ${p.placeholder ?? "Add"}`}
        onKeyDown={(e) => {
          if (e.key === "Enter" && e.currentTarget.value.trim()) {
            p.onChange([...p.items, e.currentTarget.value.trim()]);
            e.currentTarget.value = "";
          }
        }}
      />
    </div>
  );
}

/** Every version that changed this requirement (or use case). */
export function History(p: { ctx: Ctx; fq: string }) {
  type Entry = { seq: number; at: string; author: string | null; source: string; op: string; details: string[] };
  const [entries, setEntries] = createSignal<Entry[]>();
  const [people, setPeople] = createSignal<Record<string, string>>({});
  const [open, setOpen] = createSignal(false);
  const load = async () => {
    const res = await p.ctx.sdk.fetch(`/p/projects/history?path=${encodeURIComponent(p.ctx.path)}&key=${encodeURIComponent(p.fq)}`);
    if (!res.ok) return setEntries([]);
    const body = await res.json();
    setPeople(body.people ?? {});
    setEntries(body.folder ? [] : body.entries);
  };
  return (
    <section class="pj-section">
      <h4>
        History
        <button
          type="button"
          class="pj-link"
          onClick={() => {
            const next = !open();
            setOpen(next);
            if (next) void load();
          }}
        >
          {open() ? "Hide" : "Show"}
        </button>
      </h4>
      <Show when={open()}>
        <Show when={entries()} fallback={<p class="pj-muted">Loading…</p>}>
          {(list) => (
            <Show when={list().length} fallback={<p class="pj-muted">No recorded changes yet.</p>}>
              <ul class="pj-history">
                <For each={list()}>
                  {(e) => (
                    <li>
                      <span class={`pj-hist-op ${e.op}`}>{e.op === "present" ? "existed" : e.op}</span>
                      <span class="pj-muted">
                        v{e.seq} · {new Date(e.at).toLocaleString()}
                        {e.author ? ` · ${people()[e.author] ?? "someone"}` : e.source === "projects" ? " · from its issues" : ""}
                      </span>
                      <For each={e.details}>{(d) => <div class="pj-hist-detail">{d}</div>}</For>
                    </li>
                  )}
                </For>
              </ul>
            </Show>
          )}
        </Show>
      </Show>
    </section>
  );
}
