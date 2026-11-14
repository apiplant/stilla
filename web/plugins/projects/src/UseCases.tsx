// Use cases (doc 09): a structured editor — goal, actors, preconditions, the
// numbered main flow (reorderable, each step with its actor), alternative
// flows and extensions anchored to steps, postconditions, covered
// requirements, «include»/«extend» — and the activity diagram of its flow.

import { For, Show, createEffect, createSignal } from "solid-js";
import { renderChart, renderPlot, renderUseCase } from "../../docs/src/diagrams";
import { openPath } from "../../shared/live";
import type { Ctx } from "./ProjectApp";
import { ListEditor } from "./Requirements";
import { actorsFor, flatReqs, productAt, type Branch, type Step, type UseCase } from "./types";

export function UseCasesView(p: { ctx: Ctx; path: string; selected?: string; select: (code?: string) => void }) {
  const product = () => productAt(p.ctx.project().product, p.path);
  const current = () => product()?.use_cases.find((u) => u.code === p.selected) ?? product()?.use_cases[0];
  const add = async () => {
    const out = await p.ctx.run({ op: "add_use_case", product: p.path, title: "New use case" });
    if (out[0]?.code) p.select(out[0].code);
  };
  return (
    <div class="pj-split">
      <div class="pj-uc-list">
        <button type="button" class="pj-primary" onClick={() => void add()}>
          + Use case
        </button>
        <For each={product()?.use_cases ?? []}>
          {(u) => (
            <button type="button" class={["pj-uc-item", { on: current()?.code === u.code }]} onClick={() => p.select(u.code)}>
              <span class="pj-code">{u.code}</span> {u.title}
              <span class="pj-uc-meta">
                {(u.flow ?? []).length} steps · {(u.requirements ?? []).length} reqs
              </span>
            </button>
          )}
        </For>
        <Show when={!(product()?.use_cases ?? []).length}>
          <p class="pj-muted">No use cases yet.</p>
        </Show>
      </div>
      <Show when={current()}>{(u) => <UseCaseEditor ctx={p.ctx} path={p.path} uc={u()} />}</Show>
    </div>
  );
}

