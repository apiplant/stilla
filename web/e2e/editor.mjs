// Doc 07 editor features in a browser: math edited in place (no prompts),
// $…$, bookmarks asked for inline, plot / chart / use case / class
// diagrams saved as fenced blocks, @dates and @mentions, the Markdown
// source view, page icons, comments, and nothing saved twice. Run through
// tests/e2e/run.sh.
import { chromium } from "playwright-core";
import fs from "node:fs";

const BASE = process.env.BASE ?? "http://127.0.0.1:8650";
const DATA = process.env.DATA_DIR;
const b = await chromium.launch({ executablePath: process.env.CHROME });
const errors = [];
let failed = false;
const step = async (name, fn) => {
  try {
    await fn();
    console.log(`ok   ${name}`);
  } catch (e) {
    failed = true;
    console.log(`FAIL ${name}: ${process.env.DEBUG ? e.message : e.message.split("\n")[0]}`);
  }
};
const p = await (await b.newContext({ viewport: { width: 1280, height: 900 } })).newPage();
p.on("pageerror", (e) => errors.push(e.message));
p.on("dialog", (d) => {
  errors.push(`dialog: ${d.message()}`);
  void d.dismiss();
});
p.setDefaultTimeout(10_000);
await p.goto(BASE + "/");
await p.click("text=No account yet? Create one");
await p.fill("input[type=email]", `editor-${Date.now()}@example.com`);
await p.fill("input[type=password]", "correct horse battery");
await p.click("button[type=submit]");
await p.waitForSelector(".folder");

const name = `Features-${Date.now()}.md`;
// A Markdown file, opened in the editor.
const ws = await p.evaluate(() => localStorage.getItem("stilla.workspace"));
const put = await p.evaluate(
  ([path, ws]) =>
    fetch(`/api/fs/raw?path=${encodeURIComponent(path)}`, {
      method: "PUT",
      headers: { "x-organization": ws, "x-csrf-token": (document.cookie.match(/apiplant_session_csrf=([^;]+)/) ?? [])[1] ?? "" },
      body: "# Features\n",
    }).then((r) => r.status),
  ["/" + name, ws],
);
if (put !== 201) throw new Error(`could not create the document: ${put}`);
await p.goto(`${BASE}/f/${encodeURIComponent(name)}`);
await p.waitForSelector(".doc-body h1");
const file = () => fs.readdirSync(`${DATA}/workspaces`).map((d) => `${DATA}/workspaces/${d}/${name}`).find((f) => fs.existsSync(f));
const disk = () => fs.readFileSync(file(), "utf8");
const saved = async (re, ms = 6000) => {
  const t = Date.now();
  while (Date.now() - t < ms) {
    if (file() && re.test(disk())) return;
    await p.waitForTimeout(200);
  }
  throw new Error(`file lacks ${re}`);
};
const endOfDoc = async () => {
  await p.$eval(".doc-page", (h) => h.__stillaEditor.commands.focus("end"));
  // TipTap focuses on the next frame: type once it has.
  await p.waitForSelector(".ProseMirror-focused");
};
// "/" then the first word of the item, then the item by its exact title.
const slash = async (title) => {
  await endOfDoc();
  await p.keyboard.press("Enter");
  await p.keyboard.type("/" + title.split(" ")[0].toLowerCase(), { delay: 20 });
  await p.waitForSelector(".suggest-item");
  const i = await p.$$eval(".suggest-item", (items, t) => items.findIndex((it) => it.querySelector(".suggest-text")?.firstChild?.textContent === t), title);
  if (i < 0) throw new Error(`no menu item ${title}`);
  await p.click(`.suggest-item >> nth=${i}`);
};
await p.click(".doc-body h1");
await p.keyboard.press("End");
await p.keyboard.press("Enter");
await p.keyboard.type("Start here.");

