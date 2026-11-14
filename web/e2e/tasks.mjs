// M3 in a browser (doc 13 DoD): the ShelfApp example project, an issue
// created on its board from a requirement, the card dragged to Done, and the
// requirement's status following it; boards (file and folder forms), todo
// lists, and structural diffs. Run through tests/e2e/run.sh.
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
    console.log(`FAIL ${name}: ${process.env.DEBUG ? e.stack : e.message.split("\n")[0]}`);
  }
};
const p = await (await b.newContext({ viewport: { width: 1440, height: 900 } })).newPage();
p.on("pageerror", (e) => errors.push(e.message));
p.on("dialog", (d) => {
  errors.push(`dialog: ${d.message()}`);
  void d.dismiss();
});
p.setDefaultTimeout(10_000);
await p.goto(BASE + "/");
await p.click("text=No account yet? Create one");
const email = `tasks-${Date.now()}@example.com`;
await p.fill("input[type=email]", email);
await p.fill("input[type=password]", "correct horse battery");
await p.click("button[type=submit]");
await p.waitForSelector(".folder");

// API calls as the signed-in user.
const call = (method, url, body, raw) =>
  p.evaluate(
    async ([method, url, body, raw]) => {
      const ws = localStorage.getItem("stilla.workspace") ?? "";
      const csrf = (document.cookie.match(/apiplant_session_csrf=([^;]+)/) ?? [])[1] ?? "";
      const res = await fetch(url, {
        method,
        headers: { "x-organization": ws, "x-csrf-token": decodeURIComponent(csrf), ...(raw ? {} : { "content-type": "application/json" }) },
        body: body === undefined ? undefined : raw ? body : JSON.stringify(body),
      });
      const text = await res.text();
      let json;
      try {
        json = JSON.parse(text);
      } catch {
        json = text;
      }
      return { status: res.status, body: json };
    },
    [method, url, body, raw],
  );
const wsDir = () => fs.readdirSync(`${DATA}/workspaces`).map((d) => `${DATA}/workspaces/${d}`).find((d) => fs.existsSync(`${d}/ShelfApp.sproj`) || fs.existsSync(`${d}/Groceries.todo.md`));
const disk = (name) => fs.readFileSync(`${wsDir()}/${name}`, "utf8");
const until = async (what, f, ms = 8000) => {
  const t = Date.now();
  for (;;) {
    try {
      if (await f()) return;
    } catch {}
    if (Date.now() - t > ms) throw new Error(`timed out: ${what}`);
    await p.waitForTimeout(200);
  }
};

await step("the ShelfApp example project opens", async () => {
  const r = await call("POST", "/api/fs/create", { path: "/ShelfApp.sproj", template: "projects.example" });
  if (r.status !== 201 && r.status !== 200) throw new Error(`create: ${r.status} ${JSON.stringify(r.body)}`);
  await p.goto(`${BASE}/f/ShelfApp.sproj`);
  await p.waitForSelector(".pj-node-name >> text=WebApp");
  await p.click(".pj-node-name >> text=WebApp");
  await p.waitForSelector('.pj-req-row[data-code="R0F1"]');
});

await step("a sub-requirement gets the next code (R1F1)", async () => {
  await p.hover('.pj-req-row[data-code="R1"]');
  await p.click('.pj-req-row[data-code="R1"] button[title="Add a sub-requirement"]');
  await p.waitForSelector('.pj-req-row[data-code="R1F1"]');
  await p.keyboard.type("Filter by genre");
  await p.keyboard.press("Enter");
  await until("saved", () => disk("ShelfApp.sproj").includes("code: R1F1") && disk("ShelfApp.sproj").includes("Filter by genre"));
});

