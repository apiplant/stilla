// Members, roles and access in a browser (doc 12): an admin adds a viewer
// from the Members page and closes a folder to viewers from its Access…
// dialog; the viewer sees "View only" and not the closed folder.
import { chromium } from "playwright-core";

const BASE = process.env.BASE ?? "http://127.0.0.1:8650";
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
const stamp = Date.now();
const signUp = async (email) => {
  const p = await (await b.newContext({ viewport: { width: 1280, height: 800 } })).newPage();
  p.on("pageerror", (e) => errors.push(e.message));
  p.setDefaultTimeout(15_000);
  await p.goto(BASE + "/");
  await p.click("text=No account yet? Create one");
  await p.fill("input[type=email]", email);
  await p.fill("input[type=password]", "correct horse battery");
  await p.click("button[type=submit]");
  await p.waitForSelector(".folder");
  return p;
};
const ownerEmail = `owner-${stamp}@example.com`;
const viewerEmail = `viewer-${stamp}@example.com`;
const owner = await signUp(ownerEmail);
const viewer = await signUp(viewerEmail);
const api = (p, url, method = "GET", body) =>
  p.evaluate(
    async ([url, method, body]) => {
      const csrf = (document.cookie.match(/apiplant_session_csrf=([^;]+)/) ?? [])[1] ?? "";
      const res = await fetch(url, {
        method,
        headers: { "x-organization": localStorage.getItem("stilla.workspace") ?? "", "x-csrf-token": decodeURIComponent(csrf), "content-type": "application/octet-stream" },
        body,
      });
      return res.status;
    },
    [url, method, body],
  );
await api(owner, "/api/fs/raw?path=/Open/notes.txt&parents=true", "PUT", "hello");
await api(owner, "/api/fs/raw?path=/Closed/secret.txt&parents=true", "PUT", "shh");

await step("the admin adds a viewer from the Members page", async () => {
  await owner.click(".nav-item >> text=Members");
  await owner.fill(".people-add input[type=email]", viewerEmail);
  await owner.selectOption(".people-add select", "viewer");
  await owner.click(".people-add button[type=submit]");
  await owner.waitForSelector(`.row:has-text("${viewerEmail}")`);
});

await step("Access… closes a folder to viewers", async () => {
  await owner.click(".nav-item >> text=Home");
  await owner.click(".row >> text=Closed", { button: "right" });
  await owner.click("text=Access…");
  await owner.selectOption(".access-add select >> nth=0", "role:viewer");
  await owner.selectOption(".access-add select >> nth=1", "none");
  await owner.click(".access-add button >> text=Set");
  await owner.waitForSelector(".access-list >> text=No access");
  await owner.click("button >> text=Done");
});

await step("the viewer sees View only, and not the closed folder", async () => {
  const orgName = await owner.evaluate(() => document.querySelector(".workspace-button .ellipsis")?.textContent);
  await viewer.reload();
  await viewer.click(".workspace-button");
  await viewer.click(`.workspace-list .ui-menu-item >> text=${orgName}`);
  await viewer.waitForSelector(".row >> text=Open");
  await viewer.waitForSelector(".view-only");
  if (await viewer.isVisible(".row >> text=Closed")) throw new Error("the closed folder shows");
  if (await viewer.isVisible(".toolbar >> text=Upload")) throw new Error("Upload is offered");
});

await step("a share link opens for someone not signed in", async () => {
  await owner.click(".nav-item >> text=Home");
  await owner.click(".row >> text=Open", { button: "right" });
  await owner.click("text=Share link…");
  await owner.click(".ui-dialog button >> text=New link");
  const url = await owner.inputValue(".ui-dialog .share-url");
  await owner.click("button >> text=Done");
  const anon = await (await b.newContext()).newPage();
  anon.on("pageerror", (e) => errors.push(e.message));
  await anon.goto(url);
  await anon.waitForSelector(".share-folder h1 >> text=Open");
  await anon.click(".row >> text=notes.txt");
  await anon.waitForSelector(".share-open >> text=Download");
  if (await anon.isVisible(".sidebar")) throw new Error("the app shell shows");
});

await step("an edit link lets a guest write in a document with the owner", async () => {
  await owner.click(".nav-item >> text=Home");
  await owner.click(".toolbar >> text=New");
  await owner.click(".ui-menu >> text=Document");
  await owner.fill(".ui-dialog input", "Plan.sdoc");
  await owner.click(".ui-dialog button[type=submit]");
  await owner.waitForSelector(".doc-body h1");
  const docUrl = owner.url();
  await owner.click(".nav-item >> text=Home");
  await owner.click(".row >> text=Plan", { button: "right" });
  await owner.click("text=Share link…");
  await owner.selectOption(".ui-dialog .access-add select >> nth=0", "edit");
  await owner.click(".ui-dialog button >> text=New link");
  await owner.waitForSelector(".ui-dialog >> text=can edit");
  const url = await owner.inputValue(".ui-dialog .share-url");
  await owner.click("button >> text=Done");
  await owner.goto(docUrl);
  await owner.waitForSelector(".doc-body h1");

  const guest = await (await b.newContext({ viewport: { width: 1280, height: 860 } })).newPage();
  guest.on("pageerror", (e) => errors.push(e.message));
  guest.setDefaultTimeout(15_000);
  await guest.goto(url);
  await guest.fill(".share-lock input[name=name]", "Gita");
  await guest.click(".share-lock button[type=submit]");
  await guest.waitForSelector(".share-editor .doc-body h1");
  await guest.click(".doc-body > p >> nth=-1");
  await guest.waitForTimeout(200);
  await guest.keyboard.type("Written by a guest");
  await owner.waitForSelector(".doc-body >> text=Written by a guest");
  await owner.waitForSelector(".peer >> text=G");
});

await step("a view link never lets a guest change a file", async () => {
  const status = await owner.evaluate(async () => {
    const csrf = decodeURIComponent((document.cookie.match(/apiplant_session_csrf=([^;]+)/) ?? [])[1] ?? "");
    const ws = localStorage.getItem("stilla.workspace") ?? "";
    const r = await fetch("/api/shares", { method: "POST", headers: { "x-organization": ws, "x-csrf-token": csrf, "content-type": "application/json" }, body: JSON.stringify({ path: "/Plan.sdoc" }) });
    const { token } = await r.json();
    return (await fetch(`/api/s/${token}/raw`, { method: "PUT", credentials: "omit", body: "x" })).status;
  });
  if (status !== 403) throw new Error(`PUT through a view link: ${status}`);
});

await step("no page errors", async () => {
  if (errors.length) throw new Error(errors.join(" | "));
});
await b.close();
if (failed) {
  console.log("people tests FAILED");
  process.exit(1);
}
console.log("people tests passed");
