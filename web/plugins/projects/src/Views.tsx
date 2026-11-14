// Overview (product settings and coverage), actors, the product's use case
// diagram, and the traceability matrix.

import { For, Show, createEffect, createMemo, createSignal } from "solid-js";
import type { StructuralChange, Version } from "@stilla/sdk";
import { renderUseCase } from "../../docs/src/diagrams";
import type { Ctx } from "./ProjectApp";
import { IssueChip, issueState } from "./Requirements";
import { DEFAULT_SYNC, STATUSES, actorsFor, boardFor, flatReqs, productAt, products, type Sync } from "./types";

/** Coverage of a product: requirements covered by a use case. */
export function coverage(ctx: Ctx, path: string) {
  const p = productAt(ctx.project().product, path);
  const reqs = flatReqs(p?.requirements ?? []).map((x) => x.r).filter((r) => r.status !== "rejected");
  const covered = new Set((p?.use_cases ?? []).flatMap((u) => u.requirements ?? []));
  const done = reqs.filter((r) => covered.has(r.code)).length;
  const uncoveredMandatory = reqs.filter((r) => r.priority === "mandatory" && !covered.has(r.code));
  const withIssues = reqs.filter((r) => (r.issues ?? []).length).length;
  const implemented = reqs.filter((r) => r.status === "implemented" || r.status === "verified").length;
  return { total: reqs.length, covered: done, pct: reqs.length ? Math.round((100 * done) / reqs.length) : 0, uncoveredMandatory, withIssues, implemented };
}

export function ProductView(p: { ctx: Ctx; path: string }) {
  const product = () => productAt(p.ctx.project().product, p.path)!;
  const update = (patch: Record<string, unknown>) => p.ctx.run({ op: "update_product", product: p.path, ...patch });
  const c = () => coverage(p.ctx, p.path);
  const inherited = () => (product().board ? undefined : boardFor(p.ctx.project().product, p.path));
  const pending = () => {
    const all = products(p.ctx.project().product).filter((x) => x.path.startsWith(p.path));
    return all.flatMap((x) => flatReqs(x.product.requirements).filter(({ r }) => r.status === "approved" && r.priority === "mandatory" && !(r.issues ?? []).length));
  };
  return (
    <div class="pj-overview">
      <div class="pj-props">
        <label>Name</label>
        <input value={product().name} onChange={(e) => void update({ name: e.currentTarget.value })} />
        <label>Key</label>
        <input value={product().key} class="pj-key-input" onChange={(e) => void update({ key: e.currentTarget.value })} title="Prefixes every code: changing it changes fully-qualified codes" />
        <label>Description</label>
        <textarea rows={3} value={product().description ?? ""} onChange={(e) => void update({ description: e.currentTarget.value })} />
        <label>Issue board</label>
        <div>
          <input
            value={product().board ?? ""}
            placeholder={inherited() ? `Inherited: ${inherited()}` : "/Boards/Product.kanban"}
            onChange={(e) => void update({ board: e.currentTarget.value.trim() })}
          />
          <div class="pj-muted pj-small">A .kanban file; created on the first issue if it does not exist.</div>
        </div>
      </div>
      <div class="pj-stats">
        <div class="pj-stat">
          <b>{c().total}</b>
          <span>requirements</span>
        </div>
        <div class="pj-stat">
          <b>{c().pct}%</b>
          <span>covered by use cases</span>
          <div class="pj-bar">
            <div style={{ width: `${c().pct}%` }} />
          </div>
        </div>
        <div class="pj-stat">
          <b>{c().withIssues}</b>
          <span>with issues</span>
        </div>
        <div class="pj-stat">
          <b>{c().implemented}</b>
          <span>implemented</span>
        </div>
      </div>
      <Show when={c().uncoveredMandatory.length}>
        <div class="pj-warn">
          Mandatory requirements no use case covers:{" "}
          <For each={c().uncoveredMandatory}>
            {(r) => (
              <button type="button" class="pj-uc-chip" onClick={() => p.ctx.open(p.path, "requirements", r.code)}>
                {r.code}
              </button>
            )}
          </For>
        </div>
      </Show>
      <div class="pj-row">
        <button
          type="button"
          class="pj-primary"
          disabled={!pending().length || !boardFor(p.ctx.project().product, p.path)}
          onClick={() => void p.ctx.post("issues", { product: p.path })}
          title="A card for every approved mandatory requirement without one"
        >
          Create issues for {pending().length} approved mandatory requirement{pending().length === 1 ? "" : "s"}
        </button>
      </div>
      <Show when={p.path === p.ctx.project().product.key}>
        <SyncSettings ctx={p.ctx} />
        <Baselines ctx={p.ctx} />
      </Show>
      <Show when={p.path !== p.ctx.project().product.key}>
        <button
          type="button"
          class="pj-danger pj-gap"
          onClick={(e) => {
            const b = e.currentTarget;
            if (b.dataset.armed) {
              void p.ctx.run({ op: "delete_product", product: p.path });
              p.ctx.open(p.ctx.project().product.key, "overview");
            } else {
              b.dataset.armed = "1";
              b.textContent = "Delete it with its requirements and use cases?";
              setTimeout(() => {
                delete b.dataset.armed;
                b.textContent = "Delete product";
              }, 3000);
            }
          }}
        >
          Delete product
        </button>
      </Show>
    </div>
  );
}

