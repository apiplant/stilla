// Code highlighting with Shiki (doc 07), and diagrams drawn from code
// blocks (Mermaid, and diagrams.ts: plot, chart, usecase). Shiki runs in a
// ProseMirror decoration plugin, so code stays editable text; a diagram is
// drawn under its block, and the block's text is folded away while the
// cursor is elsewhere (click the diagram to edit it).

import { Extension } from "@tiptap/core";
import { Plugin, PluginKey, TextSelection } from "@tiptap/pm/state";
import { Decoration, DecorationSet, type EditorView } from "@tiptap/pm/view";
import { DIAGRAM_LANGUAGES, renderChart, renderPlot, renderUseCase } from "./diagrams";
import type { BundledLanguage, HighlighterCore } from "shiki";
import { createHighlighterCore } from "shiki/core";
import { createOnigurumaEngine } from "shiki/engine/oniguruma";

const key = new PluginKey<DecorationSet>("shiki");
const foldKey = new PluginKey<DecorationSet>("diagramFold");

const isDiagram = (language: string) => (DIAGRAM_LANGUAGES as readonly string[]).includes(language);

function hash(s: string) {
  let h = 0;
  for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) | 0;
  return (h >>> 0).toString(36);
}

/** The code block a diagram widget belongs to (it sits right after it). */
function blockOf(view: EditorView, el: HTMLElement) {
  let at: number;
  try {
    at = view.posAtDOM(el, 0);
  } catch {
    return undefined;
  }
  const node = view.state.doc.resolve(at).nodeBefore;
  if (!node || node.type.name !== "codeBlock") return undefined;
  return { from: at - node.nodeSize, node };
}

function drawDiagram(view: EditorView, el: HTMLElement, language: string, code: string) {
  const edit = (next: string) => {
    const block = blockOf(view, el);
    if (!block || block.node.textContent === next) return;
    const start = block.from + 1, end = block.from + block.node.nodeSize - 1;
    view.dispatch(view.state.tr.replaceWith(start, end, view.state.schema.text(next)));
  };
  if (language === "mermaid") void drawMermaid(el, code);
  else if (language === "plot") renderPlot(el, code, edit);
  else if (language === "chart") renderChart(el, code);
  else if (language === "usecase") renderUseCase(el, code);
}
const THEME = "github-light";

// The grammars the editor offers (blocks.ts) as explicit imports: the full
// `shiki` bundle would ship a chunk for every language Shiki knows.
const LANGS = [
  import("shiki/langs/bash.mjs"),
  import("shiki/langs/c.mjs"),
  import("shiki/langs/cpp.mjs"),
  import("shiki/langs/csharp.mjs"),
  import("shiki/langs/css.mjs"),
  import("shiki/langs/diff.mjs"),
  import("shiki/langs/dockerfile.mjs"),
  import("shiki/langs/go.mjs"),
  import("shiki/langs/graphql.mjs"),
  import("shiki/langs/html.mjs"),
  import("shiki/langs/java.mjs"),
  import("shiki/langs/javascript.mjs"),
  import("shiki/langs/json.mjs"),
  import("shiki/langs/jsonc.mjs"),
  import("shiki/langs/jsx.mjs"),
  import("shiki/langs/kotlin.mjs"),
  import("shiki/langs/lua.mjs"),
  import("shiki/langs/markdown.mjs"),
  import("shiki/langs/php.mjs"),
  import("shiki/langs/powershell.mjs"),
  import("shiki/langs/python.mjs"),
  import("shiki/langs/ruby.mjs"),
  import("shiki/langs/rust.mjs"),
  import("shiki/langs/scss.mjs"),
  import("shiki/langs/shell.mjs"),
  import("shiki/langs/sql.mjs"),
  import("shiki/langs/swift.mjs"),
  import("shiki/langs/toml.mjs"),
  import("shiki/langs/tsx.mjs"),
  import("shiki/langs/typescript.mjs"),
  import("shiki/langs/xml.mjs"),
  import("shiki/langs/yaml.mjs"),
];

let highlighter: Promise<HighlighterCore> | undefined;
function getHighlighter(): Promise<HighlighterCore> {
  highlighter ??= createHighlighterCore({
    themes: [import("shiki/themes/github-light.mjs")],
    langs: LANGS,
    engine: createOnigurumaEngine(import("shiki/wasm")),
  });
  return highlighter;
}

let mermaidApi: Promise<{ render: (id: string, code: string) => Promise<{ svg: string }> }> | undefined;
function getMermaid() {
  mermaidApi ??= import("mermaid").then((mod) => {
    const mermaid = mod.default;
    mermaid.initialize({ startOnLoad: false, securityLevel: "strict", theme: "default" });
    return mermaid;
  });
  return mermaidApi;
}

let diagram = 0;
const rendered = new Map<string, string>();

async function drawMermaid(el: HTMLElement, code: string) {
  if (rendered.has(code)) {
    el.innerHTML = rendered.get(code)!;
    return;
  }
  try {
    const mermaid = await getMermaid();
    const { svg } = await mermaid.render(`mermaid-${++diagram}`, code);
    rendered.set(code, svg);
    el.innerHTML = svg;
  } catch (e) {
    el.textContent = `Mermaid: ${e instanceof Error ? e.message : String(e)}`;
  }
}

