// Mirrors crates/plugins/projects/src/model.rs.

export interface Actor {
  id: string;
  name: string;
  kind: string;
  persona?: string | null;
}
export interface Requirement {
  code: string;
  title: string;
  type: string;
  priority: string;
  status: string;
  description?: string;
  acceptance?: string[];
  rationale?: string;
  source?: string;
  issues?: string[];
  tags?: string[];
  children?: Requirement[];
}
export interface Step {
  actor: string;
  action: string;
}
export interface Branch {
  id: string;
  at_step: number;
  condition: string;
  steps: Step[];
  rejoin?: number | null;
}
export interface UseCase {
  code: string;
  title: string;
  actors: string[];
  goal?: string;
  preconditions?: string[];
  flow?: Step[];
  alternative_flows?: Branch[];
  extensions?: Branch[];
  postconditions?: string[];
  requirements?: string[];
  includes?: string[];
  extends?: string[];
  diagram?: { kind?: string; path?: string; auto?: boolean } | null;
}
export interface Product {
  key: string;
  name: string;
  description?: string;
  actors?: Actor[];
  board?: string | null;
  counters: Record<string, number>;
  requirements: Requirement[];
  use_cases: UseCase[];
  products?: Product[];
}
export interface Sync {
  enabled: boolean;
  done: string;
  reopened: string;
  from: string[];
}
export const DEFAULT_SYNC: Sync = { enabled: true, done: "implemented", reopened: "approved", from: ["draft", "review", "approved"] };
export interface Project {
  stilla: string;
  id: string;
  product: Product;
  sync?: Sync | null;
}
export interface CardState {
  id: string;
  title: string;
  column: string;
  column_name: string;
  done: boolean;
  archived: boolean;
  board: string;
}
/** Live card states by board ref, then card id. */
export type Issues = Record<string, Record<string, CardState>>;

export const TYPES = ["functional", "quality", "performance", "constraint"] as const;
export const PRIORITIES = ["mandatory", "desirable", "optional"] as const;
export const STATUSES = ["draft", "review", "approved", "implemented", "verified", "rejected"] as const;

/** Every product with its key path, depth first. */
export function products(root: Product, prefix = ""): { path: string; product: Product; depth: number }[] {
  const path = prefix ? `${prefix}.${root.key}` : root.key;
  const depth = prefix ? prefix.split(".").length : 0;
  return [{ path, product: root, depth }, ...(root.products ?? []).flatMap((c) => products(c, path))];
}

export function productAt(root: Product, path: string): Product | undefined {
  return products(root).find((p) => p.path === path)?.product;
}

/** Requirements depth first, with depth and parent code. */
export function flatReqs(list: Requirement[], depth = 0, parent?: string): { r: Requirement; depth: number; parent?: string }[] {
  return list.flatMap((r) => [{ r, depth, parent }, ...flatReqs(r.children ?? [], depth + 1, r.code)]);
}

/** Actors usable in a product: its own and its ancestors'. */
export function actorsFor(root: Product, path: string): Actor[] {
  const keys = path.split(".");
  const out = new Map<string, Actor>();
  let p: Product | undefined = root;
  for (const a of root.actors ?? []) out.set(a.id, a);
  for (const k of keys.slice(1)) {
    p = p?.products?.find((c) => c.key === k);
    for (const a of p?.actors ?? []) out.set(a.id, a);
  }
  return [...out.values()];
}

/** The board new issues go to: the product's, else the nearest ancestor's. */
export function boardFor(root: Product, path: string): string | undefined {
  let best = root.board ?? undefined;
  let p: Product | undefined = root;
  for (const k of path.split(".").slice(1)) {
    p = p?.products?.find((c) => c.key === k);
    if (p?.board) best = p.board;
  }
  return best;
}
