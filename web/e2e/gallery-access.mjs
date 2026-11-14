// Run with CHROME=/usr/bin/google-chrome-stable ONLY=gallery-access tests/e2e/run.sh.
import assert from "node:assert/strict";
import { mkdir, symlink, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { chromium } from "playwright-core";

const base = process.env.BASE;
const alternate = base.replace("127.0.0.1", "localhost");
const browser = await chromium.launch({ executablePath: process.env.CHROME });
const context = await browser.newContext();
const page = await context.newPage();
page.on("pageerror", (err) => console.log("page error", err.message));
page.setDefaultTimeout(8000);
const password = "correct horse battery";
const email = "gallery-access@example.com";
const secret = "garden-screen-47";
const headers = { "content-type": "application/json" };

try {
  const registered = await context.request.post(base + "/api/platform/auth/register", { data: { email, password } });
  assert.ok(registered.ok(), await registered.text());
  const { token } = await registered.json();
  const auth = { ...headers, authorization: `Bearer ${token}` };
  const workspaces = await (await context.request.get(base + "/api/platform/organization", { headers: auth })).json();
  assert.ok(workspaces.length);
  const ws = { ...auth, "x-organization": workspaces[0].id };
  const api = (method, route, data, requestHeaders = ws) => context.request.fetch(base + route, { method, data, headers: requestHeaders });
  for (const path of ["/Albums", "/Albums/Photos", "/Retrogaming", "/Videos"]) {
    const made = await api("POST", "/api/fs/mkdir", { path });
    assert.ok(made.ok(), await made.text());
  }
  for (const [path, kind] of [["/Albums/Photos", "photos"], ["/Videos", "videos"]]) {
    const marked = await api("POST", "/p/media/enable", { path, kind });
    assert.ok(marked.ok(), await marked.text());
  }
  const remoteWorkspace = await api("POST", "/api/platform/organization", { name: "Studio", slug: "gallery-studio" }, auth);
  assert.ok(remoteWorkspace.ok(), await remoteWorkspace.text());
  const studio = await remoteWorkspace.json();
  const studioHeaders = { ...auth, "x-organization": studio.id };
  const studioFolder = await api("POST", "/api/fs/mkdir", { path: "/Screenings/Clips", parents: true }, studioHeaders);
  assert.ok(studioFolder.ok(), await studioFolder.text());
  const studioGallery = await api("POST", "/p/media/enable", { path: "/Screenings/Clips", kind: "videos" }, studioHeaders);
  assert.ok(studioGallery.ok(), await studioGallery.text());
  const external = join(process.env.DATA_DIR, "external-media");
  const workspaceDir = join(process.env.DATA_DIR, "workspaces", workspaces[0].slug);
  await writeFile(join(workspaceDir, "Retrogaming", ".stilla-media.toml"), 'kind = "retro-gaming"\ntitle = "Retro Games"\n');
  await mkdir(external);
  await writeFile(join(external, ".stilla-media.toml"), 'kind = "music"\ntitle = "Drive Music"\n');
  await symlink(external, join(workspaceDir, "Media Drive"));
  await symlink(external, join(external, "Loop"));
  const file = "/Albums/Photos/sample.txt";
  const upload = await api("PUT", "/api/fs/raw?path=" + encodeURIComponent(file), Buffer.from("garden photo"));
  assert.ok(upload.ok(), await upload.text());
  const publicLink = await api("POST", "/api/shares", { path: "/Albums" });
  assert.ok(publicLink.ok(), await publicLink.text());
  const share = (await publicLink.json()).token;

  const lock = await api("PUT", "/api/folder-password", { path: "/Albums/Photos", password: secret });
  assert.ok(lock.ok(), await lock.text());
  const blocked = await api("GET", "/api/fs/raw?path=" + encodeURIComponent(file));
  assert.equal(blocked.status(), 423);
  assert.equal((await blocked.json()).locked_path, "/Albums/Photos");
  assert.equal((await api("GET", "/api/s/" + share + "/raw?path=Photos/sample.txt", undefined, {})).status(), 423);
  assert.equal((await api("POST", "/api/fs/copy", { from: "/Albums", to: "/Copy" })).status(), 403);
  const galleries = await (await api("GET", "/p/media/galleries")).json();
  assert.deepEqual(galleries.galleries.map(({ path, kind, locked }) => [path, kind, locked]), [
    ["/Albums/Photos", "photos", true], ["/Media Drive", "music", false],
    ["/Retrogaming", "games", false], ["/Videos", "videos", false],
  ]);

  await page.goto(base + "/settings?tab=appearance");
  const filesTheme = page.getByRole("group", { name: "Files theme" });
  await filesTheme.getByRole("button", { name: "Sage", exact: true }).click();
  assert.equal(await filesTheme.getByRole("button", { name: "Sage", exact: true }).getAttribute("aria-pressed"), "true");
  const checkTabs = async () => {
    const tabBar = page.getByRole("navigation", { name: "Settings sections" });
    await tabBar.waitFor();
    assert.ok(await tabBar.evaluate((nav) => nav.scrollHeight === nav.clientHeight
      && [...nav.children].every((child) => child.getBoundingClientRect().bottom <= nav.getBoundingClientRect().bottom)),
      "Settings tabs should retain their full height");
  };
  await checkTabs();
  await page.setViewportSize({ width: 390, height: 660 });
  await checkTabs();

  await page.setViewportSize({ width: 1280, height: 800 });
  await page.getByRole("button", { name: "Media", exact: true }).click();
  const sidebarGalleries = page.getByRole("list", { name: "Media galleries" });
  await sidebarGalleries.getByRole("link", { name: /Drive Music/ }).waitFor();
  await sidebarGalleries.getByRole("link", { name: /Retro Games/ }).waitFor();
  await sidebarGalleries.getByRole("link", { name: /Clips.*Studio/ }).click();
  await page.waitForURL((url) => url.pathname === "/f/Screenings/Clips" && url.searchParams.get("ws") === studio.id);
  const browseGalleries = () => page.getByRole("button", { name: "Browse media galleries" });
  await browseGalleries().click();
  const galleryDrawer = page.getByRole("dialog", { name: "Media galleries" });
  await galleryDrawer.getByRole("link", { name: /Drive Music/ }).waitFor();
  await galleryDrawer.getByRole("link", { name: /Retro Games/ }).waitFor();
  const workspaceSwitch = galleryDrawer.getByRole("button", { name: "Switch workspace" });
  await workspaceSwitch.click();
  await galleryDrawer.getByRole("group", { name: "Workspaces" }).getByRole("button", { name: /Studio.*Current/ }).click();
  await galleryDrawer.getByRole("link", { name: /Clips.*Studio/ }).waitFor();
  assert.equal(await galleryDrawer.getByRole("link", { name: /Drive Music/ }).count(), 0);
  await workspaceSwitch.click();
  await galleryDrawer.getByRole("button", { name: "All workspaces", exact: true }).click();
  await galleryDrawer.getByRole("link", { name: /Drive Music/ }).waitFor();
  const serverSwitch = galleryDrawer.getByRole("button", { name: "Switch server" });
  await serverSwitch.click();
  await galleryDrawer.getByRole("group", { name: "Saved servers" }).getByText("Current", { exact: true }).waitFor();
  await galleryDrawer.getByLabel("Server address").fill("invalid");
  await galleryDrawer.getByRole("button", { name: "Open", exact: true }).click();
  await galleryDrawer.getByRole("alert").filter({ hasText: /Enter a server origin/ }).waitFor();
  await serverSwitch.click();
  await galleryDrawer.getByRole("link", { name: /Retro Games/ }).click();
  await page.waitForURL((url) => url.pathname === "/f/Retrogaming" && url.searchParams.get("ws") === workspaces[0].id);
  await page.locator('.md-app[data-kind="games"]').waitFor();
  await browseGalleries().click();
  await galleryDrawer.getByRole("link", { name: /^Videos/ }).click();
  await page.waitForURL((url) => url.pathname === "/f/Videos" && url.searchParams.get("ws") === workspaces[0].id);
  await page.setViewportSize({ width: 390, height: 660 });
  const mediaSettings = page.getByRole("dialog", { name: "Settings", exact: true });
  await page.getByLabel("More library actions").click();
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await mediaSettings.getByRole("button", { name: "Appearance", exact: true }).click();
  const galleryTheme = mediaSettings.getByRole("group", { name: "Gallery theme" });
  await galleryTheme.getByRole("button", { name: "Ember", exact: true }).click();
  assert.equal(await galleryTheme.getByRole("button", { name: "Ember", exact: true }).getAttribute("aria-pressed"), "true");
  assert.match(await page.locator(".md-app").evaluate((gallery) => getComputedStyle(gallery).backgroundImage), /rgb\(33, 21, 18\)/);
  await mediaSettings.getByRole("button", { name: "Fill & crop" }).click();
  await mediaSettings.getByRole("status").getByText("Artwork preference saved.").waitFor();
  assert.equal(await page.locator(".md-app").getAttribute("data-art-fit"), "crop");
  const prefs = await (await api("GET", "/p/media/prefs?scope=gallery")).json();
  assert.equal(prefs.scope.artwork_fit, "crop");
  await mediaSettings.getByTitle("Close (Esc)").click();
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.getByRole("button", { name: "Browse media galleries" }).click();
  await page.getByRole("dialog", { name: "Media galleries" }).getByRole("link", { name: /Photos/ }).click();
  await page.getByRole("heading", { name: "Unlock folder" }).waitFor();
  await page.getByLabel("Folder password", { exact: true }).and(page.locator("input")).fill(secret);
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await page.getByRole("button", { name: "Browse media galleries" }).waitFor();
  assert.equal(await page.locator("html").getAttribute("data-files-theme"), "sage");
  assert.equal(await page.locator("html").getAttribute("data-media-theme"), "ember");
  assert.equal((await api("GET", "/api/fs/raw?path=" + encodeURIComponent(file))).status(), 423, "bearer session must remain locked");
  const unlocked = await api("POST", "/api/folder-password/unlock", { path: "/Albums/Photos", password: secret });
  assert.ok(unlocked.ok(), await unlocked.text());
  assert.equal(await (await api("GET", "/api/fs/raw?path=" + encodeURIComponent(file))).text(), "garden photo");

  await page.getByRole("button", { name: "Files", exact: true }).click();
  await page.getByRole("button", { name: "Folder password", exact: true }).click();
  const config = page.getByRole("dialog", { name: "Folder password" });
  await config.getByLabel("New password").fill("changed-gallery-password");
  await config.getByRole("button", { name: "Save password" }).click();
  await page.getByRole("heading", { name: "Unlock folder" }).waitFor();
  assert.equal((await api("GET", "/api/fs/raw?path=" + encodeURIComponent(file))).status(), 423, "rotation invalidates other unlocks");

  await page.goto(base + "/f/");
  await page.getByText("Switch server", { exact: true }).click();
  const picker = page.getByRole("dialog", { name: "Choose a server" });
  await picker.getByRole("group", { name: "Saved servers" }).getByText("Current", { exact: true }).waitFor();
  await picker.getByLabel("Server address").fill("invalid");
  await picker.getByRole("button", { name: "Open server" }).click();
  await picker.getByRole("alert").waitFor();
  await page.getByLabel("Server address").fill(alternate);
  await page.getByRole("button", { name: "Open server" }).click();
  await page.getByRole("heading", { name: "Welcome back" }).waitFor();
  assert.equal(new URL(page.url()).origin, alternate);
  await page.getByLabel("Email", { exact: true }).fill(email);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.getByText("Switch server", { exact: true }).click();
  await page.getByRole("group", { name: "Saved servers" }).getByRole("button").filter({ hasText: base }).click();
  await page.waitForURL(base + "/f/");
  await page.locator(".folder").waitFor();
  await page.getByText("Switch server", { exact: true }).click();
  await page.getByRole("group", { name: "Saved servers" }).getByRole("button").filter({ hasText: alternate }).click();
  await page.waitForURL(alternate + "/f/");
  await page.locator(".folder").waitFor();
  await page.goto(alternate + "/f/Videos?gallery=1&ws=" + workspaces[0].id);
  await browseGalleries().click();
  await galleryDrawer.getByRole("button", { name: "Switch server" }).click();
  await galleryDrawer.getByRole("group", { name: "Saved servers" }).getByRole("button").filter({ hasText: base }).click();
  await page.waitForURL(base + "/f/");
  await page.locator(".folder").waitFor();
  console.log("Gallery navigation across workspaces and linked paths, appearance, password protection, and saved server sign-in passed.");
} catch (error) {
  console.error(page.url(), await page.locator("body").innerText());
  throw error;
} finally {
  await browser.close();
}