function UseCaseEditor(p: { ctx: Ctx; path: string; uc: UseCase }) {
  const u = () => p.uc;
  const update = (patch: Partial<UseCase>) => p.ctx.run({ op: "update_use_case", product: p.path, code: u().code, ...patch });
  const actors = () => actorsFor(p.ctx.project().product, p.path);
  const product = () => productAt(p.ctx.project().product, p.path);
  const reqs = () => flatReqs(product()?.requirements ?? []);
  const others = () => (product()?.use_cases ?? []).filter((x) => x.code !== u().code);
  const toggle = (list: string[] | undefined, v: string) => ((list ?? []).includes(v) ? (list ?? []).filter((x) => x !== v) : [...(list ?? []), v]);
  const flow = () => u().flow ?? [];
  const actorName = (id: string) => (id === "system" ? "System" : (actors().find((a) => a.id === id)?.name ?? id));

  return (
    <div class="pj-uc-editor">
      <div class="pj-uc-head">
        <span class="pj-code">
          {p.path}.{u().code}
        </span>
        <span class="pj-grow" />
        <button
          type="button"
          class="pj-danger"
          onClick={(e) => {
            const b = e.currentTarget;
            if (b.dataset.armed) void p.ctx.run({ op: "delete_use_case", product: p.path, code: u().code });
            else {
              b.dataset.armed = "1";
              b.textContent = "Click again to delete";
              setTimeout(() => {
                delete b.dataset.armed;
                b.textContent = "Delete";
              }, 3000);
            }
          }}
        >
          Delete
        </button>
      </div>
      <input class="pj-uc-title" value={u().title} onChange={(e) => e.currentTarget.value.trim() && void update({ title: e.currentTarget.value.trim() })} />
      <div class="pj-props">
        <label>Goal</label>
        <input value={u().goal ?? ""} placeholder="What the primary actor wants" onChange={(e) => void update({ goal: e.currentTarget.value })} />
        <label>Actors</label>
        <div class="pj-chips">
          <For each={actors()}>
            {(a) => (
              <button type="button" class={["pj-chip", { on: u().actors.includes(a.id) }]} onClick={() => void update({ actors: toggle(u().actors, a.id) })}>
                {a.kind === "system" ? "⚙" : "👤"} {a.name}
              </button>
            )}
          </For>
          <Show when={!actors().length}>
            <span class="pj-muted">Add actors in the Actors tab.</span>
          </Show>
        </div>
      </div>

      <section class="pj-section">
        <h4>Preconditions</h4>
        <ListEditor items={u().preconditions ?? []} placeholder="Precondition" onChange={(preconditions) => void update({ preconditions })} />
      </section>

      <section class="pj-section">
        <h4>Main success scenario</h4>
        <StepsEditor steps={flow()} actors={actors()} numbered onChange={(f) => void update({ flow: f })} />
      </section>

      <BranchesEditor
        title="Alternative flows"
        prefix="A"
        list={u().alternative_flows ?? []}
        flowLength={flow().length}
        actors={actors()}
        rejoin
        onChange={(alternative_flows) => void update({ alternative_flows })}
      />
      <BranchesEditor
        title="Extensions"
        prefix="E"
        list={u().extensions ?? []}
        flowLength={flow().length}
        actors={actors()}
        onChange={(extensions) => void update({ extensions })}
      />

      <section class="pj-section">
        <h4>Postconditions</h4>
        <ListEditor items={u().postconditions ?? []} placeholder="Postcondition" onChange={(postconditions) => void update({ postconditions })} />
      </section>

      <section class="pj-section">
        <h4>Covers requirements</h4>
        <div class="pj-chips">
          <For each={reqs()}>
            {({ r }) => (
              <button
                type="button"
                class={["pj-chip", { on: (u().requirements ?? []).includes(r.code) }]}
                title={r.title}
                onClick={() => void update({ requirements: toggle(u().requirements, r.code) })}
              >
                {r.code}
              </button>
            )}
          </For>
        </div>
      </section>

      <section class="pj-section">
        <h4>«include» / «extend»</h4>
        <div class="pj-props">
          <label>Includes</label>
          <div class="pj-chips">
            <For each={others()}>
              {(o) => (
                <button type="button" class={["pj-chip", { on: (u().includes ?? []).includes(o.code) }]} title={o.title} onClick={() => void update({ includes: toggle(u().includes, o.code) })}>
                  {o.code}
                </button>
              )}
            </For>
          </div>
          <label>Extends</label>
          <div class="pj-chips">
            <For each={others()}>
              {(o) => (
                <button type="button" class={["pj-chip", { on: (u().extends ?? []).includes(o.code) }]} title={o.title} onClick={() => void update({ extends: toggle(u().extends, o.code) })}>
                  {o.code}
                </button>
              )}
            </For>
          </div>
        </div>
      </section>

      <section class="pj-section">
        <h4>Activity diagram</h4>
        <ActivityDiagram uc={u()} actorName={actorName} />
      </section>

      <section class="pj-section">
        <h4>Attached diagram</h4>
        <input
          class="pj-wide"
          placeholder="A file in this workspace: /Diagrams/borrow.svg, .png, .usecase, .plot, .chart"
          value={u().diagram?.path ?? ""}
          onChange={(e) => {
            const path = e.currentTarget.value.trim();
            void update({ diagram: path ? { kind: "custom", path: path.startsWith("/") ? path : "/" + path } : null });
          }}
        />
        <Show when={u().diagram?.path}>{(path) => <AttachedDiagram ctx={p.ctx} path={path()} />}</Show>
      </section>
    </div>
  );
}

function StepsEditor(p: { steps: Step[]; actors: { id: string; name: string }[]; numbered?: boolean; onChange: (s: Step[]) => void }) {
  const set = (i: number, patch: Partial<Step>) => p.onChange(p.steps.map((s, j) => (j === i ? { ...s, ...patch } : s)));
  const move = (i: number, d: number) => {
    const s = [...p.steps];
    const [x] = s.splice(i, 1);
    s.splice(i + d, 0, x!);
    p.onChange(s);
  };
  return (
    <ol class="pj-steps">
      <For each={p.steps}>
        {(s, i) => (
          <li class="pj-step">
            <span class="pj-step-n">{i() + 1}</span>
            <select value={s.actor} onChange={(e) => set(i(), { actor: e.currentTarget.value })} aria-label="Actor">
              <option value="system">System</option>
              <For each={p.actors}>{(a) => <option value={a.id}>{a.name}</option>}</For>
            </select>
            <input value={s.action} placeholder="does what" onChange={(e) => set(i(), { action: e.currentTarget.value })} />
            <button type="button" class="pj-icon" title="Up" disabled={i() === 0} onClick={() => move(i(), -1)}>
              ↑
            </button>
            <button type="button" class="pj-icon" title="Down" disabled={i() === p.steps.length - 1} onClick={() => move(i(), 1)}>
              ↓
            </button>
            <button type="button" class="pj-icon" title="Remove" onClick={() => p.onChange(p.steps.filter((_, j) => j !== i()))}>
              ✕
            </button>
          </li>
        )}
      </For>
      <li class="pj-step pj-step-add">
        <span class="pj-step-n">{p.steps.length + 1}</span>
        <input
          placeholder="+ Add a step (Enter)"
          onKeyDown={(e) => {
            if (e.key === "Enter" && e.currentTarget.value.trim()) {
              const last = p.steps[p.steps.length - 1]?.actor;
              // Alternate actor and system, as most flows do.
              const actor = last === "system" ? (p.actors[0]?.id ?? "system") : last ? "system" : (p.actors[0]?.id ?? "system");
              p.onChange([...p.steps, { actor, action: e.currentTarget.value.trim() }]);
              e.currentTarget.value = "";
            }
          }}
        />
      </li>
    </ol>
  );
}