/** Baselines (doc 09, doc 16): labelled, pinned versions of the project,
 * compared with now by requirement and use case. */
function Baselines(p: { ctx: Ctx }) {
  const client = p.ctx.sdk.client;
  const [list, setList] = createSignal<Version[]>([]);
  const [name, setName] = createSignal("");
  const [changes, setChanges] = createSignal<{ label: string; items: StructuralChange[] }>();
  const refresh = async () => {
    const r = await client.versions(p.ctx.path).catch(() => ({ versions: [] as Version[] }));
    setList(r.versions.filter((v) => v.pinned && v.label));
  };
  void refresh();
  const save = async () => {
    const label = name().trim() || `Baseline ${list().length + 1}`;
    const r = await client.versions(p.ctx.path);
    const latest = [...r.versions].sort((a, b) => b.seq - a.seq)[0];
    if (!latest) return;
    await client.versionMeta(latest.id, { label, pinned: true });
    setName("");
    await refresh();
  };
  const compare = async (v: Version) => {
    const [then, now] = await Promise.all([client.versionText(v.id), client.read(p.ctx.path).then((r) => r.text())]);
    const items = (await client.structuralDiff(p.ctx.path.split("/").pop() ?? "x.sproj", then, now)) ?? [];
    setChanges({ label: v.label ?? `v${v.seq}`, items });
  };
  return (
    <section class="pj-section pj-baselines">
      <h4>Baselines</h4>
      <div class="pj-row">
        <input placeholder="Baseline name, e.g. v1.0 sign-off" value={name()} onInput={(e) => setName(e.currentTarget.value)} />
        <button type="button" class="pj-primary" onClick={() => void save()}>
          Save baseline
        </button>
      </div>
      <For each={list()}>
        {(v) => (
          <div class="pj-baseline">
            <b>{v.label}</b>
            <span class="pj-muted">
              v{v.seq} · {new Date(v.created_at).toLocaleDateString()}
            </span>
            <button type="button" class="pj-link" onClick={() => void compare(v)}>
              Compare with now
            </button>
          </div>
        )}
      </For>
      <Show when={changes()}>
        {(c) => (
          <div class="pj-changes">
            <div class="pj-muted">
              Since <b>{c().label}</b>: {c().items.length} change{c().items.length === 1 ? "" : "s"}
            </div>
            <For each={c().items}>
              {(it) => (
                <div class={`pj-change ${it.op}`}>
                  <span class="pj-hist-op">{it.op}</span> <span class="pj-code">{it.key}</span> {it.title}
                  <For each={it.details ?? []}>{(d) => <div class="pj-hist-detail">{d}</div>}</For>
                </div>
              )}
            </For>
          </div>
        )}
      </Show>
    </section>
  );
}

/** How requirement status follows its issues (the whole project). */
function SyncSettings(p: { ctx: Ctx }) {
  const sync = () => p.ctx.project().sync ?? DEFAULT_SYNC;
  const set = (patch: Partial<Sync>) => p.ctx.run({ op: "set_sync", ...sync(), ...patch });
  return (
    <section class="pj-section pj-sync-settings">
      <h4>Status from issues</h4>
      <label class="pj-check">
        <input type="checkbox" checked={sync().enabled} onChange={(e) => void set({ enabled: e.currentTarget.checked })} />
        Requirements follow their issues on the board
      </label>
      <Show when={sync().enabled}>
        <div class="pj-props">
          <label>All issues done</label>
          <span>
            set{" "}
            <select value={sync().done} onChange={(e) => void set({ done: e.currentTarget.value })}>
              <For each={STATUSES}>{(s) => <option value={s}>{s}</option>}</For>
            </select>
          </span>
          <label>…when it is</label>
          <div class="pj-chips">
            <For each={STATUSES}>
              {(s) => (
                <button
                  type="button"
                  class={["pj-chip", { on: sync().from.includes(s) }]}
                  onClick={() => void set({ from: sync().from.includes(s) ? sync().from.filter((x) => x !== s) : [...sync().from, s] })}
                >
                  {s}
                </button>
              )}
            </For>
          </div>
          <label>An issue reopens</label>
          <span>
            set{" "}
            <select value={sync().reopened} onChange={(e) => void set({ reopened: e.currentTarget.value })}>
              <For each={STATUSES}>{(s) => <option value={s}>{s}</option>}</For>
            </select>
          </span>
        </div>
      </Show>
    </section>
  );
}

