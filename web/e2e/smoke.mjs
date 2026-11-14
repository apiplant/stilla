// Browser smoke test of the M0 flows, against a running server ($BASE) with
// Chrome at $CHROME. Run through tests/e2e/run.sh.
import { chromium } from "playwright-core";

const BASE = process.env.BASE ?? "http://127.0.0.1:8650";
const b = await chromium.launch({ executablePath: process.env.CHROME });
const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
const errors = [];
p.on("pageerror", (e) => errors.push(e.message));
p.setDefaultTimeout(10_000);
const step = async (name, fn) => {
  try {
    await fn();
    console.log(`ok   ${name}`);
  } catch (e) {
    console.log(`FAIL ${name}: ${e.message.split("\n")[0]}`);
    await p.screenshot({ path: `e2e-failure.png` });
    await b.close();
    process.exit(1);
  }
};

await step("register", async () => {
  await p.goto(BASE + "/");
  await p.click("text=No account yet? Create one");
  await p.fill("input[type=email]", "smoke@example.com");
  await p.fill("input[type=password]", "correct horse battery");
  await p.click("button[type=submit]");
  await p.waitForSelector(".folder");
});
await step("new folder", async () => {
  await p.click(".toolbar >> text=New");
  await p.click(".ui-menu >> text=Folder");
  await p.fill(".ui-dialog input", "Work");
  await p.click(".ui-dialog button[type=submit]");
  await p.waitForSelector(".row >> text=Work");
});
await step("upload", async () => {
  await p.setInputFiles("input[type=file]", [
    { name: "notes.md", mimeType: "text/markdown", buffer: Buffer.from("# Notes\n\n- [x] done\n") },
    { name: "data.csv", mimeType: "text/csv", buffer: Buffer.from("a,b\n1,2\n") },
  ]);
  await p.waitForSelector(".row >> text=notes.md");
  await p.waitForSelector(".row >> text=data.csv");
});
await step("plugin template opens in its plugin", async () => {
  await p.click(".toolbar >> text=New");
  await p.click(".ui-menu >> text=Greeting");
  await p.click(".ui-dialog button[type=submit]");
  await p.waitForSelector(".hello-card");
  await p.waitForSelector("text=served by the hello plugin");
  await p.click("button[title=Close]");
});
await step("rename", async () => {
  await p.click(".row >> text=notes.md", { button: "right" });
  await p.click(".ui-menu >> text=Rename");
  await p.fill(".ui-dialog input", "readme.md");
  await p.click(".ui-dialog button[type=submit]");
  await p.waitForSelector(".row >> text=readme.md");
});
await step("markdown opens in the document editor; edits are saved as versions", async () => {
  await p.dblclick(".row >> text=readme.md");
  await p.waitForSelector(".doc-body h1 >> text=Notes");
  await p.$eval(".doc-page", (h) => h.__stillaEditor.chain().focus("end").run());
  // TipTap focuses on the next frame: type once it has.
  await p.waitForSelector(".ProseMirror-focused");
  await p.keyboard.type(" changed");
  await p.click(".toolbar button[title=History]");
  await p.waitForSelector(".versions li >> nth=1", { timeout: 15000 });
  await p.click(".inspector button[title=Close]");
  await p.click(".toolbar button[title=Close]");
});
await step("csv preview", async () => {
  await p.dblclick(".row >> text=data.csv");
  await p.waitForSelector(".csv td >> text=2");
  await p.click(".toolbar button[title=Close]");
});
await step("move to trash, undo", async () => {
  await p.click(".row >> text=data.csv", { button: "right" });
  await p.click(".ui-menu >> text=Move to trash");
  await p.click(".ui-dialog .ui-button.danger");
  await p.waitForSelector(".row >> text=data.csv", { state: "detached" });
  await p.click(".ui-toast-action >> text=Undo");
  await p.waitForSelector(".row >> text=data.csv");
});
await step("trash page restore", async () => {
  await p.click(".row >> text=data.csv", { button: "right" });
  await p.click(".ui-menu >> text=Move to trash");
  await p.click(".ui-dialog .ui-button.danger");
  await p.click(".sidebar >> text=Trash");
  await p.waitForSelector(".row >> text=data.csv");
  await p.click(".row:has-text('data.csv') button[title=Restore]");
  await p.waitForSelector("text=The trash is empty");
  await p.click(".sidebar >> text=Home");
});
await step("star, starred page", async () => {
  await p.click(".row >> text=readme.md", { button: "right" });
  await p.click(".ui-menu >> text=Star");
  await p.waitForSelector(".row:has-text('readme.md') .star-mark");
  await p.click(".sidebar >> text=Starred");
  await p.waitForSelector(".row >> text=readme.md");
  await p.click(".sidebar >> text=Home");
});
await step("grid and columns views", async () => {
  await p.click("button[title=Grid]");
  await p.waitForSelector(".tile >> text=Work");
  await p.click("button[title=Columns]");
  await p.waitForSelector(".column-item >> text=Work");
  await p.click("button[title=List]");
  await p.waitForSelector(".row >> text=Work");
});
await step("drag a file into a folder", async () => {
  await p.dragAndDrop(".row:has-text('data.csv')", ".row:has-text('Work')");
  await p.waitForSelector(".row >> text=data.csv", { state: "detached" });
});
await step("palette search", async () => {
  await p.keyboard.press("Control+k");
  await p.fill(".palette-input input", "changed");
  await p.waitForSelector(".palette-item >> text=readme.md");
  await p.keyboard.press("Enter");
  await p.waitForSelector(".doc-body");
});
await step("no page errors", async () => {
  if (errors.length) throw new Error(errors.join("; "));
});
await b.close();
console.log("\nbrowser smoke test passed");
