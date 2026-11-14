// Diagrams drawn from a code block's text, so they live in Markdown as
// fenced blocks and stay editable as text:
//
//   ```plot      functions of x on axes, with parameter sliders
//   ```chart     bar / line / area / pie / scatter charts from numbers
//   ```usecase   UML use case diagrams (actors, use cases, include/extend)
//
// (UML class diagrams are Mermaid's `classDiagram`.) Each renderer takes the
// block's text and an `edit` callback that rewrites it (sliders use it).

export const DIAGRAM_LANGUAGES = ["mermaid", "plot", "chart", "usecase"] as const;

const NS = "http://www.w3.org/2000/svg";
const PALETTE = ["#2f6fe4", "#e8590c", "#2b8a3e", "#ae3ec9", "#1098ad", "#c2255c", "#f59f00", "#5f3dc4"];

type Attrs = Record<string, string | number>;
function svg<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Attrs = {}, parent?: Element): SVGElementTagNameMap[K] {
  const el = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, String(v));
  parent?.append(el);
  return el;
}
function text(parent: Element, x: number, y: number, content: string, attrs: Attrs = {}) {
  const t = svg("text", { x, y, ...attrs }, parent);
  t.textContent = content;
  return t;
}
function problem(el: HTMLElement, message: string) {
  const p = document.createElement("div");
  p.className = "diagram-error";
  p.textContent = message;
  el.append(p);
}

// ---------------------------------------------------------------------------
// Expressions: a small, safe parser (no eval). Numbers, x and parameters,
// + - * / ^, implicit multiplication (2x, 3(x+1), 2sin(x)), |x|, and the
// usual functions and constants.

export type Fn = (vars: Record<string, number>) => number;

const FUNCS: Record<string, (...a: number[]) => number> = {
  sin: Math.sin, cos: Math.cos, tan: Math.tan, asin: Math.asin, acos: Math.acos, atan: Math.atan,
  atan2: Math.atan2, sinh: Math.sinh, cosh: Math.cosh, tanh: Math.tanh, exp: Math.exp, ln: Math.log,
  log: (a, b) => (b === undefined ? Math.log10(a) : Math.log(b) / Math.log(a)), log2: Math.log2,
  sqrt: Math.sqrt, cbrt: Math.cbrt, abs: Math.abs, floor: Math.floor, ceil: Math.ceil, round: Math.round,
  sign: Math.sign, min: Math.min, max: Math.max, pow: Math.pow, mod: (a, b) => ((a % b) + b) % b,
  sec: (a) => 1 / Math.cos(a), csc: (a) => 1 / Math.sin(a), cot: (a) => 1 / Math.tan(a),
};
const CONSTS: Record<string, number> = { pi: Math.PI, π: Math.PI, e: Math.E, tau: 2 * Math.PI, inf: Infinity };

type Tok = { k: "num"; v: number } | { k: "id"; v: string } | { k: "op"; v: string };

function tokenize(src: string): Tok[] {
  const out: Tok[] = [];
  let i = 0;
  while (i < src.length) {
    const c = src[i]!;
    if (/\s/.test(c)) { i++; continue; }
    const num = /^(\d+\.?\d*|\.\d+)(e[+-]?\d+)?/i.exec(src.slice(i));
    if (num) { out.push({ k: "num", v: parseFloat(num[0]) }); i += num[0].length; continue; }
    const id = /^[a-zA-Zπ_][a-zA-Z0-9_]*/.exec(src.slice(i));
    if (id) {
      // "xy" or "ax" with single-letter variables: split letters that are
      // not a known name (so 2ax reads as 2·a·x).
      const word = id[0];
      if (word in FUNCS || word in CONSTS || word.length === 1 || /\d|_/.test(word)) out.push({ k: "id", v: word });
      else for (const ch of word) out.push({ k: "id", v: ch });
      i += word.length;
      continue;
    }
    if ("+-*/^(),|·×÷−".includes(c)) {
      out.push({ k: "op", v: c === "·" || c === "×" ? "*" : c === "÷" ? "/" : c === "−" ? "-" : c });
      i++;
      continue;
    }
    throw new Error(`Unexpected “${c}”`);
  }
  return out;
}

export function compile(src: string): Fn {
  const toks = tokenize(src.replace(/\*\*/g, "^"));
  let p = 0;
  const peek = () => toks[p];
  const isOp = (v: string) => peek()?.k === "op" && peek()!.v === v;
  const expect = (v: string) => {
    if (!isOp(v)) throw new Error(`Expected “${v}”`);
    p++;
  };
  // Inside |…| a "|" closes rather than opens, so implicit products stop.
  let absDepth = 0;
  const startsAtom = () => {
    const t = peek();
    if (!t) return false;
    if (t.k !== "op") return true;
    return t.v === "(" || (t.v === "|" && absDepth === 0);
  };

  const expr = (): Fn => {
    let left = term();
    while (isOp("+") || isOp("-")) {
      const op = toks[p++]!.v;
      const a = left, b = term();
      left = op === "+" ? (v) => a(v) + b(v) : (v) => a(v) - b(v);
    }
    return left;
  };
  const term = (): Fn => {
    let left = unary();
    for (;;) {
      if (isOp("*") || isOp("/")) {
        const op = toks[p++]!.v;
        const a = left, b = unary();
        left = op === "*" ? (v) => a(v) * b(v) : (v) => a(v) / b(v);
      } else if (startsAtom()) {
        const a = left, b = power();
        left = (v) => a(v) * b(v);
      } else return left;
    }
  };
  const unary = (): Fn => {
    if (isOp("-")) { p++; const a = unary(); return (v) => -a(v); }
    if (isOp("+")) { p++; return unary(); }
    return power();
  };
  const power = (): Fn => {
    const base = atom();
    if (isOp("^")) {
      p++;
      const exp = unary();
      return (v) => Math.pow(base(v), exp(v));
    }
    return base;
  };
  const atom = (): Fn => {
    const t = peek();
    if (!t) throw new Error("Unexpected end");
    p++;
    if (t.k === "num") { const n = t.v; return () => n; }
    if (t.k === "op" && t.v === "(") { const a = expr(); expect(")"); return a; }
    if (t.k === "op" && t.v === "|") {
      absDepth++;
      const a = expr();
      absDepth--;
      expect("|");
      return (v) => Math.abs(a(v));
    }
    if (t.k === "id") {
      const name = t.v;
      const fn = FUNCS[name];
      if (fn) {
        if (isOp("(")) {
          p++;
          const args: Fn[] = [expr()];
          while (isOp(",")) { p++; args.push(expr()); }
          expect(")");
          return (v) => fn(...args.map((a) => a(v)));
        }
        // sin x, sin 2x: the argument is the next power.
        const arg = power();
        return (v) => fn(arg(v));
      }
      if (name in CONSTS) { const c = CONSTS[name]!; return (v) => (name in v ? v[name]! : c); }
      return (v) => {
        const value = v[name];
        if (value === undefined) throw new Error(`Unknown “${name}”`);
        return value;
      };
    }
    throw new Error(`Unexpected “${t.v}”`);
  };

  const fn = expr();
  if (p < toks.length) throw new Error(`Unexpected “${(toks[p] as { v: unknown }).v}”`);
  return fn;
}