export function ActorsView(p: { ctx: Ctx; path: string }) {
  const own = () => productAt(p.ctx.project().product, p.path)?.actors ?? [];
  const inherited = () => actorsFor(p.ctx.project().product, p.path).filter((a) => !own().some((o) => o.id === a.id));
  const set = (a: { id: string; name: string; kind?: string; persona?: string | null }) => p.ctx.run({ op: "set_actor", product: p.path, ...a });
  return (
    <div class="pj-actors">
      <table class="pj-table">
        <thead>
          <tr>
            <th>Name</th>
            <th>Kind</th>
            <th>Persona</th>
            <th />
          </tr>
        </thead>
        <tbody>
          <For each={own()}>
            {(a) => (
              <tr>
                <td>
                  <input class="pj-inline" value={a.name} onChange={(e) => void set({ id: a.id, name: e.currentTarget.value })} />
                </td>
                <td>
                  <select value={a.kind} onChange={(e) => void set({ id: a.id, name: a.name, kind: e.currentTarget.value })}>
                    <option value="human">human</option>
                    <option value="system">system</option>
                  </select>
                </td>
                <td>
                  <input class="pj-inline" value={a.persona ?? ""} placeholder="Who they are" onChange={(e) => void set({ id: a.id, name: a.name, persona: e.currentTarget.value })} />
                </td>
                <td>
                  <button type="button" class="pj-icon" title="Remove" onClick={() => void p.ctx.run({ op: "delete_actor", product: p.path, id: a.id })}>
                    ✕
                  </button>
                </td>
              </tr>
            )}
          </For>
          <For each={inherited()}>
            {(a) => (
              <tr class="pj-inherited">
                <td>{a.name}</td>
                <td>{a.kind}</td>
                <td class="pj-muted">from a parent product</td>
                <td />
              </tr>
            )}
          </For>
        </tbody>
      </table>
      <form
        class="pj-row"
        onSubmit={(e) => {
          e.preventDefault();
          const f = new FormData(e.currentTarget);
          const name = String(f.get("name") ?? "").trim();
          if (name) void set({ id: "", name, kind: String(f.get("kind")) });
          e.currentTarget.reset();
        }}
      >
        <input name="name" placeholder="New actor" />
        <select name="kind">
          <option value="human">human</option>
          <option value="system">system</option>
        </select>
        <button type="submit">Add</button>
      </form>
    </div>
  );
}

/** The product's use cases as the `usecase` diagram language of documents. */
export function useCaseSource(ctx: Ctx, path: string): string {
  const p = productAt(ctx.project().product, path);
  if (!p) return "";
  const actors = actorsFor(ctx.project().product, path);
  const name = (id: string) => actors.find((a) => a.id === id)?.name ?? id;
  const title = (code: string) => {
    const u = p.use_cases.find((x) => x.code === code);
    return u ? `${u.code} ${u.title}`.replace(/[:\n]/g, " ") : code;
  };
  const used = new Set(p.use_cases.flatMap((u) => u.actors));
  const lines = [`system: ${p.name}`];
  for (const a of actors.filter((a) => used.has(a.id))) lines.push(`actor ${name(a.id)}`);
  for (const u of p.use_cases) {
    for (const a of u.actors) lines.push(`${name(a)} -> ${title(u.code)}`);
    if (!u.actors.length && !(u.includes ?? []).length && !(u.extends ?? []).length) lines.push(`usecase ${title(u.code)}`);
  }
  for (const u of p.use_cases) {
    for (const i of u.includes ?? []) lines.push(`${title(u.code)} ..> ${title(i)} : include`);
    for (const x of u.extends ?? []) lines.push(`${title(u.code)} ..> ${title(x)} : extend`);
  }
  return lines.join("\n");
}