await step("block math: opens an inline panel, no prompt", async () => {
  await slash("Math");
  await p.waitForSelector(".math-panel textarea", { timeout: 3000 });
  await p.keyboard.type("\\frac{a}{b} + c^2");
  if (!(await p.$(".math-block .katex"))) throw new Error("no live preview");
  await p.keyboard.press("Enter");
  if (await p.$(".math-panel")) throw new Error("panel stayed");
  await saved(/\$\$\n?\\frac\{a\}\{b\} \+ c\^2\n?\$\$/);
});
await step("click a formula edits it in place", async () => {
  await p.click(".math-block");
  await p.waitForSelector(".math-panel textarea");
  await p.keyboard.press("End"); await p.keyboard.type(" + 1");
  await p.keyboard.press("Enter");
  await saved(/c\^2 \+ 1/);
});
await step("inline math via $…$", async () => {
  await endOfDoc(); await p.keyboard.press("Enter");
  await p.keyboard.type("Energy $E=mc^2$ rocks");
  await p.waitForSelector(".math-inline .katex");
  await saved(/Energy \$E=mc\^2\$ rocks/);
});
await step("inline math via slash, Esc on empty removes it", async () => {
  await slash("Inline math");
  await p.waitForSelector(".math-panel textarea");
  await p.keyboard.press("Escape");
  await p.waitForTimeout(300);
  if (await p.$(".math-panel")) throw new Error("panel stayed");
});
await step("bookmark asks for the link inline", async () => {
  await slash("Bookmark");
  await p.waitForSelector(".bookmark-form .bookmark-input", { timeout: 3000 });
  await p.keyboard.type("example.org/page");
  await p.keyboard.press("Enter");
  await p.waitForSelector(".bookmark-card");
  await saved(/https:\/\/example\.org\/page/);
});
for (const [q, lang, sel] of [["Plot", "plot", ".diagram-plot svg path.plot-curve"], ["Chart", "chart", ".diagram-chart svg rect.chart-mark"], ["Use case diagram", "usecase", ".diagram-usecase svg .uml-actor"], ["Class diagram", "mermaid", ".diagram-mermaid svg"]]) {
  await step(`${q} renders and saves as a fenced block`, async () => {
    await slash(q);
    await p.waitForSelector(sel, { timeout: 15000 });
    await saved(new RegExp("```" + lang + "\\n"));
  });
}
await step("diagram source folds when the caret leaves", async () => {
  await endOfDoc(); await p.keyboard.type("x");
  await p.waitForTimeout(300);
  const folded = await p.$$eval("pre.diagram-folded", (l) => l.length);
  if (folded < 4) throw new Error(`folded ${folded}`);
  await p.click(".diagram-usecase", { position: { x: 5, y: 5 } });
  await p.waitForTimeout(200);
  if ((await p.$$eval("pre.diagram-folded", (l) => l.length)) !== folded - 1) throw new Error("click did not unfold");
});
await step("plot slider writes the value back", async () => {
  const slider = await p.$(".plot-param input");
  await slider.evaluate((el) => { el.value = "2.5"; el.dispatchEvent(new Event("input")); el.dispatchEvent(new Event("change")); });
  await saved(/a = 2\.5 in 0\.\.3/);
});
await step("@today becomes a date", async () => {
  await endOfDoc(); await p.keyboard.press("Enter"); await p.keyboard.type("Due @today", { delay: 30 });
  await p.waitForSelector(".suggest-item"); await p.keyboard.press("Enter");
  await p.waitForSelector(".date-mention");
  await saved(/\]\(date:\d{4}-\d\d-\d\d\)/);
});
await step("@mention a member", async () => {
  await p.keyboard.type(" cc @edi", { delay: 30 });
  await p.waitForSelector(".suggest-item"); await p.keyboard.press("Enter");
  await p.waitForSelector(".mention");
  await saved(/\]\(mention:/);
});
await step("markdown source mode round-trips", async () => {
  await p.click('button[title="Edit the Markdown source"]');
  await p.waitForSelector(".source-host .cm-content");
  const src = await p.$eval(".source-host .cm-content", (e) => e.textContent);
  if (!src.includes("```usecase")) throw new Error("source lacks the diagram");
  await p.click(".source-host .cm-content"); await p.keyboard.press("Control+End"); await p.keyboard.type("\n\nFrom source.");
  await p.click('button[title="Back to the rich editor"]');
  await p.waitForSelector(".doc-body >> text=From source.");
  await saved(/From source\./);
});
await step("page icon is stored", async () => {
  const add = await p.$(".doc-icon-row button");
  await add.click();
  const pick = await p.$(".icon-grid button"); await pick.click();
  await p.waitForTimeout(500);
  const j = await p.evaluate((path) => fetch(`/api/fs/meta?path=${encodeURIComponent(path)}`, { headers: { "x-organization": localStorage.getItem("stilla.workspace") ?? "" } }).then((r) => r.json()), "/" + name);
  if (!j.icon) throw new Error("no icon: " + JSON.stringify(j));
});
await step("comments: add, list", async () => {
  await p.click(".doc-body p >> nth=0");
  await p.click('button[title="Comments"]');
  await p.fill(".comments textarea", "Check this");
  await p.click(".comment-submit");
  await p.waitForSelector(".comment-body >> text=Check this");
  await p.reload(); await p.waitForSelector(".doc-body h1");
  await p.click('button[title^="Comments"]');
  await p.waitForSelector(".comment-body >> text=Check this");
});
await step("drag a block by its handle", async () => {
  await p.$eval(".doc-page", (h) => {
    const ed = h.__stillaEditor;
    ed.chain().insertContentAt(ed.state.doc.content.size, [
      { type: "paragraph", content: [{ type: "text", text: "Drag one" }] },
      { type: "paragraph", content: [{ type: "text", text: "Drag two" }] },
      { type: "paragraph", content: [{ type: "text", text: "Drag three" }] },
    ]).run();
  });
  const one = p.locator(".doc-body > p", { hasText: "Drag one" });
  const three = p.locator(".doc-body > p", { hasText: "Drag three" });
  await one.hover();
  const grip = p.locator(".bh-grip");
  await grip.waitFor({ state: "visible" });
  const g = await grip.boundingBox();
  const t = await three.boundingBox();
  await p.mouse.move(g.x + g.width / 2, g.y + g.height / 2);
  await p.mouse.down();
  await p.mouse.move(g.x + 40, g.y + 10, { steps: 4 });
  await p.mouse.move(t.x + 40, t.y + t.height - 2, { steps: 12 });
  await p.mouse.up();
  await saved(/Drag two\n\nDrag three\n\nDrag one/);
});
await step("no duplicated content on disk", async () => {
  await p.goto(BASE + "/"); await p.waitForTimeout(1500);
  const t = disk();
  for (const needle of ["Start here.", "```plot", "From source."]) {
    const n = t.split(needle).length - 1;
    if (n !== 1) throw new Error(`${needle} ×${n}`);
  }
});
await step("no page errors or dialogs", async () => { if (errors.length) throw new Error(errors.join(" | ")); });
await b.close();
console.log(failed ? "\neditor tests FAILED" : "\neditor tests passed");
process.exit(failed ? 1 : 0);