/** A number written as an expression ("2pi", "-3/2"). */
function num(src: string): number {
  return compile(src)({});
}

// ---------------------------------------------------------------------------
// Axes shared by plots and charts

function niceStep(span: number, target: number) {
  const raw = span / Math.max(1, target);
  const mag = Math.pow(10, Math.floor(Math.log10(raw)));
  const n = raw / mag;
  return (n < 1.5 ? 1 : n < 3 ? 2 : n < 7 ? 5 : 10) * mag;
}
function ticks(lo: number, hi: number, target: number) {
  const step = niceStep(hi - lo, target);
  const out: number[] = [];
  for (let v = Math.ceil(lo / step) * step; v <= hi + step * 1e-9; v += step) out.push(Math.abs(v) < step * 1e-9 ? 0 : v);
  return out;
}
function fmt(v: number) {
  if (v === 0) return "0";
  const a = Math.abs(v);
  if (a >= 1e5 || a < 1e-3) return v.toExponential(1).replace("e+", "e");
  return String(+v.toPrecision(4));
}

// ---------------------------------------------------------------------------
// ```plot

interface PlotSpec {
  title: string;
  x: [number, number];
  y?: [number, number];
  params: { name: string; value: number; min: number; max: number; line: number }[];
  fns: { label: string; fn: Fn; color: string }[];
  points: { x: number; y: number; label?: string }[];
}

/** The value of an expression with no variables, if it has none. */
function constant(src: string): number | undefined {
  try {
    const v = num(src);
    return Number.isFinite(v) ? v : undefined;
  } catch {
    return undefined;
  }
}

const RANGE = /^(.+?)\.\.(.+)$/;