interface CodeBlock {
  /** Start of the code text (after the opening token). */
  from: number;
  to: number;
  language: string;
  code: string;
  /** Position after the whole block, for the diagram. */
  after: number;
}

/** Shiki highlighting for code blocks, and a Mermaid preview under each
 * `mermaid` block. Recomputed after a short pause so typing stays smooth. */
export function CodeHighlighting() {
  return Extension.create({
    name: "codeHighlighting",
    addProseMirrorPlugins() {
      return [
        // Fold a diagram's text away unless the cursor is in it.
        new Plugin({
          key: foldKey,
          props: {
            decorations: (state) => {
              const { from, to } = state.selection;
              const folds: Decoration[] = [];
              state.doc.descendants((node, pos) => {
                if (node.type.name !== "codeBlock") return true;
                const language = ((node.attrs.language as string) ?? "").trim();
                if (isDiagram(language) && node.textContent.trim()) {
                  const inside = from >= pos && to <= pos + node.nodeSize;
                  folds.push(Decoration.node(pos, pos + node.nodeSize, { class: inside ? "diagram-source" : "diagram-source diagram-folded" }));
                }
                return false;
              });
              return DecorationSet.create(state.doc, folds);
            },
          },
        }),
        new Plugin<DecorationSet>({
          key,
          state: {
            init: () => DecorationSet.empty,
            apply(tr, old) {
              const meta = tr.getMeta(key);
              if (meta) return meta as DecorationSet;
              // Keep what is drawn until the new drawing is ready.
              return old.map(tr.mapping, tr.doc);
            },
          },
          props: {
            decorations: (state) => key.getState(state) ?? DecorationSet.empty,
          },
          view: (view) => {
            let timer: ReturnType<typeof setTimeout> | undefined;
            let generation = 0;
            let destroyed = false;

            const run = async () => {
              const mine = ++generation;
              const blocks: CodeBlock[] = [];
              view.state.doc.descendants((node, pos) => {
                if (node.type.name !== "codeBlock") return true;
                const language = ((node.attrs.language as string) ?? "").trim();
                if (language && language !== "text") {
                  blocks.push({
                    from: pos + 1,
                    to: pos + 1 + node.content.size,
                    language,
                    code: node.textContent,
                    after: pos + node.nodeSize,
                  });
                }
                return false;
              });

              const decorations: Decoration[] = [];
              const jobs = blocks.filter((b) => !isDiagram(b.language));
              if (jobs.length) {
                try {
                  const hl = await getHighlighter();
                  for (const job of jobs) {
                    let tokens;
                    try {
                      tokens = hl.codeToTokens(job.code, {
                        lang: job.language as BundledLanguage,
                        theme: THEME,
                      }).tokens;
                    } catch {
                      continue;
                    }
                    let offset = 0;
                    for (const line of tokens) {
                      if (offset > 0) offset += 1; // the newline between lines
                      for (const token of line) {
                        const length = token.content.length;
                        if (length && offset < job.code.length) {
                          const start = job.from + offset;
                          const end = Math.min(start + length, job.to);
                          const css = [
                            token.color ? `color:${token.color}` : "",
                            token.fontStyle && token.fontStyle & 1 ? "font-style:italic" : "",
                            token.fontStyle && token.fontStyle & 2 ? "font-weight:bold" : "",
                            token.fontStyle && token.fontStyle & 4 ? "text-decoration:underline" : "",
                          ]
                            .filter(Boolean)
                            .join(";");
                          if (css && end > start) {
                            decorations.push(Decoration.inline(start, end, { style: css }));
                          }
                        }
                        offset += length;
                      }
                    }
                  }
                } catch {
                  // Shiki could not load: plain code is still correct.
                }
              }

              for (const block of blocks.filter((b) => isDiagram(b.language))) {
                // Keyed by content: an unchanged diagram is not redrawn.
                decorations.push(
                  Decoration.widget(
                    block.after,
                    (view) => {
                      const el = document.createElement("div");
                      el.className = `diagram-preview diagram-${block.language}`;
                      el.contentEditable = "false";
                      drawDiagram(view, el, block.language, block.code);
                      // Click (outside the plot's own controls) to edit the text.
                      el.addEventListener("click", (e) => {
                        if ((e.target as HTMLElement).closest("input, .plot-svg")) return;
                        const found = blockOf(view, el);
                        if (!found) return;
                        const end = found.from + found.node.nodeSize - 1;
                        view.dispatch(view.state.tr.setSelection(TextSelection.create(view.state.doc, end)).scrollIntoView());
                        view.focus();
                      });
                      return el;
                    },
                    { side: 1, key: `${block.language}-${hash(block.code)}`, ignoreSelection: true, stopEvent: () => true },
                  ),
                );
              }

              if (destroyed || mine !== generation) return;
              view.dispatch(view.state.tr.setMeta(key, DecorationSet.create(view.state.doc, decorations)));
            };

            const schedule = () => {
              clearTimeout(timer);
              timer = setTimeout(() => void run(), 150);
            };
            schedule();
            return {
              update: (v, previous) => {
                if (v.state.doc !== previous.doc) schedule();
              },
              destroy: () => {
                destroyed = true;
                clearTimeout(timer);
              },
            };
          },
        }),
      ];
    },
  });
}