export function DiagramView(p: { ctx: Ctx; path: string }) {
  let host!: HTMLDivElement;
  const source = createMemo(() => useCaseSource(p.ctx, p.path));
  createEffect(source, (src) => {
    if (host) renderUseCase(host, src);
  });
  return (
    <div class="pj-diagram">
      <p class="pj-muted pj-small">
        Drawn from the use cases: actors on each side, «include» and «extend» between cases. Paste the source into a document as a{" "}
        <code>```usecase</code> block to keep a snapshot.
      </p>
      <div class="diagram-usecase" ref={(e) => ((host = e), renderUseCase(e, source()))} />
      <details class="pj-source">
        <summary>Source</summary>
        <pre>{source()}</pre>
      </details>
    </div>
  );
}

/** Requirements × use cases (click a cell to link or unlink) × issues. */
export function MatrixView(p: { ctx: Ctx; path: string }) {
  const product = () => productAt(p.ctx.project().product, p.path);
  const ucs = () => product()?.use_cases ?? [];
  const rows = () => flatReqs(product()?.requirements ?? []);
  const c = () => coverage(p.ctx, p.path);
  const toggle = (uc: string, code: string) => {
    const u = ucs().find((x) => x.code === uc)!;
    const list = u.requirements ?? [];
    void p.ctx.run({
      op: "update_use_case",
      product: p.path,
      code: uc,
      requirements: list.includes(code) ? list.filter((x) => x !== code) : [...list, code],
    });
  };
  return (
    <div class="pj-matrix-wrap">
      <div class="pj-stats">
        <For each={products(p.ctx.project().product).filter((x) => x.path.startsWith(p.path))}>
          {(x) => {
            const cv = () => coverage(p.ctx, x.path);
            return (
              <div class="pj-stat">
                <b>{cv().pct}%</b>
                <span>
                  {x.path} · {cv().covered}/{cv().total} covered
                </span>
                <div class="pj-bar">
                  <div style={{ width: `${cv().pct}%` }} />
                </div>
              </div>
            );
          }}
        </For>
      </div>
      <Show when={rows().length} fallback={<p class="pj-muted">No requirements in {p.path}.</p>}>
        <table class="pj-table pj-matrix">
          <thead>
            <tr>
              <th>Requirement</th>
              <For each={ucs()}>
                {(u) => (
                  <th class="pj-matrix-uc" title={u.title}>
                    <button type="button" class="pj-link" onClick={() => p.ctx.open(p.path, "use-cases", u.code)}>
                      {u.code}
                    </button>
                  </th>
                )}
              </For>
              <th>Issues</th>
            </tr>
          </thead>
          <tbody>
            <For each={rows()}>
              {({ r, depth }) => {
                const uncovered = () => r.priority === "mandatory" && !ucs().some((u) => (u.requirements ?? []).includes(r.code));
                return (
                  <tr class={{ uncovered: uncovered() }}>
                    <td style={{ "padding-left": `${depth * 16 + 6}px` }}>
                      <button type="button" class="pj-link pj-code" onClick={() => p.ctx.open(p.path, "requirements", r.code)}>
                        {r.code}
                      </button>{" "}
                      {r.title}
                      <span class={`pj-badge-s pr-${r.priority}`}>{r.priority[0]!.toUpperCase()}</span>
                    </td>
                    <For each={ucs()}>
                      {(u) => (
                        <td class="pj-cell">
                          <button
                            type="button"
                            class={["pj-cell-btn", { on: (u.requirements ?? []).includes(r.code) }]}
                            aria-label={`${u.code} covers ${r.code}`}
                            onClick={() => toggle(u.code, r.code)}
                          >
                            {(u.requirements ?? []).includes(r.code) ? "✓" : ""}
                          </button>
                        </td>
                      )}
                    </For>
                    <td>
                      <For each={r.issues ?? []}>{(id) => <IssueChip ctx={p.ctx} path={p.path} id={id} />}</For>
                      <Show when={(r.issues ?? []).length && (r.issues ?? []).every((id) => issueState(p.ctx, p.path, id)?.done)}>
                        <span class="pj-ok">✓ done</span>
                      </Show>
                    </td>
                  </tr>
                );
              }}
            </For>
          </tbody>
        </table>
      </Show>
      <Show when={c().uncoveredMandatory.length}>
        <p class="pj-warn">Highlighted rows: mandatory requirements no use case covers.</p>
      </Show>
    </div>
  );
}