function BranchesEditor(p: {
  title: string;
  prefix: string;
  list: Branch[];
  flowLength: number;
  actors: { id: string; name: string }[];
  rejoin?: boolean;
  onChange: (b: Branch[]) => void;
}) {
  const set = (i: number, patch: Partial<Branch>) => p.onChange(p.list.map((b, j) => (j === i ? { ...b, ...patch } : b)));
  const nextId = () => {
    let n = 1;
    while (p.list.some((b) => b.id === `${p.prefix}${n}`)) n++;
    return `${p.prefix}${n}`;
  };
  const steps = () => Array.from({ length: Math.max(1, p.flowLength) }, (_, i) => i + 1);
  return (
    <section class="pj-section">
      <h4>
        {p.title}
        <button type="button" class="pj-link" onClick={() => p.onChange([...p.list, { id: nextId(), at_step: 1, condition: "", steps: [], rejoin: null }])}>
          + Add
        </button>
      </h4>
      <For each={p.list}>
        {(b, i) => (
          <div class="pj-branch">
            <div class="pj-branch-head">
              <b>{b.id}</b>
              at step
              <select value={String(b.at_step)} onChange={(e) => set(i(), { at_step: Number(e.currentTarget.value) })}>
                <For each={steps()}>{(n) => <option value={String(n)}>{n}</option>}</For>
              </select>
              <input class="pj-grow" value={b.condition} placeholder="when…" onChange={(e) => set(i(), { condition: e.currentTarget.value })} />
              <Show when={p.rejoin}>
                rejoins
                <select value={b.rejoin == null ? "" : String(b.rejoin)} onChange={(e) => set(i(), { rejoin: e.currentTarget.value ? Number(e.currentTarget.value) : null })}>
                  <option value="">— ends</option>
                  <For each={steps()}>{(n) => <option value={String(n)}>{n}</option>}</For>
                </select>
              </Show>
              <button type="button" class="pj-icon" title="Remove" onClick={() => p.onChange(p.list.filter((_, j) => j !== i()))}>
                ✕
              </button>
            </div>
            <StepsEditor steps={b.steps} actors={p.actors} onChange={(s) => set(i(), { steps: s })} />
          </div>
        )}
      </For>
    </section>
  );
}

/** A diagram file: images shown, the documents' diagram languages drawn,
 * anything else linked. */
function AttachedDiagram(p: { ctx: Ctx; path: string }) {
  const ext = () => p.path.split(".").pop()?.toLowerCase() ?? "";
  const image = () => ["svg", "png", "jpg", "jpeg", "gif", "webp"].includes(ext());
  let host!: HTMLDivElement;
  const [error, setError] = createSignal("");
  createEffect(
    () => p.path,
    (path) => {
      if (image() || !host) return;
      const draw = { usecase: renderUseCase, plot: renderPlot, chart: renderChart }[ext() as "usecase"];
      if (!draw) return;
      void (async () => {
        const res = await p.ctx.sdk.fetch(p.ctx.sdk.client.rawUrl(path));
        if (!res.ok) {
          setError(`Could not read ${path}`);
          return;
        }
        setError("");
        draw(host, await res.text());
      })();
    },
  );
  return (
    <div class="pj-attached">
      <Show when={error()}>
        <p class="pj-error">{error()}</p>
      </Show>
      <Show when={image()}>
        <img src={p.ctx.sdk.client.rawUrl(p.path)} alt={`Diagram ${p.path}`} onError={() => setError(`Could not load ${p.path}`)} />
      </Show>
      <div class="diagram-usecase" ref={(e) => (host = e)} />
      <button type="button" class="pj-link" onClick={() => openPath(p.ctx.sdk, p.path)}>
        Open {p.path}
      </button>
    </div>
  );
}

const NS = "http://www.w3.org/2000/svg";
function el(tag: string, attrs: Record<string, string | number>, parent: Element, text?: string) {
  const e = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
  if (text !== undefined) e.textContent = text;
  parent.append(e);
  return e;
}

/** The main flow top to bottom; branches to the right, with their
 * condition, and dashed back to where they rejoin. */
