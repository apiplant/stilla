// M2 (doc 13): two browsers co-edit a document; links survive renames;
// an outside edit reaches open editors. Run through tests/e2e/run.sh.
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
async function login(email, register) {
  const p = await (await b.newContext({ viewport: { width: 1280, height: 860 } })).newPage();
  p.on("pageerror", (e) => errors.push(e.message));
  p.setDefaultTimeout(10_000);
  await p.goto(BASE + "/");
  if (register) await p.click("text=No account yet? Create one");
  await p.fill("input[type=email]", email);
  await p.fill("input[type=password]", "correct horse battery");
  await p.click("button[type=submit]");
  await p.waitForSelector(".folder");
  return p;
}
const editorOf = (p) => (fn, arg) => p.$eval(".doc-page", (h, [src, a]) => new Function("ed", "arg", src)(h.__stillaEditor, a), [fn, arg]);
const DOC = `Team-${Date.now()}.sdoc`;
const workspaceDir = () => fs.readdirSync(`${DATA}/workspaces`).map((d) => `${DATA}/workspaces/${d}`).find((d) => fs.existsSync(`${d}/${DOC}`));

const A = await login(`docs-${Date.now()}@example.com`, true);
await step("create a document", async () => {
  await A.click(".toolbar >> text=New");
  await A.click(".ui-menu >> text=Document");
  await A.fill(".ui-dialog input", DOC);
  await A.click(".ui-dialog button[type=submit]");
  await A.waitForSelector(".doc-body h1");
});
const B = await (async () => {
  const ctx = await b.newContext({ viewport: { width: 1280, height: 860 } });
  // Same account in a second browser: the same workspace, another editor.
  await ctx.addCookies(await A.context().cookies());
  const p = await ctx.newPage();
  p.on("pageerror", (e) => errors.push(e.message));
  p.setDefaultTimeout(10_000);
  await p.addInitScript((ws) => localStorage.setItem("stilla.workspace", ws), await A.evaluate(() => localStorage.getItem("stilla.workspace")));
  await p.goto(A.url());
  await p.waitForSelector(".doc-body h1");
  return p;
})();

await step("both editors see each other", async () => {
  await A.waitForSelector(".peer");
  await B.waitForSelector(".peer");
});
await step("A's edit reaches B", async () => {
  await A.click(".doc-body > p >> nth=-1");
  await A.waitForTimeout(200);
  await A.keyboard.type("Hello from A");
  await B.waitForSelector(".doc-body >> text=Hello from A").catch(async (e) => {
    const y = (p) => p.evaluate(() => {
      const h = document.querySelector(".doc-page");
      return `${h.__stillaYdoc.getXmlFragment("default").toString()} [${document.querySelector(".sync")?.textContent}]`;
    });
    throw new Error(`${e.message.split("\n")[0]}\n  A: ${await y(A)}\n  B: ${await y(B)}`);
  });
});
await step("B's edit reaches A", async () => {
  await B.click(".doc-body > p >> nth=-1");
  await B.keyboard.press("End");
  await B.keyboard.press("Enter");
  await B.waitForTimeout(200);
  await B.keyboard.type("And from B");
  if (process.env.DEBUG) console.log("B has:", await B.$eval(".doc-body", (e) => e.innerText), "| A has:", await A.$eval(".doc-body", (e) => e.innerText));
  await A.waitForSelector(".doc-body >> text=And from B");
});
await step("the file on disk has both", async () => {
  let text = "";
  for (let i = 0; i < 40 && !(text.includes("Hello from A") && text.includes("And from B")); i++) {
    await A.waitForTimeout(250);
    text = fs.readFileSync(`${workspaceDir()}/${DOC}`, "utf8");
  }
  const doc = JSON.parse(text);
  if (doc.stilla !== "doc/1" || !text.includes("Hello from A") || !text.includes("And from B")) throw new Error(text);
});

await step("[[ links a file", async () => {
  await A.evaluate(async () => {
    const ws = localStorage.getItem("stilla.workspace");
    const csrf = document.cookie.match(/apiplant_session_csrf=([^;]+)/)?.[1] ?? "";
    const r = await fetch(`/api/fs/raw?path=/Target.md&ws=${ws}`, { method: "PUT", headers: { "x-csrf-token": csrf, "x-organization": ws }, body: "# Target\n" });
    if (!r.ok) throw new Error(`creating Target.md: ${r.status} ${await r.text()}`);
  });
  await A.waitForTimeout(1500); // indexed
  await A.click(".doc-body > p >> nth=-1");
  await A.keyboard.press("End");
  await A.keyboard.press("Enter");
  await A.waitForTimeout(200);
  await A.keyboard.type("See [[Targ");
  await A.waitForSelector(".suggest-item >> text=Target.md").catch(async (e) => {
    throw new Error(`${e.message.split("\n")[0]}; menu: ${await A.$$eval(".suggest-item, .suggest-empty", (x) => x.map((i) => i.textContent))}`);
  });
  await A.keyboard.press("Enter");
  await A.waitForSelector('.doc-body a[href^="stilla://f/"] >> text=Target');
});
await step("the link survives a rename", async () => {
  await A.evaluate(async () => {
    const ws = localStorage.getItem("stilla.workspace");
    const csrf = document.cookie.match(/apiplant_session_csrf=([^;]+)/)?.[1] ?? "";
    await fetch(`/api/fs/move`, {
      method: "POST",
      headers: { "content-type": "application/json", "x-csrf-token": csrf, "x-organization": ws },
      body: JSON.stringify({ from: "/Target.md", to: "/Renamed target.md" }),
    });
  });
  await A.click('.doc-body a[href^="stilla://f/"]');
  await A.waitForURL(/Renamed%20target\.md$/);
});
await step("backlinks", async () => {
  await A.waitForSelector(`.backlinks >> text=${DOC}`);
});
await step("an outside edit reaches open editors", async () => {
  await B.goto(BASE + "/f/Renamed%20target.md");
  await B.waitForSelector(".doc-body h1 >> text=Target");
  fs.writeFileSync(`${workspaceDir()}/Renamed target.md`, "# Target\n\nChanged outside Stilla.\n");
  await B.waitForSelector(".doc-body >> text=Changed outside Stilla", { timeout: 8000 });
});
await step("no page errors", async () => {
  if (errors.length) throw new Error(errors.join("; "));
});
await b.close();
console.log(failed ? "\ndocs tests FAILED" : "\ndocs tests passed");
process.exit(failed ? 1 : 0);