function parsePlot(code: string): PlotSpec {
  const spec: PlotSpec = { title: "", x: [-10, 10], params: [], fns: [], points: [] };
  const lines = code.split("\n");
  lines.forEach((raw, line) => {
    const l = raw.replace(/#.*$/, "").trim();
    if (!l) return;
    let m: RegExpExecArray | null;
    if ((m = /^title\s*:\s*(.*)$/i.exec(l))) spec.title = m[1]!;
    else if ((m = /^([xy])\s*:\s*(.+)$/i.exec(l))) {
      const r = RANGE.exec(m[2]!);
      if (!r) throw new Error(`Line ${line + 1}: write a range like ${m[1]}: -5..5`);
      const range: [number, number] = [num(r[1]!), num(r[2]!)];
      if (!(range[1] > range[0])) throw new Error(`Line ${line + 1}: the range must grow`);
      if (m[1]!.toLowerCase() === "x") spec.x = range;
      else spec.y = range;
    } else if ((m = /^points?\s*:\s*(.+)$/i.exec(l))) {
      for (const pm of m[1]!.matchAll(/\(\s*([^,()]+)\s*,\s*([^,()]+)\s*\)(?:\s*"([^"]*)")?/g)) {
        spec.points.push({ x: num(pm[1]!), y: num(pm[2]!), label: pm[3] });
      }
    } else if ((m = /^([a-zA-Z]\w*)\s*=\s*([^=]+?)(?:\s+in\s+(.+))?$/.exec(l)) && !/^y$/i.test(m[1]!) && constant(m[2]!) !== undefined) {
      // A parameter: a = 2 (a slider), optionally "in 0..10".
      const value = constant(m[2]!)!;
      const r = m[3] ? RANGE.exec(m[3]) : null;
      const span = Math.max(1, Math.abs(value) * 2);
      spec.params.push({
        name: m[1]!,
        value,
        min: r ? num(r[1]!) : Math.min(0, value - span),
        max: r ? num(r[2]!) : Math.max(value + span, 1),
        line,
      });
    } else {
      // y = …, f(x) = …, or just an expression in x.
      m = /^(?:([a-zA-Z]\w*)\s*(?:\(\s*x\s*\))?\s*=\s*)?(.+)$/.exec(l)!;
      const label = m[1] ? (m[1] === "y" ? `y = ${m[2]}` : `${m[1]}(x) = ${m[2]}`) : `y = ${m[2]}`;
      try {
        spec.fns.push({ label, fn: compile(m[2]!), color: PALETTE[spec.fns.length % PALETTE.length]! });
      } catch (e) {
        throw new Error(`Line ${line + 1}: ${e instanceof Error ? e.message : e}`);
      }
    }
  });
  return spec;
}

export function renderPlot(el: HTMLElement, code: string, edit?: (code: string) => void) {
  el.replaceChildren();
  let spec: PlotSpec;
  try {
    spec = parsePlot(code);
  } catch (e) {
    return problem(el, `Plot: ${e instanceof Error ? e.message : e}`);
  }
  const W = 640, H = 380, L = 44, R = 14, T = spec.title ? 34 : 14, B = 30;
  const vars: Record<string, number> = Object.fromEntries(spec.params.map((p) => [p.name, p.value]));
  let [x0, x1] = spec.x;
  let y0 = 0, y1 = 0;
  const autoY = () => {
    if (spec.y) return ([y0, y1] = spec.y);
    let lo = Infinity, hi = -Infinity;
    const samples: number[] = [];
    for (const f of spec.fns) {
      for (let i = 0; i <= 200; i++) {
        let y: number;
        try { y = f.fn({ ...vars, x: x0 + ((x1 - x0) * i) / 200 }); } catch { continue; }
        if (Number.isFinite(y)) samples.push(y);
      }
    }
    for (const pt of spec.points) samples.push(pt.y);
    samples.sort((a, b) => a - b);
    if (samples.length) {
      // Ignore the far tails, so an asymptote does not flatten everything.
      lo = samples[Math.floor(samples.length * 0.02)]!;
      hi = samples[Math.ceil(samples.length * 0.98) - 1]!;
    }
    if (!Number.isFinite(lo)) [lo, hi] = [-1, 1];
    if (hi - lo < 1e-9) [lo, hi] = [lo - 1, hi + 1];
    const pad = (hi - lo) * 0.08;
    [y0, y1] = [lo - pad, hi + pad];
  };
  autoY();
  const home = { x0, x1, y0, y1 };

  const root = svg("svg", { viewBox: `0 0 ${W} ${H}`, class: "plot-svg", role: "img" }, el);
  const sx = (x: number) => L + ((x - x0) / (x1 - x0)) * (W - L - R);
  const sy = (y: number) => T + ((y1 - y) / (y1 - y0)) * (H - T - B);
  const ix = (px: number) => x0 + ((px - L) / (W - L - R)) * (x1 - x0);

  const layer = svg("g", {}, root);
  const hover = svg("g", { class: "plot-hover" }, root);
  const draw = () => {
    layer.replaceChildren();
    if (spec.title) text(layer, W / 2, 22, spec.title, { class: "plot-title", "text-anchor": "middle" });
    const clip = `clip-${Math.random().toString(36).slice(2)}`;
    const defs = svg("defs", {}, layer);
    svg("rect", { x: L, y: T, width: W - L - R, height: H - T - B }, svg("clipPath", { id: clip }, defs));
    const grid = svg("g", { class: "plot-grid" }, layer);
    for (const t of ticks(x0, x1, 10)) {
      svg("line", { x1: sx(t), x2: sx(t), y1: T, y2: H - B }, grid);
      text(layer, sx(t), H - B + 16, fmt(t), { class: "plot-tick", "text-anchor": "middle" });
    }
    for (const t of ticks(y0, y1, 7)) {
      svg("line", { x1: L, x2: W - R, y1: sy(t), y2: sy(t) }, grid);
      text(layer, L - 6, sy(t) + 4, fmt(t), { class: "plot-tick", "text-anchor": "end" });
    }
    const axes = svg("g", { class: "plot-axis" }, layer);
    if (x0 <= 0 && x1 >= 0) svg("line", { x1: sx(0), x2: sx(0), y1: T, y2: H - B }, axes);
    if (y0 <= 0 && y1 >= 0) svg("line", { x1: L, x2: W - R, y1: sy(0), y2: sy(0) }, axes);
    svg("rect", { x: L, y: T, width: W - L - R, height: H - T - B, class: "plot-frame" }, layer);
    const curves = svg("g", { "clip-path": `url(#${clip})` }, layer);
    const N = 800;
    for (const f of spec.fns) {
      let d = "";
      let pen = false;
      let prev: number | undefined;
      for (let i = 0; i <= N; i++) {
        const x = x0 + ((x1 - x0) * i) / N;
        let y: number;
        try { y = f.fn({ ...vars, x }); } catch { y = NaN; }
        // Break at gaps and vertical asymptotes.
        const jump = prev !== undefined && Math.abs(y - prev) > (y1 - y0) * 3;
        if (!Number.isFinite(y) || jump) pen = false;
        if (Number.isFinite(y)) {
          const py = Math.max(-1e4, Math.min(1e4, sy(y)));
          d += `${pen ? "L" : "M"}${sx(x).toFixed(2)},${py.toFixed(2)}`;
          pen = true;
        }
        prev = y;
      }
      svg("path", { d, stroke: f.color, class: "plot-curve" }, curves);
    }
    for (const pt of spec.points) {
      svg("circle", { cx: sx(pt.x), cy: sy(pt.y), r: 4, class: "plot-point" }, curves);
      if (pt.label) text(curves, sx(pt.x) + 7, sy(pt.y) - 7, pt.label, { class: "plot-tick" });
    }
  };
  draw();

  // Legend and parameter sliders below the drawing.
  const foot = document.createElement("div");
  foot.className = "plot-foot";
  el.append(foot);
  for (const f of spec.fns) {
    const item = document.createElement("span");
    item.className = "plot-legend";
    item.style.setProperty("--c", f.color);
    item.textContent = f.label;
    foot.append(item);
  }
  for (const p of spec.params) {
    const label = document.createElement("label");
    label.className = "plot-param";
    const name = document.createElement("span");
    const input = document.createElement("input");
    const value = document.createElement("output");
    input.type = "range";
    input.min = String(p.min);
    input.max = String(p.max);
    input.step = String(niceStep(p.max - p.min, 100));
    input.value = String(p.value);
    name.textContent = p.name;
    value.textContent = fmt(p.value);
    input.addEventListener("input", () => {
      vars[p.name] = Number(input.value);
      value.textContent = fmt(Number(input.value));
      if (!spec.y) autoY();
      draw();
    });
    // Released: write the value back into the block's text.
    input.addEventListener("change", () => {
      if (!edit) return;
      const lines = code.split("\n");
      lines[p.line] = lines[p.line]!.replace(/=\s*([^=]+?)(\s+in\s+.+)?$/, (_m, _v, range) => `= ${fmt(Number(input.value))}${range ?? ""}`);
      edit(lines.join("\n"));
    });
    label.append(name, input, value);
    foot.append(label);
  }

  // Pan by dragging, zoom with ctrl/⌘ + wheel or pinch, read values on hover;
  // double-click goes back to the written ranges.
  const toLocal = (e: MouseEvent) => {
    const r = root.getBoundingClientRect();
    return { px: ((e.clientX - r.left) / r.width) * W, py: ((e.clientY - r.top) / r.height) * H };
  };
  let drag: { px: number; py: number; x0: number; x1: number; y0: number; y1: number } | undefined;
  root.addEventListener("pointerdown", (e) => {
    const { px, py } = toLocal(e);
    drag = { px, py, x0, x1, y0, y1 };
    root.setPointerCapture(e.pointerId);
    e.preventDefault();
  });
  root.addEventListener("pointerup", () => (drag = undefined));
  root.addEventListener("pointermove", (e) => {
    const { px, py } = toLocal(e);
    if (drag) {
      const dx = ((px - drag.px) / (W - L - R)) * (drag.x1 - drag.x0);
      const dy = ((py - drag.py) / (H - T - B)) * (drag.y1 - drag.y0);
      [x0, x1, y0, y1] = [drag.x0 - dx, drag.x1 - dx, drag.y0 + dy, drag.y1 + dy];
      draw();
    }
    hover.replaceChildren();
    if (px < L || px > W - R || py < T || py > H - B) return;
    const x = ix(px);
    svg("line", { x1: px, x2: px, y1: T, y2: H - B, class: "plot-cross" }, hover);
    let row = 0;
    for (const f of spec.fns) {
      let y: number;
      try { y = f.fn({ ...vars, x }); } catch { continue; }
      if (!Number.isFinite(y) || y < y0 || y > y1) continue;
      svg("circle", { cx: px, cy: sy(y), r: 4, fill: f.color, class: "plot-dot" }, hover);
      const label = text(hover, px + 8, T + 16 + row++ * 16, `${fmt(y)}`, { class: "plot-readout", fill: f.color });
      if (px > W - 120) { label.setAttribute("x", String(px - 8)); label.setAttribute("text-anchor", "end"); }
    }
    text(hover, px + (px > W - 120 ? -8 : 8), H - B - 6, `x = ${fmt(x)}`, { class: "plot-readout", "text-anchor": px > W - 120 ? "end" : "start" });
  });
  root.addEventListener("pointerleave", () => hover.replaceChildren());
  root.addEventListener(
    "wheel",
    (e) => {
      if (!e.ctrlKey && !e.metaKey) return; // plain scrolling scrolls the page
      e.preventDefault();
      const { px, py } = toLocal(e);
      const k = Math.exp(e.deltaY * 0.002);
      const cx = ix(px), cy = y1 - ((py - T) / (H - T - B)) * (y1 - y0);
      [x0, x1, y0, y1] = [cx + (x0 - cx) * k, cx + (x1 - cx) * k, cy + (y0 - cy) * k, cy + (y1 - cy) * k];
      draw();
    },
    { passive: false },
  );
  root.addEventListener("dblclick", (e) => {
    e.stopPropagation();
    ({ x0, x1, y0, y1 } = home);
    draw();
  });
}

// ---------------------------------------------------------------------------
// ```chart

interface ChartSpec {
  type: "bar" | "hbar" | "line" | "area" | "pie" | "donut" | "scatter";
  title: string;
  labels: string[];
  series: { name: string; values: number[]; color: string }[];
  stacked: boolean;
  unit: string;
}

function parseChart(code: string): ChartSpec {
  const spec: ChartSpec = { type: "bar", title: "", labels: [], series: [], stacked: false, unit: "" };
  const list = (s: string) => s.split(",").map((v) => v.trim()).filter((v) => v !== "");
  code.split("\n").forEach((raw, line) => {
    const l = raw.replace(/(^|\s)#.*$/, "").trim();
    if (!l) return;
    const m = /^([^:]+):\s*(.*)$/.exec(l);
    if (!m) throw new Error(`Line ${line + 1}: write “name: values”`);
    const key = m[1]!.trim(), rest = m[2]!.trim();
    switch (key.toLowerCase()) {
      case "type": {
        const t = rest.toLowerCase();
        if (!["bar", "hbar", "line", "area", "pie", "donut", "scatter"].includes(t)) throw new Error(`Line ${line + 1}: type is bar, hbar, line, area, pie, donut or scatter`);
        spec.type = t as ChartSpec["type"];
        return;
      }
      case "title": spec.title = rest; return;
      case "labels": case "x": spec.labels = list(rest); return;
      case "stacked": spec.stacked = /^(true|yes|1)$/i.test(rest); return;
      case "unit": spec.unit = rest; return;
    }
    const values = list(rest).map((v) => {
      const n = Number(v.replace(/[_\s]/g, ""));
      if (!Number.isFinite(n)) throw new Error(`Line ${line + 1}: “${v}” is not a number`);
      return n;
    });
    spec.series.push({ name: key, values, color: PALETTE[spec.series.length % PALETTE.length]! });
  });
  if (!spec.series.length) throw new Error("add a series, like “Sales: 3, 5, 8”");
  const n = Math.max(...spec.series.map((s) => s.values.length));
  while (spec.labels.length < n) spec.labels.push(String(spec.labels.length + 1));
  return spec;
}

export function renderChart(el: HTMLElement, code: string) {
  el.replaceChildren();
  let spec: ChartSpec;
  try {
    spec = parseChart(code);
  } catch (e) {
    return problem(el, `Chart: ${e instanceof Error ? e.message : e}`);
  }
  const W = 640, H = 340;
  const root = svg("svg", { viewBox: `0 0 ${W} ${H}`, class: "plot-svg chart-svg", role: "img" }, el);
  const tip = document.createElement("div");
  tip.className = "chart-tip";
  el.append(tip);
  const show = (e: MouseEvent, html: string) => {
    tip.innerHTML = html;
    const r = el.getBoundingClientRect();
    tip.style.left = `${e.clientX - r.left + 12}px`;
    tip.style.top = `${e.clientY - r.top + 12}px`;
    tip.style.display = "block";
  };
  const hide = () => (tip.style.display = "none");
  const esc = (s: string) => s.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);
  const val = (v: number) => `${fmt(v)}${spec.unit ? ` ${esc(spec.unit)}` : ""}`;
  const hoverable = (node: SVGElement, html: string) => {
    node.classList.add("chart-mark");
    node.addEventListener("mousemove", (e) => show(e, html));
    node.addEventListener("mouseleave", hide);
  };
  const T = spec.title ? 34 : 14;
  if (spec.title) text(root, W / 2, 22, spec.title, { class: "plot-title", "text-anchor": "middle" });

  if (spec.type === "pie" || spec.type === "donut") {
    const s = spec.series[0]!;
    const total = s.values.reduce((a, b) => a + Math.max(0, b), 0) || 1;
    const cx = W / 2 - 90, cy = T + (H - T) / 2, r = (H - T) / 2 - 12, inner = spec.type === "donut" ? r * 0.58 : 0;
    let a = -Math.PI / 2;
    s.values.forEach((v, i) => {
      const da = (Math.max(0, v) / total) * Math.PI * 2;
      const large = da > Math.PI ? 1 : 0;
      const p = (rad: number, ang: number) => `${cx + rad * Math.cos(ang)},${cy + rad * Math.sin(ang)}`;
      const d = da >= Math.PI * 2 - 1e-9
        ? `M${p(r, 0)}A${r},${r} 0 1 1 ${p(r, Math.PI)}A${r},${r} 0 1 1 ${p(r, 0)}Z`
        : inner
          ? `M${p(r, a)}A${r},${r} 0 ${large} 1 ${p(r, a + da)}L${p(inner, a + da)}A${inner},${inner} 0 ${large} 0 ${p(inner, a)}Z`
          : `M${cx},${cy}L${p(r, a)}A${r},${r} 0 ${large} 1 ${p(r, a + da)}Z`;
      const color = PALETTE[i % PALETTE.length]!;
      hoverable(svg("path", { d, fill: color, class: "chart-slice" }, root), `<b>${esc(spec.labels[i]!)}</b><br>${val(v)} · ${fmt((v / total) * 100)}%`);
      a += da;
    });
    // Legend on the right.
    spec.labels.slice(0, s.values.length).forEach((label, i) => {
      const y = T + 20 + i * 22;
      svg("rect", { x: W / 2 + 60, y: y - 10, width: 12, height: 12, rx: 3, fill: PALETTE[i % PALETTE.length]! }, root);
      text(root, W / 2 + 80, y, `${label} — ${fmt(((s.values[i] ?? 0) / total) * 100)}%`, { class: "plot-tick chart-legend-text" });
    });
    return;
  }

  const horizontal = spec.type === "hbar";
  const legend = spec.series.length > 1 || spec.type === "scatter";
  const L = horizontal ? 90 : 50, R = 14, B = legend ? 50 : 30;
  const n = spec.labels.length;
  const stack = spec.stacked && (spec.type === "bar" || spec.type === "hbar" || spec.type === "area");
  let lo = 0, hi = 0;
  if (spec.type === "scatter") {
    // x values are the labels (numbers), y values are each series.
    lo = Infinity; hi = -Infinity;
  }
  for (let i = 0; i < n; i++) {
    let pos = 0, neg = 0;
    for (const s of spec.series) {
      const v = s.values[i] ?? 0;
      if (stack) { if (v >= 0) pos += v; else neg += v; }
      else { pos = Math.max(pos, v); neg = Math.min(neg, v); }
      if (spec.type === "scatter") { lo = Math.min(lo, v); hi = Math.max(hi, v); }
    }
    if (spec.type !== "scatter") { hi = Math.max(hi, pos); lo = Math.min(lo, neg); }
  }
  if (spec.type === "scatter") { const pad = (hi - lo) * 0.1 || 1; lo -= pad; hi += pad; }
  else if (hi === lo) hi = lo + 1;
  const vt = ticks(lo, hi, 6);
  if (spec.type !== "scatter") { lo = Math.min(lo, vt[0]!); hi = Math.max(hi, vt[vt.length - 1]!); }
  // Value axis, then the band axis.
  const plotW = W - L - R, plotH = H - T - B;
  const v2p = (v: number) => (horizontal ? L + ((v - lo) / (hi - lo)) * plotW : T + ((hi - v) / (hi - lo)) * plotH);
  const grid = svg("g", { class: "plot-grid" }, root);
  for (const t of ticks(lo, hi, 6)) {
    if (horizontal) {
      svg("line", { x1: v2p(t), x2: v2p(t), y1: T, y2: H - B }, grid);
      text(root, v2p(t), H - B + 16, fmt(t), { class: "plot-tick", "text-anchor": "middle" });
    } else {
      svg("line", { x1: L, x2: W - R, y1: v2p(t), y2: v2p(t) }, grid);
      text(root, L - 6, v2p(t) + 4, fmt(t), { class: "plot-tick", "text-anchor": "end" });
    }
  }
  const axis = svg("g", { class: "plot-axis" }, root);
  if (horizontal) svg("line", { x1: v2p(0), x2: v2p(0), y1: T, y2: H - B }, axis);
  else svg("line", { x1: L, x2: W - R, y1: v2p(Math.max(lo, 0)), y2: v2p(Math.max(lo, 0)) }, axis);

  const numericX = spec.type === "scatter" ? spec.labels.map(Number) : [];
  const scatterX = numericX.every(Number.isFinite) && numericX.length ? numericX : spec.labels.map((_, i) => i);
  const sxLo = Math.min(...scatterX), sxHi = Math.max(...scatterX);
  const band = (horizontal ? plotH : plotW) / Math.max(1, n);
  const center = (i: number) =>
    spec.type === "scatter"
      ? L + ((scatterX[i]! - sxLo) / (sxHi - sxLo || 1)) * plotW
      : (horizontal ? T : L) + band * (i + 0.5);
  spec.labels.forEach((label, i) => {
    if (spec.type === "scatter") return;
    if (horizontal) text(root, L - 8, center(i) + 4, label, { class: "plot-tick", "text-anchor": "end" });
    else text(root, center(i), H - B + 16, label, { class: "plot-tick", "text-anchor": "middle" });
  });
  if (spec.type === "scatter") {
    for (const t of ticks(sxLo, sxHi, 8)) {
      const x = L + ((t - sxLo) / (sxHi - sxLo || 1)) * plotW;
      text(root, x, H - B + 16, fmt(t), { class: "plot-tick", "text-anchor": "middle" });
    }
  }

  const k = spec.series.length;
  if (spec.type === "bar" || spec.type === "hbar") {
    const offsets = new Array<number>(n).fill(0), negOffsets = new Array<number>(n).fill(0);
    spec.series.forEach((s, si) => {
      s.values.forEach((v, i) => {
        let a: number, b: number, cross: number, thick: number;
        if (stack) {
          const base = v >= 0 ? offsets[i]! : negOffsets[i]!;
          a = v2p(base); b = v2p(base + v);
          if (v >= 0) offsets[i]! += v; else negOffsets[i]! += v;
          thick = band * 0.62; cross = center(i) - thick / 2;
        } else {
          a = v2p(0); b = v2p(v);
          thick = (band * 0.72) / k; cross = center(i) - (band * 0.72) / 2 + si * thick;
        }
        const rect = horizontal
          ? { x: Math.min(a, b), y: cross, width: Math.abs(b - a), height: Math.max(1, thick - 2) }
          : { x: cross, y: Math.min(a, b), width: Math.max(1, thick - 2), height: Math.abs(b - a) };
        hoverable(svg("rect", { ...rect, rx: 3, fill: s.color }, root), `<b>${esc(spec.labels[i]!)}</b><br>${esc(s.name)}: ${val(v)}`);
      });
    });
  } else {
    const acc = new Array<number>(n).fill(0);
    spec.series.forEach((s) => {
      const pts = s.values.map((v, i) => {
        const base = stack ? acc[i]! : 0;
        if (stack) acc[i]! += v;
        return { x: center(i), y: v2p(base + v), y0: v2p(base), v, i };
      });
      if (spec.type !== "scatter") {
        const line = pts.map((p, j) => `${j ? "L" : "M"}${p.x},${p.y}`).join("");
        if (spec.type === "area") {
          const back = [...pts].reverse().map((p) => `L${p.x},${p.y0}`).join("");
          svg("path", { d: `${line}${back}Z`, fill: s.color, class: "chart-area" }, root);
        }
        svg("path", { d: line, stroke: s.color, class: "plot-curve" }, root);
      }
      for (const p of pts) {
        hoverable(
          svg("circle", { cx: p.x, cy: p.y, r: spec.type === "scatter" ? 5 : 4, fill: s.color, class: "chart-point" }, root),
          `<b>${esc(spec.labels[p.i]!)}</b><br>${esc(s.name)}: ${val(p.v)}`,
        );
      }
    });
  }
  if (legend) {
    let x = L;
    for (const s of spec.series) {
      svg("rect", { x, y: H - 18, width: 12, height: 12, rx: 3, fill: s.color }, root);
      const t = text(root, x + 17, H - 8, s.name, { class: "plot-tick chart-legend-text" });
      x += 30 + s.name.length * 7;
      void t;
    }
  }
}

// ---------------------------------------------------------------------------
// ```usecase
//
//   system: Online shop
//   actor Customer
//   actor Admin
//   Customer -> Browse catalog
//   Customer -> Check out
//   Check out ..> Pay : include
//   Track order ..> Check out : extend
//   Admin -> Manage products
//   Admin --|> Customer          (an actor generalizes another)

interface UseCaseSpec {
  system: string;
  actors: string[];
  cases: string[];
  links: { actor: string; uc: string }[];
  deps: { from: string; to: string; kind: string }[];
  generalizes: { from: string; to: string }[];
}

function parseUseCase(code: string): UseCaseSpec {
  const spec: UseCaseSpec = { system: "", actors: [], cases: [], links: [], deps: [], generalizes: [] };
  const clean = (s: string) => s.trim().replace(/^\((.*)\)$/, "$1").replace(/^"(.*)"$/, "$1").trim();
  const actor = (a: string) => { if (!spec.actors.includes(a)) spec.actors.push(a); };
  const uc = (u: string) => { if (!spec.cases.includes(u)) spec.cases.push(u); };
  code.split("\n").forEach((raw, line) => {
    const l = raw.replace(/(^|\s)#.*$/, "").trim();
    if (!l) return;
    let m: RegExpExecArray | null;
    if ((m = /^system\s*:\s*(.*)$/i.exec(l))) spec.system = m[1]!.trim();
    else if ((m = /^actor\s+(.+)$/i.exec(l))) actor(clean(m[1]!));
    else if ((m = /^(?:usecase|case)\s+(.+)$/i.exec(l))) uc(clean(m[1]!));
    else if ((m = /^(.+?)\s*--\|>\s*(.+)$/.exec(l))) {
      actor(clean(m[1]!)); actor(clean(m[2]!));
      spec.generalizes.push({ from: clean(m[1]!), to: clean(m[2]!) });
    } else if ((m = /^(.+?)\s*\.\.?>\s*(.+?)(?:\s*:\s*(\w+))?$/.exec(l))) {
      const from = clean(m[1]!), to = clean(m[2]!);
      uc(from); uc(to);
      spec.deps.push({ from, to, kind: (m[3] ?? "include").toLowerCase() });
    } else if ((m = /^(.+?)\s*(?:->|--)\s*(.+)$/.exec(l))) {
      const a = clean(m[1]!), u = clean(m[2]!);
      if (spec.cases.includes(a) && !spec.actors.includes(a)) throw new Error(`Line ${line + 1}: “${a}” is a use case; put the actor first`);
      actor(a); uc(u);
      spec.links.push({ actor: a, uc: u });
    } else throw new Error(`Line ${line + 1}: write “Actor -> Use case”, “A ..> B : include” or “actor Name”`);
  });
  if (!spec.actors.length && !spec.cases.length) throw new Error("add an actor and a use case, like “User -> Sign in”");
  return spec;
}

/** Wrap a label into lines of about `width` characters. */
function wrap(label: string, width: number) {
  const lines: string[] = [];
  let cur = "";
  for (const word of label.split(/\s+/)) {
    if (cur && (cur + " " + word).length > width) { lines.push(cur); cur = word; }
    else cur = cur ? `${cur} ${word}` : word;
  }
  if (cur) lines.push(cur);
  return lines;
}

export function renderUseCase(el: HTMLElement, code: string) {
  el.replaceChildren();
  let spec: UseCaseSpec;
  try {
    spec = parseUseCase(code);
  } catch (e) {
    return problem(el, `Use case: ${e instanceof Error ? e.message : e}`);
  }
  // Actors alternate sides (the first on the left). Use cases go in up to
  // three columns: those of left actors, those only reached by include /
  // extend (in the middle, level with what uses them), those of right actors.
  const side = new Map<string, "l" | "r">();
  spec.actors.forEach((a, i) => side.set(a, i % 2 === 0 ? "l" : "r"));
  const kind = new Map<string, 0 | 1 | 2>();
  for (const u of spec.cases) {
    const sides = spec.links.filter((k) => k.uc === u).map((k) => side.get(k.actor));
    kind.set(u, !sides.length ? 1 : sides.every((x) => x === "r") ? 2 : 0);
  }
  const used = ([0, 1, 2] as const).filter((c) => spec.cases.some((u) => kind.get(u) === c));
  const colIndex = new Map(used.map((c, i) => [c, i]));
  const columns = Math.max(1, used.length);

  const UW = 150, UH = 54, GAPX = 56, GAPY = 22, AW = 110, PAD = 26, HEAD = spec.system ? 34 : 14;
  const STEP = UH + GAPY;
  // Rows: the outer columns in order; the middle one next to its partners.
  const row = new Map<string, number>();
  for (const c of [0, 2] as const) spec.cases.filter((u) => kind.get(u) === c).forEach((u, r) => row.set(u, r));
  const middle = spec.cases.filter((u) => kind.get(u) === 1);
  for (let pass = 0; pass < 2; pass++) {
    const wanted = middle.map((u, order) => {
      const partners = spec.deps.flatMap((d) => (d.from === u ? [d.to] : d.to === u ? [d.from] : [])).filter((x) => row.has(x) && x !== u);
      const r = partners.length ? partners.reduce((a, x) => a + row.get(x)!, 0) / partners.length : order;
      return { u, r };
    }).sort((a, b) => a.r - b.r);
    let next = -Infinity;
    for (const w of wanted) {
      const r = Math.max(w.r, next + 1);
      row.set(w.u, r);
      next = r;
    }
  }
  const nRows = Math.max(1, ...[...row.values()].map((r) => r + 1));
  const boxW = PAD * 2 + columns * UW + (columns - 1) * GAPX;
  const boxH = HEAD + PAD + (nRows - 1) * STEP + UH + PAD;
  const anyRight = spec.actors.some((a) => side.get(a) === "r");
  const boxX = AW + 30, boxY = 10;
  const W = boxX + boxW + (anyRight ? 30 + AW : 20);
  const H = boxY + boxH + 10;
  const root = svg("svg", { viewBox: `0 0 ${W} ${H}`, class: "uml-svg", role: "img", style: `max-width:${W}px` }, el);
  const defs = svg("defs", {}, root);
  const marker = (id: string, path: string, fill: string) => {
    const m = svg("marker", { id, viewBox: "0 0 12 12", refX: 11, refY: 6, markerWidth: 12, markerHeight: 12, orient: "auto-start-reverse", markerUnits: "userSpaceOnUse" }, defs);
    svg("path", { d: path, class: fill }, m);
  };
  const uid = Math.random().toString(36).slice(2);
  marker(`open-${uid}`, "M1,1 L11,6 L1,11", "uml-arrow-open");
  marker(`tri-${uid}`, "M1,1 L11,6 L1,11 Z", "uml-arrow-tri");

  svg("rect", { x: boxX, y: boxY, width: boxW, height: boxH, rx: 10, class: "uml-system" }, root);
  if (spec.system) text(root, boxX + boxW / 2, boxY + 22, spec.system, { class: "uml-system-title", "text-anchor": "middle" });

  const pos = new Map<string, { x: number; y: number }>();
  for (const u of spec.cases) {
    const c = colIndex.get(kind.get(u)!)!;
    // A shorter outer column is centered against the tallest.
    const list = spec.cases.filter((x) => kind.get(x) === kind.get(u));
    const offset = kind.get(u) === 1 ? 0 : ((nRows - list.length) * STEP) / 2;
    pos.set(u, {
      x: boxX + PAD + c * (UW + GAPX) + UW / 2,
      y: boxY + HEAD + PAD + offset + row.get(u)! * STEP + UH / 2,
    });
  }

  // Actors: beside the mean height of their use cases, kept apart.
  const actorPos = new Map<string, { x: number; y: number }>();
  for (const s of ["l", "r"] as const) {
    const list = spec.actors.filter((a) => side.get(a) === s);
    const want = list.map((a) => {
      const ys = spec.links.filter((k) => k.actor === a).map((k) => pos.get(k.uc)!.y);
      return { a, y: ys.length ? ys.reduce((p, q) => p + q, 0) / ys.length : boxY + boxH / 2 };
    }).sort((p, q) => p.y - q.y);
    const minGap = 96;
    for (let i = 1; i < want.length; i++) want[i]!.y = Math.max(want[i]!.y, want[i - 1]!.y + minGap);
    const overflow = want.length ? want[want.length - 1]!.y - (H - 56) : 0;
    for (const w of want) {
      w.y = Math.max(46, w.y - Math.max(0, overflow));
      actorPos.set(w.a, { x: s === "l" ? AW / 2 + 10 : boxX + boxW + 30 + AW / 2, y: w.y });
    }
  }

  const ellipseEdge = (c: { x: number; y: number }, toward: { x: number; y: number }) => {
    const dx = toward.x - c.x, dy = toward.y - c.y;
    const t = 1 / Math.sqrt((dx * dx) / ((UW / 2) ** 2) + (dy * dy) / ((UH / 2) ** 2) || 1);
    return { x: c.x + dx * t, y: c.y + dy * t };
  };
  const lines = svg("g", {}, root);
  for (const k of spec.links) {
    const a = actorPos.get(k.actor)!, u = pos.get(k.uc)!;
    const from = { x: a.x + (u.x > a.x ? 22 : -22), y: a.y - 6 };
    const to = ellipseEdge(u, from);
    svg("line", { x1: from.x, y1: from.y, x2: to.x, y2: to.y, class: "uml-assoc" }, lines);
  }
  for (const g of spec.generalizes) {
    const a = actorPos.get(g.from), b = actorPos.get(g.to);
    if (!a || !b) continue;
    const dir = Math.sign(b.y - a.y) || 1;
    svg("line", { x1: a.x, y1: a.y + dir * 46, x2: b.x, y2: b.y - dir * 40, class: "uml-assoc", "marker-end": `url(#tri-${uid})` }, lines);
  }
  for (const d of spec.deps) {
    const a = pos.get(d.from)!, b = pos.get(d.to)!;
    const p = ellipseEdge(a, b), q = ellipseEdge(b, a);
    svg("line", { x1: p.x, y1: p.y, x2: q.x, y2: q.y, class: "uml-dep", "marker-end": `url(#open-${uid})` }, lines);
    const mx = (p.x + q.x) / 2, my = (p.y + q.y) / 2;
    // Beside a steep line, above a flat one.
    if (Math.abs(q.x - p.x) < Math.abs(q.y - p.y)) text(lines, mx + 8, my + 4, `«${d.kind}»`, { class: "uml-stereo" });
    else text(lines, mx, my - 6, `«${d.kind}»`, { class: "uml-stereo", "text-anchor": "middle" });
  }
  for (const [u, c] of pos) {
    svg("ellipse", { cx: c.x, cy: c.y, rx: UW / 2, ry: UH / 2, class: "uml-case" }, root);
    const parts = wrap(u, 20).slice(0, 3);
    parts.forEach((part, i) => text(root, c.x, c.y + 4 + (i - (parts.length - 1) / 2) * 14, part, { class: "uml-label", "text-anchor": "middle" }));
  }
  for (const [a, c] of actorPos) {
    const g = svg("g", { class: "uml-actor" }, root);
    const { x, y } = c; // y: the figure's middle
    svg("circle", { cx: x, cy: y - 30, r: 9 }, g);
    svg("line", { x1: x, y1: y - 21, x2: x, y2: y + 4 }, g);
    svg("line", { x1: x - 16, y1: y - 12, x2: x + 16, y2: y - 12 }, g);
    svg("line", { x1: x, y1: y + 4, x2: x - 13, y2: y + 24 }, g);
    svg("line", { x1: x, y1: y + 4, x2: x + 13, y2: y + 24 }, g);
    wrap(a, 16).slice(0, 2).forEach((part, i) => text(root, x, y + 40 + i * 14, part, { class: "uml-label", "text-anchor": "middle" }));
  }
}

// ---------------------------------------------------------------------------

/** Templates for the slash menu. */
export const TEMPLATES = {
  plot: "title: Waves\nx: -2pi..2pi\na = 1 in 0..3\nf(x) = a sin(x)\ng(x) = cos(2x) / 2\npoints: (0, 0) \"origin\"",
  chart: "type: bar\ntitle: Revenue by quarter\nlabels: Q1, Q2, Q3, Q4\n2025: 12, 18, 15, 22\n2026: 16, 21, 24, 30",
  usecase: "system: Online shop\nactor Customer\nactor Admin\nCustomer -> Browse catalog\nCustomer -> Check out\nCheck out ..> Pay : include\nTrack order ..> Check out : extend\nCustomer -> Track order\nAdmin -> Manage products",
  classDiagram:
    "classDiagram\n    class Order {\n        +UUID id\n        +Date placedAt\n        +total() Money\n    }\n    class Customer {\n        +String name\n        +String email\n    }\n    class LineItem {\n        +int quantity\n        +Money price\n    }\n    class Shape {\n        <<interface>>\n        +area() double\n    }\n    Customer \"1\" --> \"*\" Order : places\n    Order *-- \"1..*\" LineItem\n    Shape <|.. Circle\n    Shape <|.. Square",
};