function ActivityDiagram(p: { uc: UseCase; actorName: (id: string) => string }) {
  let host!: HTMLDivElement;
  const [, setTick] = createSignal(0);
  createEffect(
    () => JSON.stringify([p.uc.flow, p.uc.alternative_flows, p.uc.extensions]),
    () => {
      draw();
      setTick((t) => t + 1);
    },
  );
  const draw = () => {
    if (!host) return;
    host.replaceChildren();
    const flow = p.uc.flow ?? [];
    if (!flow.length) {
      host.textContent = "Add steps to see the flow.";
      return;
    }
    const branches = [...(p.uc.alternative_flows ?? []).map((b) => ({ ...b, alt: true })), ...(p.uc.extensions ?? []).map((b) => ({ ...b, alt: false }))];
    const BW = 230, BH = 46, GAP = 26, X = 30, BX = X + BW + 150;
    const y0 = 40;
    const yOf = (i: number) => y0 + 30 + i * (BH + GAP);
    const branchH = branches.reduce((h, b) => h + Math.max(1, b.steps.length) * (BH + 10) + 50, 0);
    const H = Math.max(yOf(flow.length) + 40, y0 + branchH + 20);
    const W = branches.length ? BX + BW + 20 : X + BW + 40;
    const svg = el("svg", { viewBox: `0 0 ${W} ${H}`, class: "pj-activity", style: `max-width:${W}px` }, host);
    const defs = el("defs", {}, svg);
    const m = el("marker", { id: "pj-arrow", viewBox: "0 0 10 10", refX: 9, refY: 5, markerWidth: 8, markerHeight: 8, orient: "auto-start-reverse" }, defs);
    el("path", { d: "M0,0 L10,5 L0,10 Z", class: "pj-act-head" }, m);
    const box = (x: number, y: number, title: string, sub: string, cls = "") => {
      el("rect", { x, y, width: BW, height: BH, rx: 12, class: `pj-act-box ${cls}` }, svg);
      el("text", { x: x + 12, y: y + 18, class: "pj-act-who" }, svg, sub);
      el("text", { x: x + 12, y: y + 35, class: "pj-act-what" }, svg, title.length > 34 ? title.slice(0, 33) + "…" : title);
    };
    const arrow = (x1: number, y1: number, x2: number, y2: number, dashed = false) =>
      el("path", { d: `M${x1},${y1} L${x2},${y2}`, class: `pj-act-line${dashed ? " dashed" : ""}`, "marker-end": "url(#pj-arrow)" }, svg);
    // Start and end.
    el("circle", { cx: X + BW / 2, cy: y0, r: 9, class: "pj-act-start" }, svg);
    arrow(X + BW / 2, y0 + 9, X + BW / 2, yOf(0) - 1);
    flow.forEach((s, i) => {
      box(X, yOf(i), `${i + 1}. ${s.action}`, p.actorName(s.actor));
      if (i < flow.length - 1) arrow(X + BW / 2, yOf(i) + BH, X + BW / 2, yOf(i + 1) - 1);
    });
    const endY = yOf(flow.length) + 4;
    arrow(X + BW / 2, yOf(flow.length - 1) + BH, X + BW / 2, endY - 11);
    el("circle", { cx: X + BW / 2, cy: endY, r: 10, class: "pj-act-end-ring" }, svg);
    el("circle", { cx: X + BW / 2, cy: endY, r: 6, class: "pj-act-start" }, svg);
    // Branches.
    let by = y0;
    for (const b of branches) {
      const from = Math.min(Math.max(b.at_step, 1), flow.length) - 1;
      const fy = yOf(from) + BH / 2;
      el("text", { x: BX, y: by + 12, class: "pj-act-cond" }, svg, `${b.id}: ${b.condition || "(condition)"}`);
      const steps = b.steps.length ? b.steps : [{ actor: "", action: "…" }];
      steps.forEach((s, i) => {
        const y = by + 22 + i * (BH + 10);
        box(BX, y, s.action, s.actor ? p.actorName(s.actor) : "", b.alt ? "alt" : "ext");
        if (i === 0) {
          el("path", { d: `M${X + BW},${fy} C${X + BW + 70},${fy} ${BX - 70},${y + BH / 2} ${BX},${y + BH / 2}`, class: "pj-act-line", "marker-end": "url(#pj-arrow)" }, svg);
        }
        if (i > 0) arrow(BX + BW / 2, y - 10, BX + BW / 2, y - 1);
      });
      const lastY = by + 22 + (steps.length - 1) * (BH + 10) + BH / 2;
      if (b.rejoin) {
        const ty = yOf(Math.min(b.rejoin, flow.length) - 1) + BH / 2;
        el("path", { d: `M${BX},${lastY + 8} C${BX - 70},${lastY + 8} ${X + BW + 70},${ty} ${X + BW},${ty}`, class: "pj-act-line dashed", "marker-end": "url(#pj-arrow)" }, svg);
      }
      by += steps.length * (BH + 10) + 50;
    }
  };
  return <div class="pj-activity-host" ref={(e) => ((host = e), requestAnimationFrame(draw))} />;
}