await step("Create issue puts a card on the project board", async () => {
  await p.click('.pj-req-row[data-code="R1"] .pj-code');
  await p.waitForSelector(".pj-detail");
  await p.click(".pj-detail >> text=Create issue");
  await p.waitForSelector(".pj-detail .pj-issue >> text=SHELF-1");
  const board = disk("ShelfApp.kanban");
  if (!board.includes("[WEB.R1] Search the catalogue")) throw new Error("card title");
  if (!/ref: stilla:\/\/f\/[0-9a-f-]{36}#SHELF\.WEB\.R1/.test(board)) throw new Error("card link back");
  if (!/issues:\s*\n\s*- SHELF-1/.test(disk("ShelfApp.sproj"))) throw new Error("requirement issues");
});

await step("drag the card to Done: the requirement becomes implemented", async () => {
  await p.goto(`${BASE}/f/ShelfApp.kanban`);
  await p.waitForSelector('.kb-card[data-id="SHELF-1"]');
  await p.locator('.kb-card[data-id="SHELF-1"]').dragTo(p.locator('.kb-column[data-column="done"] .kb-cards'));
  await until("card in done", () => /column: done/.test(disk("ShelfApp.kanban")));
  await until("requirement implemented", () => /code: R1\n(?:.*\n)*?\s+status: implemented/.test(disk("ShelfApp.sproj")));
  await p.goto(`${BASE}/f/ShelfApp.sproj`);
  await p.click(".pj-node-name >> text=WebApp");
  await p.waitForSelector('.pj-req-row[data-code="R1"] .st-implemented');
});

await step("bulk: issues for every approved mandatory requirement", async () => {
  await p.click(".pj-tabs >> text=Overview");
  await p.click("button >> text=/Create issues for \\d+ approved/");
  await until("cards", () => (disk("ShelfApp.kanban").match(/^- id: SHELF-/gm) ?? []).length >= 2);
});

await step("traceability: a click links a use case to a requirement", async () => {
  await p.click(".pj-tabs >> text=Traceability");
  await p.waitForSelector(".pj-matrix");
  await p.click('button[aria-label="UC2 covers R1"]');
  await until("linked", () => /code: UC2\n(?:.*\n)*?\s+requirements:\n(?:\s+- .*\n)*?\s+- R1\n/.test(disk("ShelfApp.sproj")));
});

await step("use case editor: a step added to the flow, the activity diagram drawn", async () => {
  await p.click(".pj-tabs >> text=Use cases");
  await p.click(".pj-uc-item >> text=Sign in");
  await p.fill(".pj-step-add input", "Enters email and password");
  await p.keyboard.press("Enter");
  await until("step saved", () => disk("ShelfApp.sproj").includes("action: Enters email and password"));
  await p.waitForSelector(".pj-activity .pj-act-box");
  await p.click(".pj-tabs >> text=Diagram");
  await p.waitForSelector(".uml-svg .uml-actor");
});

await step("exports: SRS Markdown and CSV", async () => {
  const md = await call("GET", "/p/projects/export?path=/ShelfApp.sproj&format=md");
  if (!String(md.body).includes("**SHELF.WEB.R1F1** Filter by genre")) throw new Error("md");
  const csv = await call("GET", "/p/projects/export?path=/ShelfApp.sproj&format=csv");
  if (!String(csv.body).startsWith("code,title,type")) throw new Error("csv");
});

await step("kanban: add a card inline, label it, move it with the keyboard", async () => {
  await p.goto(`${BASE}/f/ShelfApp.kanban`);
  await p.click('.kb-column[data-column="todo"] .kb-add');
  await p.waitForSelector(".kb-add-input:focus");
  await p.keyboard.type("Write the help page");
  await p.keyboard.press("Enter");
  await p.keyboard.press("Escape");
  const card = p.locator(".kb-card", { hasText: "Write the help page" });
  await card.waitFor();
  const id = await card.getAttribute("data-id");
  await card.click();
  await p.waitForSelector(".kb-drawer");
  await p.click(".kb-drawer >> text=+ label");
  await p.fill(".kb-new-label input[name=name]", "Docs");
  await p.click(".kb-new-label button[type=submit]");
  await until("label", () => disk("ShelfApp.kanban").includes("name: Docs"));
  await p.click('.kb-drawer button[title="Close (Esc)"]');
  await p.focus(`.kb-card[data-id="${id}"]`);
  await p.keyboard.press("Alt+ArrowRight");
  await until("moved", () => new RegExp(`id: ${id}\\n\\s+column: doing`).test(disk("ShelfApp.kanban")));
});

await step("kanban folder form: Board.kanban/ with one Markdown file per card", async () => {
  await call("POST", "/api/fs/mkdir", { path: "/Team.kanban/cards", parents: true });
  await call("PUT", "/api/fs/raw?path=" + encodeURIComponent("/Team.kanban/board.yaml"), "stilla: kanban/1\ntitle: Team\nkey: TM\ncolumns:\n- id: todo\n  name: To do\n- id: done\n  name: Done\n  done: true\n", true);
  await call("PUT", "/api/fs/raw?path=" + encodeURIComponent("/Team.kanban/cards/TM-1.md"), "---\nid: TM-1\ncolumn: todo\ntitle: Folder card\n---\n\nIts **description**.\n", true);
  await p.goto(`${BASE}/f/Team.kanban`);
  await p.waitForSelector('.kb-card[data-id="TM-1"] >> text=Folder card');
  await p.focus('.kb-card[data-id="TM-1"]');
  await p.keyboard.press("Alt+ArrowRight");
  await until("card file", () => disk("Team.kanban/cards/TM-1.md").includes("column: done") && disk("Team.kanban/cards/TM-1.md").includes("Its **description**."));
  await p.click(".kb-add >> nth=0");
  await p.waitForSelector(".kb-add-input:focus");
  await p.keyboard.type("Second");
  await p.keyboard.press("Enter");
  await until("new card file", () => fs.existsSync(`${wsDir()}/Team.kanban/cards/TM-2.md`));
});

await step("todo: quick add understands dates and tags", async () => {
  const r = await call("POST", "/api/fs/create", { path: "/Groceries.todo.md", template: "todo.list" });
  if (r.status >= 300) throw new Error(`create: ${r.status}`);
  await p.goto(`${BASE}/f/Groceries.todo.md`);
  await p.waitForSelector(".td-quick-input");
  await p.fill(".td-quick-input", "Buy milk tomorrow #shop !high");
  await p.keyboard.press("Enter");
  const tomorrow = new Date(Date.now() + 86_400_000);
  const ymd = `${tomorrow.getFullYear()}-${String(tomorrow.getMonth() + 1).padStart(2, "0")}-${String(tomorrow.getDate()).padStart(2, "0")}`;
  await until("saved", () => disk("Groceries.todo.md").includes(`- [ ] Buy milk #shop !high @due(${ymd}) ^`));
  await p.waitForSelector(".td-task .td-due >> text=Tomorrow");
});

await step("todo: Enter adds below, Tab nests, the checkbox ticks", async () => {
  await p.click(".td-text >> nth=0");
  await p.keyboard.press("End");
  await p.keyboard.press("Enter");
  // The new, empty task takes the focus.
  await p.waitForSelector('.td-text[placeholder="New task"]:focus');
  await p.keyboard.type("Oat milk");
  await p.keyboard.press("Tab");
  await until("nested", () => /\n  - \[ \] Oat milk \^/.test(disk("Groceries.todo.md")));
  await p.click(".td-check >> nth=0");
  await until("ticked", () => /- \[x\] Buy milk/.test(disk("Groceries.todo.md")));
});

await step("structural diffs: cards, requirements, blocks", async () => {
  const k = await call("POST", "/api/fs/diff", {
    name: "B.kanban",
    old: "key: S\ncolumns: [{id: a, name: A}, {id: b, name: B}]\ncards: [{id: S-1, column: a, title: One}]\n",
    new: "key: S\ncolumns: [{id: a, name: A}, {id: b, name: B}]\ncards: [{id: S-1, column: b, title: One}]\n",
  });
  if (k.body.changes?.[0]?.op !== "moved" || k.body.changes[0].details[0] !== "A → B") throw new Error(JSON.stringify(k.body));
  const d = await call("POST", "/api/fs/diff", { name: "a.md", old: "# T\n\nOne.\n", new: "# T\n\nOne.\n\nTwo.\n" });
  if (d.body.changes?.[0]?.op !== "added" || d.body.changes[0].title !== "Two.") throw new Error(JSON.stringify(d.body));
  const none = await call("POST", "/api/fs/diff", { name: "a.bin", old: "", new: "x" });
  if (none.body.changes !== null) throw new Error("no differ should be null");
});

await step("a requirement dropped above another lands before it", async () => {
  await p.goto(`${BASE}/f/ShelfApp.sproj`);
  await p.click(".pj-node-name >> text=WebApp");
  const src = p.locator('.pj-req-row[data-code="R2"]');
  const dst = p.locator('.pj-req-row[data-code="R1"]');
  const box = await dst.boundingBox();
  await src.dragTo(dst, { sourcePosition: { x: 12, y: 10 }, targetPosition: { x: 12, y: 3 } });
  await until("order", () => {
    const t = disk("ShelfApp.sproj");
    const web = t.slice(t.indexOf("key: WEB"));
    return web.indexOf("code: R2") < web.indexOf("code: R1") && web.indexOf("code: R2") > 0;
  });
  void box;
});

await step("status sync can be switched off", async () => {
  await p.click(".pj-node-name >> text=ShelfApp");
  await p.click(".pj-tabs >> text=Overview");
  await p.uncheck(".pj-sync-settings input[type=checkbox]");
  await until("saved", () => /sync:\n\s+enabled: false/.test(disk("ShelfApp.sproj")));
  await call("POST", "/p/kanban/op?path=/ShelfApp.kanban", { op: "move_card", id: "SHELF-1", column: "todo" });
  await p.waitForTimeout(800);
  if (!/code: R1\n(?:.*\n)*?\s+status: implemented/.test(disk("ShelfApp.sproj"))) throw new Error("status changed although sync is off");
  await p.check(".pj-sync-settings input[type=checkbox]");
});

await step("a use case shows an attached diagram file", async () => {
  await call("PUT", "/api/fs/raw?path=" + encodeURIComponent("/Diagrams/signin.usecase"), "system: Web\nactor Member\nMember -> Sign in\n", true).catch(() => {});
  await call("POST", "/api/fs/mkdir", { path: "/Diagrams", parents: true });
  await call("PUT", "/api/fs/raw?path=" + encodeURIComponent("/Diagrams/signin.usecase"), "system: Web\nactor Member\nMember -> Sign in\n", true);
  await p.click(".pj-node-name >> text=WebApp");
  await p.click(".pj-tabs >> text=Use cases");
  await p.click(".pj-uc-item >> text=Sign in");
  await p.fill('input[placeholder^="A file in this workspace"]', "/Diagrams/signin.usecase");
  await p.keyboard.press("Enter");
  await until("saved", () => disk("ShelfApp.sproj").includes("path: /Diagrams/signin.usecase"));
  await p.waitForSelector(".pj-attached .uml-actor");
});

await step("projects in folder form: one file per requirement", async () => {
  await call("POST", "/api/fs/mkdir", { path: "/Folder.sproj/products/APP/requirements", parents: true });
  await call("PUT", "/api/fs/raw?path=" + encodeURIComponent("/Folder.sproj/project.yaml"), "stilla: project/1\nproduct:\n  key: APP\n  name: App\n", true);
  await call("PUT", "/api/fs/raw?path=" + encodeURIComponent("/Folder.sproj/products/APP/requirements/R0.md"), "---\ncode: R0\ntitle: Works offline\n---\n\nEven on a train.\n", true);
  await p.goto(`${BASE}/f/Folder.sproj`);
  await p.waitForSelector('.pj-req-row[data-code="R0"]');
  await p.click(".pj-filters >> text=+ Requirement");
  await until("new file", () => fs.existsSync(`${wsDir()}/Folder.sproj/products/APP/requirements/R1.md`));
  if (!disk("Folder.sproj/products/APP/requirements/R0.md").includes("Even on a train.")) throw new Error("description lost");
});

await step("card templates: save a card as one, start a card from it", async () => {
  await p.goto(`${BASE}/f/ShelfApp.kanban`);
  await p.click('.kb-card[data-id="SHELF-1"]');
  await p.click(".kb-drawer >> text=Save as template");
  await p.fill(".kb-template-name", "Requirement");
  await p.keyboard.press("Enter");
  await until("template", () => disk("ShelfApp.kanban").includes("templates:"));
  await p.click('.kb-drawer button[title="Close (Esc)"]');
  await p.selectOption('.kb-column[data-column="backlog"] .kb-template-pick', "Requirement");
  await until("card from template", () => (disk("ShelfApp.kanban").match(/title: '?\[WEB\.R1\] Search the catalogue/g) ?? []).length >= 2);
});

await step("boards update live in another browser", async () => {
  const other = await (await b.newContext({ storageState: await p.context().storageState() })).newPage();
  other.on("pageerror", (e) => errors.push("other: " + e.message));
  await other.goto(`${BASE}/f/ShelfApp.kanban`);
  await other.waitForSelector('.kb-card[data-id="SHELF-1"]');
  await call("POST", "/p/kanban/op?path=/ShelfApp.kanban", { op: "move_card", id: "SHELF-1", column: "doing" });
  await other.waitForSelector('.kb-column[data-column="doing"] .kb-card[data-id="SHELF-1"]', { timeout: 3000 });
  await other.close();
});

await step("the sample files open in their apps", async () => {
  const seed = "/Samples";
  for (const [file, body] of [
    ["Board.kanban", "columns:\n  - name: To do\n    cards:\n      - title: Nested card\n"],
    ["Flat.sproj", "name: Website\nrequirements:\n  - code: R1\n    title: Fast\n"],
    ["Bare.sdoc", '{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Bare doc"}]}]}'],
  ]) {
    await call("PUT", "/api/fs/raw?parents=true&path=" + encodeURIComponent(`${seed}/${file}`), body, true);
  }
  await p.goto(`${BASE}/f/Samples/Board.kanban`);
  await p.waitForSelector(".kb-card >> text=Nested card");
  await p.goto(`${BASE}/f/Samples/Flat.sproj`);
  await p.waitForSelector('.pj-req-row[data-code="R1"]');
  await p.goto(`${BASE}/f/Samples/Bare.sdoc`);
  await p.waitForSelector(".doc-body >> text=Bare doc");
});

await step("a requirement's history, a baseline compared with now, an SRS document", async () => {
  await p.goto(`${BASE}/f/ShelfApp.sproj`);
  await p.click(".pj-node-name >> text=ShelfApp");
  await p.click(".pj-tabs >> text=Overview");
  await p.fill('.pj-baselines input', "v1 sign-off");
  await p.click(".pj-baselines >> text=Save baseline");
  await p.waitForSelector(".pj-baseline >> text=v1 sign-off");
  await call("POST", "/p/projects/op?path=/ShelfApp.sproj", { op: "update_requirement", product: "SHELF.WEB", code: "R0F1", status: "approved" });
  await p.click(".pj-baseline >> text=Compare with now");
  await p.waitForSelector(".pj-change >> text=status: draft → approved");
  await p.click(".pj-node-name >> text=WebApp");
  await p.click(".pj-tabs >> text=Requirements");
  await p.click('.pj-req-row[data-code="R0F1"] .pj-code');
  await p.click('.pj-detail h4:has-text("History") button');
  await p.waitForSelector(".pj-history >> text=status: draft → approved");
  await p.click("text=Save SRS as a document");
  await p.waitForSelector(".doc-body >> text=Software Requirements Specification", { timeout: 15000 });
});

await step("Everywhere lists open tasks from documents too", async () => {
  await call("PUT", "/api/fs/raw?path=" + encodeURIComponent("/Notes.md"), "# Notes\n\n- [ ] Call the printer @" + email.split("@")[0] + "\n- [x] Done already\n", true);
  await p.goto(`${BASE}/f/Groceries.todo.md`);
  await p.click(".td-filters >> text=Everywhere");
  await p.waitForSelector(".td-agenda-row >> text=Call the printer");
  await p.check(".td-mine input");
  await p.waitForSelector(".td-agenda-row >> text=Call the printer");
  if (await p.$(".td-agenda-row >> text=Done already")) throw new Error("done task listed");
});

await step("no page errors or dialogs", async () => {
  if (errors.length) throw new Error(errors.join(" | "));
});
await b.close();
console.log(failed ? "\ntasks tests FAILED" : "\ntasks tests passed");
process.exit(failed ? 1 : 0);
