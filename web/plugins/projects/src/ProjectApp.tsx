// The projects app (doc 09): a tree of products on the left; requirements,
// use cases, actors, the use case diagram and the traceability matrix on
// the right.

import { For, Match, Show, Switch, createMemo, createSignal, onCleanup } from "solid-js";
import type { AppProps } from "@stilla/sdk";
import { live, openPath } from "../../shared/live";
import { ActorsView, DiagramView, MatrixView, ProductView } from "./Views";
import { RequirementsView } from "./Requirements";
import { UseCasesView } from "./UseCases";
import { products, type Issues, type Project } from "./types";

export type View = "overview" | "requirements" | "use-cases" | "actors" | "diagram" | "matrix";

export interface Ctx {
  project: () => Project;
  issues: () => Issues;
  run: (ops: unknown | unknown[]) => Promise<{ code?: string | null }[]>;
  post: (route: string, body: unknown) => Promise<unknown>;
  path: string;
  sdk: AppProps["sdk"];
  open: (product: string, view: View, item?: string) => void;
}

const VIEWS: [View, string][] = [
  ["overview", "Overview"],
  ["requirements", "Requirements"],
  ["use-cases", "Use cases"],
  ["actors", "Actors"],
  ["diagram", "Diagram"],
  ["matrix", "Traceability"],
];

export function ProjectApp(props: AppProps) {
  const [issues, setIssues] = createSignal<Issues>({});
  // Live card states ride along with every response.
  const data = live<Project>(props.sdk, "projects", "project", () => props.path, (b) => setIssues((b.issues as Issues) ?? {}));
  const [error, setError] = createSignal("");
  const [product, setProduct] = createSignal<string>();
  const [view, setView] = createSignal<View>("requirements");
  const [item, setItem] = createSignal<string>();
  const [adding, setAdding] = createSignal<string>();

  const project = () => data.data()!;
  // A linked board changed (a card moved): fresh issue states.
  let boardTimer: ReturnType<typeof setTimeout> | undefined;
  const stopBoards = props.sdk.client.events((e) => {
    const p = "path" in e ? e.path : e.to;
    if (!/\.kanban(\/|$)/.test(p)) return;
    clearTimeout(boardTimer);
    boardTimer = setTimeout(() => void data.reload(), 300);
  });
  onCleanup(() => (stopBoards(), clearTimeout(boardTimer)));
  const current = () => product() ?? project()?.product.key;

  const fail = (e: unknown) => {
    setError(e instanceof Error ? e.message : String(e));
    setTimeout(() => setError(""), 5000);
  };
  const run = async (ops: unknown | unknown[]) => {
    try {
      return (await data.op(ops)) as { code?: string | null }[];
    } catch (e) {
      fail(e);
      return [];
    }
  };
  const post = async (route: string, body: unknown) => {
    try {
      const res = await props.sdk.fetch(`/p/projects/${route}?path=${encodeURIComponent(props.path)}`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(body),
      });
      const out = await res.json();
      if (!res.ok) throw new Error(out?.error ?? res.statusText);
      await data.reload();
      return out;
    } catch (e) {
      fail(e);
      return undefined;
    }
  };
  const ctx: Ctx = {
    project,
    issues,
    run,
    post,
    path: props.path,
    sdk: props.sdk,
    open: (p, v, i) => {
      setProduct(p);
      setView(v);
      setItem(i);
    },
  };

  const tree = createMemo(() => (project() ? products(project().product) : []));

  return (
    <div class="pj-app">
      <Show when={project()} fallback={<p class="pj-muted pj-pad">{data.error() || "Loading project…"}</p>}>
        <nav class="pj-tree" aria-label="Products">
          <For each={tree()}>
            {(t) => (
              <div class="pj-node" style={{ "padding-left": `${t.depth * 14 + 8}px` }}>
                <button
                  type="button"
                  class={["pj-node-name", { on: current() === t.path }]}
                  onClick={() => {
                    setProduct(t.path);
                    setItem(undefined);
                  }}
                >
                  <span class="pj-key">{t.product.key}</span> {t.product.name}
                </button>
                <button type="button" class="pj-icon" title="Add a sub-product" onClick={() => setAdding(t.path)}>
                  +
                </button>
              </div>
            )}
          </For>
          <Show when={adding()}>
            {(parent) => (
              <form
                class="pj-add-product"
                onSubmit={async (e) => {
                  e.preventDefault();
                  const f = new FormData(e.currentTarget);
                  const out = await run({ op: "add_product", parent: parent(), key: String(f.get("key")), name: String(f.get("name")) });
                  setAdding(undefined);
                  if (out[0]?.code) setProduct(out[0].code);
                }}
              >
                <div class="pj-muted">New product under {parent()}</div>
                <input name="key" placeholder="KEY" required pattern="[A-Za-z0-9]{1,16}" ref={(el) => requestAnimationFrame(() => el.focus())} />
                <input name="name" placeholder="Name" />
                <div class="pj-row">
                  <button type="submit">Add</button>
                  <button type="button" onClick={() => setAdding(undefined)}>Cancel</button>
                </div>
              </form>
            )}
          </Show>
          <div class="pj-tree-foot">
            <a class="pj-link" href={`/p/projects/export?path=${encodeURIComponent(props.path)}&format=md`} download>
              Export SRS (.md)
            </a>
            <a class="pj-link" href={`/p/projects/export?path=${encodeURIComponent(props.path)}&format=html`} target="_blank" rel="noopener">
              Printable SRS (PDF)
            </a>
            <a class="pj-link" href={`/p/projects/export?path=${encodeURIComponent(props.path)}&format=csv`} download>
              Requirements (.csv)
            </a>
            <button
              type="button"
              class="pj-link pj-left"
              title="A document next to the project, to annotate and share"
              onClick={async () => {
                const out = (await post("snapshot", {})) as { path?: string } | undefined;
                if (out?.path) openPath(props.sdk, out.path);
              }}
            >
              Save SRS as a document
            </button>
          </div>
        </nav>
        <section class="pj-main">
          <header class="pj-tabs">
            <For each={VIEWS}>
              {([v, label]) => (
                <button type="button" class={{ on: view() === v }} onClick={() => (setView(v), setItem(undefined))}>
                  {label}
                </button>
              )}
            </For>
            <span class={["pj-sync", { saving: data.saving() }]}>{data.saving() ? "Saving…" : ""}</span>
          </header>
          <Show when={error()}>
            <p class="pj-error">{error()}</p>
          </Show>
          <div class="pj-body">
            <Switch>
              <Match when={view() === "overview"}>
                <ProductView ctx={ctx} path={current()!} />
              </Match>
              <Match when={view() === "requirements"}>
                <RequirementsView ctx={ctx} path={current()!} selected={item()} select={setItem} />
              </Match>
              <Match when={view() === "use-cases"}>
                <UseCasesView ctx={ctx} path={current()!} selected={item()} select={setItem} />
              </Match>
              <Match when={view() === "actors"}>
                <ActorsView ctx={ctx} path={current()!} />
              </Match>
              <Match when={view() === "diagram"}>
                <DiagramView ctx={ctx} path={current()!} />
              </Match>
              <Match when={view() === "matrix"}>
                <MatrixView ctx={ctx} path={current()!} />
              </Match>
            </Switch>
          </div>
        </section>
      </Show>
    </div>
  );
}
