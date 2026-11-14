// M4 media directories in a browser (doc 19 DoD, local half): a folder of
// films becomes a poster wall with titles from names and sidecars; a TV
// folder shows seasons and "next up"; a music folder plays as albums; files
// browsers cannot play are transcoded; "Browse as folder" shows the files
// untouched. Needs ffmpeg. Run through tests/e2e/run.sh.
import { chromium, devices } from "playwright-core";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import { withExif } from "./exif.mjs";

const BASE = process.env.BASE ?? "http://127.0.0.1:8650";
const DATA = process.env.DATA_DIR;
const b = await chromium.launch({ executablePath: process.env.CHROME, args: ["--autoplay-policy=no-user-gesture-required"] });
const errors = [];
let failed = false;
const step = async (name, fn) => {
  // STEP=photos runs only the steps whose name has that in it.
  if (process.env.STEP && !name.includes(process.env.STEP) && name !== "no page errors") return;
  try {
    await fn();
    console.log(`ok   ${name}`);
  } catch (e) {
    failed = true;
    console.log(`FAIL ${name}: ${process.env.DEBUG ? e.stack : e.message.split("\n")[0]}`);
    if (process.env.DEBUG) await p.screenshot({ path: `e2e-failure-${name.slice(0, 20).replace(/\W+/g, "-")}.png` }).catch(() => {});
  }
};
const p = await (await b.newContext({ viewport: { width: 1440, height: 900 } })).newPage();
p.on("pageerror", (e) => errors.push(process.env.DEBUG ? e.stack : e.message));
p.on("response", (r) => {
  const url = new URL(r.url());
  // Files probes for a Git repository before rendering an ordinary folder.
  if (r.status() === 404 && url.pathname === "/api/fs/git" && url.searchParams.get("view") === "browse") return;
  // Media falls back to an icon when an optional thumbnail is unavailable.
  if (r.status() === 404 && url.pathname === "/api/fs/thumb") return;
  // The sign-in page asks who you are before you are anyone.
  if (r.status() >= 500 || (r.status() >= 400 && !r.url().endsWith("/auth/me") && !r.url().endsWith("/auth/oauth"))) errors.push(`${r.status()} ${r.url()}`);
});
p.setDefaultTimeout(15_000);
await p.goto(BASE + "/");
await p.click("text=No account yet? Create one");
await p.fill("input[type=email]", `media-${Date.now()}@example.com`);
await p.fill("input[type=password]", "correct horse battery");
await p.click("button[type=submit]");
await p.waitForSelector(".folder");

// The newest workspace on disk is this user's.
const ws = fs
  .readdirSync(`${DATA}/workspaces`)
  .map((d) => `${DATA}/workspaces/${d}`)
  .sort((a, c) => fs.statSync(c).ctimeMs - fs.statSync(a).ctimeMs)[0];
execFileSync(new URL("../../scripts/make-media-samples.sh", import.meta.url).pathname, [`${ws}/Media`], { stdio: "ignore" });
const call = (url, body) =>
  p.evaluate(
    async ([url, body]) => {
      const csrf = (document.cookie.match(/apiplant_session_csrf=([^;]+)/) ?? [])[1] ?? "";
      const res = await fetch(url, {
        method: body ? "POST" : "GET",
        headers: { "x-organization": localStorage.getItem("stilla.workspace") ?? "", "x-csrf-token": decodeURIComponent(csrf), "content-type": "application/json" },
        body: body ? JSON.stringify(body) : undefined,
      });
      return res.json();
    },
    [url, body],
  );
// SHOTS=dir saves screenshots of the main screens there.
const shot = (name) => (process.env.SHOTS ? p.screenshot({ path: `${process.env.SHOTS}/${name}.png` }) : undefined);
const playing = (min = 1.5) => p.waitForFunction((m) => (document.querySelector(".md-video")?.currentTime ?? 0) > m, min, { timeout: 30_000 });

await step("the folder menu makes Films a media directory: a poster wall", async () => {
  await p.goto(`${BASE}/f/Media`);
  await p.click(".row >> text=Films", { button: "right" });
  await p.click("text=Make a media directory: Movies");
  await p.waitForSelector(".md-wall .md-tile", { timeout: 30_000 });
  const titles = await p.$$eval(".md-wall .md-tile-title", (l) => l.map((e) => e.textContent).sort());
  if (JSON.stringify(titles) !== JSON.stringify(["Colour Field", "Night Drive", "Sunrise"])) throw new Error(titles.join(", "));
  if (!fs.existsSync(`${ws}/Media/Films/.stilla-media.toml`)) throw new Error("no marker");
  // A sidecar poster, and the .nfo's genre as a shelf.
  await p.waitForSelector('.md-shelf h2 >> text=Thriller');
  await p.waitForSelector('.md-wall .md-tile img[src*="poster.jpg"]');
});

await step("a film's page, played (an .mkv, transcoded), resumed", async () => {
  await p.click(".md-wall .md-tile >> text=Night Drive");
  await p.waitForSelector(".md-hero h1 >> text=Night Drive");
  await p.waitForSelector(".md-overview >> text=one long night");
  await p.click(".md-hero .md-btn.primary");
  await playing(3);
  await p.keyboard.press("Escape");
  await p.waitForSelector(".md-btn.primary >> text=Resume from");
});

await step("our own player: subtitles in and next to the file, audio switched mid-film, choices kept", async () => {
  if (!(await p.locator(".md-hero h1").filter({ hasText: "Night Drive" }).isVisible())) {
    await call("/p/media/enable", { path: "/Media/Films", kind: "movies" });
    await p.goto(`${BASE}/f/Media/Films`);
    await p.locator(".md-tile").filter({ hasText: "Night Drive" }).first().click({ timeout: 30_000 });
  }
  await p.click(".md-hero .md-btn.primary");
  await playing(0.5);
  if (await p.$("video[controls]")) throw new Error("the browser's own controls are showing");
  await p.waitForSelector(".mp-bar .mp-seek");
  // The Italian file next to the film (Latin-1 on disk).
  const subtitles = p.getByRole("button", { name: "Subtitles (s to toggle)", exact: true });
  await subtitles.click();
  await p.click(".mp-menu-item >> text=Italian");
  await p.waitForSelector(".mp-cue >> text=La città non dorme mai.");
  // The English track inside the file.
  await subtitles.click();
  await p.click('.mp-menu-item:has(small:text("in the file"))');
  await p.waitForSelector(".mp-cue >> text=/never sleeps|Neither do I/");
  await p.keyboard.press("s");
  if (await subtitles.getAttribute("aria-pressed") !== "false") throw new Error("S did not turn subtitles off");
  await p.keyboard.press("s");
  if (await subtitles.getAttribute("aria-pressed") !== "true") throw new Error("S did not restore subtitles");
  // Italian audio: the stream restarts with that track, at the same place.
  const segs = [];
  p.on("request", (r) => r.url().includes("/hls/seg") && segs.push(r.url()));
  const before = await p.evaluate(() => document.querySelector(".md-video").currentTime);
  await p.keyboard.press("a");
  await p.waitForFunction((t) => {
    const v = document.querySelector(".md-video");
    return !v.paused && v.currentTime > Math.max(0.5, t - 1);
  }, before, { timeout: 30_000 });
  if (!segs.some((u) => u.includes("a=1"))) throw new Error(`no Italian segments: ${segs.join(" ")}`);
  const prefs = await call("/p/media/prefs?scope=");
  if (prefs.default.audioLang !== "it" || prefs.default.subLang !== "en") throw new Error(JSON.stringify(prefs));
  await p.keyboard.press("Escape");
  await p.waitForSelector(".md-hero");
  await call("/p/media/prefs", { scope: "", prefs: { audioLang: null, subLang: null } });
});

await step("on a phone (emulated Pixel 7): a film that needs transcoding plays, and the player fits", async () => {
  const phone = await (await b.newContext({ ...devices["Pixel 7"], storageState: await p.context().storageState() })).newPage();
  phone.on("pageerror", (e) => errors.push(e.message));
  phone.setDefaultTimeout(20_000);
  await phone.addInitScript((ws) => localStorage.setItem("stilla.workspace", ws), await p.evaluate(() => localStorage.getItem("stilla.workspace")));
  await phone.goto(`${BASE}/f/Media/Films`);
  await phone.tap(".md-wall .md-tile >> text=Night Drive");
  await phone.tap(".md-hero .md-btn.primary");
  await phone.waitForFunction(() => (document.querySelector(".md-video")?.currentTime ?? 0) > 1, null, { timeout: 30_000 });
  await phone.waitForSelector(".md-player-title >> text=transcoded");
  const fit = await phone.evaluate(() => {
    const bar = document.querySelector(".mp-bar").getBoundingClientRect();
    return { overflow: document.documentElement.scrollWidth - window.innerWidth, barRight: bar.right, width: window.innerWidth };
  });
  if (fit.overflow > 1 || fit.barRight > fit.width + 1) throw new Error(`does not fit: ${JSON.stringify(fit)}`);
  await phone.getByRole("button", { name: "Subtitles (s to toggle)", exact: true }).tap();
  await phone.waitForSelector(".mp-menu >> text=Subtitles");
  await phone.context().close();
});

await step("an .avi plays through HLS", async () => {
  await p.keyboard.press("Backspace");
  await p.click(".md-wall .md-tile >> text=Sunrise");
  await p.click(".md-hero .md-btn.primary");
  await playing();
  await p.waitForSelector(".md-player-title >> text=transcoded");
  await p.keyboard.press("Escape");
});

await step("TV: seasons and episodes; next up follows what was watched", async () => {
  await call("/p/media/enable", { path: "/Media/TV", kind: "tv" });
  await p.goto(`${BASE}/f/Media/TV`);
  await p.waitForSelector(".md-wall .md-tile >> text=Test Card", { timeout: 30_000 });
  await p.click(".md-wall .md-tile >> text=Test Card");
  await p.waitForSelector(".md-season >> text=Season 2");
  if ((await p.$$(".md-episode")).length !== 3) throw new Error("season 1 should list 3 episodes");
  await p.locator(".md-ep-play").nth(2).click();
  await playing(0.2);
  const next = p.getByRole("button", { name: "Next episode", exact: true });
  const previous = p.getByRole("button", { name: "Previous episode", exact: true });
  await next.click();
  await p.waitForSelector(".md-player-title >> text=Return");
  if (!(await next.isDisabled())) throw new Error("Next episode should be disabled on the final episode");
  await previous.click();
  await p.waitForSelector(".md-player-title >> text=Episode 3");
  await p.keyboard.press("Escape");
  await p.waitForSelector(".md-episode");
  await p.locator(".md-ep-menu").first().click();
  await p.getByRole("menuitem", { name: "Mark watched", exact: true }).click();
  await p.waitForSelector(".md-episode.watched");
  await p.keyboard.press("Backspace");
  await p.waitForSelector('.md-shelf:has(h2:text("Next up")) .md-tile-sub >> text=S1E2');
});

await step("music plays as albums, with a queue", async () => {
  await call("/p/media/enable", { path: "/Media/Music", kind: "music" });
  await p.goto(`${BASE}/f/Media/Music`);
  await p.click(".md-wall .md-tile >> text=Waveforms", { timeout: 30_000 });
  const tracks = await p.$$eval(".md-track-title", (l) => l.map((e) => e.textContent?.trim()));
  if (tracks.join("|") !== "Sine|Higher|Highest") throw new Error(tracks.join("|"));
  await p.click(".md-hero .md-btn.primary");
  await p.waitForSelector(".md-mini-title >> text=Sine");
  await p.waitForFunction(() => Number(document.querySelector(".md-mini .mp-seek")?.getAttribute("aria-valuenow")) > 1);
  // Synced lyrics from the .lrc next to the song follow it.
  await p.click('.md-mini button[title="Lyrics"]');
  await p.waitForSelector(".mp-lyric.on >> text=/One pure tone|Rising and falling/");
  await p.click('.md-mini button[title="Lyrics"]');
  await p.click('.md-mini button[title="Next"]');
  await p.waitForSelector(".md-mini-title >> text=Higher");
});

await step("short videos by date, loop controls, and a file played outside a library", async () => {
  const video = p.locator(".md-video");
  const loop = p.getByRole("button", { name: "Loop clip", exact: true });
  const seekToEnd = () => video.evaluate((v) => { v.currentTime = v.duration - 0.3; });
  const expectLoop = async () => {
    await loop.click();
    if (await loop.getAttribute("aria-pressed") !== "true") throw new Error("loop toggle is not active");
    await seekToEnd();
    await p.waitForFunction(() => {
      const v = document.querySelector(".md-video");
      return !v.paused && !v.seeking && v.currentTime < 1;
    });
    if (await p.locator(".md-upnext").count()) throw new Error("a looping clip advanced the queue");
  };
  await call("/p/media/enable", { path: "/Media/Clips", kind: "videos" });
  await p.goto(`${BASE}/f/Media/Clips`);
  await p.waitForSelector(".md-shelf h2 >> text=June 2026", { timeout: 30_000 });
  await p.waitForSelector(".md-shelf h2 >> text=May 2026");
  await p.locator(".md-tile").filter({ hasText: "Fireworks" }).click();
  await playing();
  await p.setViewportSize({ width: 320, height: 640 });
  await expectLoop();
  if (!(await p.locator(".mp-row button").evaluateAll((buttons) =>
    buttons.every((button) => button.getBoundingClientRect().right <= window.innerWidth)))) {
    throw new Error("clip controls overflow the narrow player");
  }
  await p.setViewportSize({ width: 1440, height: 900 });
  await loop.click();
  if (await loop.getAttribute("aria-pressed") !== "false") throw new Error("loop toggle is still active");
  await seekToEnd();
  await p.locator(".md-upnext").getByRole("button", { name: "Play now" }).click();
  await p.waitForSelector(".md-player-title >> text=Bees");
  await playing();
  await loop.click();
  await p.getByRole("button", { name: "Previous", exact: true }).click();
  await p.waitForSelector(".md-player-title >> text=Fireworks");
  if (await loop.getAttribute("aria-pressed") !== "false") throw new Error("loop carried over to another clip");

  await p.goto(`${BASE}/f/Media/Films/Loose/Sunrise.1927.DVDRip.avi`);
  await p.waitForFunction(() => (document.querySelector(".md-file-player video")?.currentTime ?? 0) > 1, null, { timeout: 30_000 });
  await expectLoop();
});

await step("full screen: no sidebar; Files goes to the folder and back", async () => {
  await p.goto(`${BASE}/f/Media/Films`);
  await p.waitForSelector(".md-tile");
  if (await p.isVisible(".sidebar")) throw new Error("the shell sidebar is showing");
  if (!(await p.isVisible(".mc-clock"))) throw new Error("no clock");
  await p.click(".mc-action >> text=Files");
  await p.waitForSelector(".row >> text=Night Drive (2021)");
  await p.waitForSelector(".row >> text=Loose");
  if (!p.url().includes("as=files")) throw new Error("not remembered in the URL");
  const names = fs.readdirSync(`${ws}/Media/Films/Night Drive (2021)`).sort();
  if (names.join("|") !== "Night.Drive.2021.1080p.WEB.it.srt|Night.Drive.2021.1080p.WEB.mkv|fanart.jpg|movie.nfo|poster.jpg") throw new Error(names.join("|"));
  await p.reload();
  await p.waitForSelector(".row >> text=Loose");
  await p.click("button >> text=Open as Media library");
  await p.waitForSelector(".mc-nodes");
});

await step("category tiles: genres, title, year, unwatched", async () => {
  await p.click(".mc-node >> text=Genres");
  await p.waitForSelector(".md-shelf h2 >> text=Thriller");
  await p.click(".mc-node >> text=Year");
  await p.waitForSelector(".md-shelf h2 >> text=1920s");
  await p.click(".mc-node >> text=Unwatched");
  await p.waitForSelector(".md-shelf h2 >> text=Unwatched");
  await p.click(".mc-node >> text=Home");
});

await step("Sources: every provider and downloader; TMDB waits for a key", async () => {
  await p.click(".mc-action >> text=Sources");
  for (const name of ["TVmaze", "Wikidata + Wikipedia", "MusicBrainz + Cover Art Archive", "libretro-thumbnails", "TMDB", "OpenSubtitles", "SubDL", "LRCLIB", "MEGA", "Direct link", "Internet Archive"])
    await p.waitForSelector(`.mc-service b >> text=${name}`);
  await p.waitForSelector('.mc-service:has-text("TMDB") .mc-tag >> text=needs a key');
  const services = await call("/p/media/services");
  if (services.services.find((s) => s.info.id === "tmdb").usable) throw new Error("TMDB usable without a key");
  if (JSON.stringify(services).includes("api_key")) throw new Error("keys must never be sent");
  await p.keyboard.press("Escape");
});

await step("Fix match: “not in any database” is kept next to the files", async () => {
  await p.click(".md-wall .md-tile >> text=Colour Field");
  await p.click(".mc-match >> text=Fix match");
  await p.waitForSelector(".mc-drawer");
  await p.click(".mc-drawer >> text=Not in any database");
  await p.waitForSelector(".mc-drawer", { state: "detached" });
  const pins = JSON.parse(fs.readFileSync(`${ws}/Media/Films/.stilla-media-matches.json`, "utf8"));
  if (!Object.values(pins).includes("none")) throw new Error(JSON.stringify(pins));
  await p.keyboard.press("Backspace");
});

await step("Get more: a link downloads into the library, in its own folder", async () => {
  const body = fs.readFileSync(`${ws}/Media/Films/Loose/Colour Field (2019).mp4`);
  const server = http.createServer((req, res) => {
    res.writeHead(200, { "content-type": "video/mp4", "content-length": body.length });
    res.end(body);
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const url = `http://127.0.0.1:${server.address().port}/Short%20Film%20(1999).mp4`;
  try {
    await p.click(".mc-action >> text=Get more");
    await p.fill(".mc-search input", url);
    await p.click(".mc-search button[type=submit]");
    await p.click('.mc-result:has-text("Direct link") input[type=checkbox]');
    await p.click(".mc-pick-bar button >> text=/Download 1/");
    await p.waitForSelector(".mc-job.done", { timeout: 30_000 });
    const t = Date.now();
    while (!fs.existsSync(`${ws}/Media/Films/Short Film (1999).mp4/Short Film (1999).mp4`) && !fs.existsSync(`${ws}/Media/Films/Short Film (1999).mp4`)) {
      if (Date.now() - t > 5000) throw new Error(fs.readdirSync(`${ws}/Media/Films`).join(", "));
      await p.waitForTimeout(200);
    }
    await p.keyboard.press("Escape");
    await p.waitForSelector(".md-tile-title >> text=Short Film", { timeout: 30_000 });
  } finally {
    server.close();
  }
});

await step("a new file appears after a rescan", async () => {
  fs.copyFileSync(`${ws}/Media/Films/Loose/Colour Field (2019).mp4`, `${ws}/Media/Films/Loose/Encore (2024).mp4`);
  const t = Date.now();
  for (;;) {
    const lib = await call("/p/media/library?path=/Media/Films&rescan=1");
    if (lib.library?.items.some((i) => i.title === "Encore")) break;
    if (Date.now() - t > 20_000) throw new Error("not indexed");
    await p.waitForTimeout(700);
  }
});

await step("playlists stay in their media gallery, play in order, reorder and shuffle", async () => {
  // A second music folder, with one of its own tapes.
  fs.mkdirSync(`${ws}/Media/Mixtape/Tapes`, { recursive: true });
  fs.copyFileSync(`${ws}/Media/Music/Field Recordings/Untitled Tapes/01 - Tape 1.flac`, `${ws}/Media/Mixtape/Tapes/01 - Tape 1.flac`);
  await call("/p/media/enable", { path: "/Media/Mixtape", kind: "music" });
  let other;
  for (const t = Date.now(); !other; await p.waitForTimeout(500)) {
    const lib = await call("/p/media/library?path=/Media/Mixtape");
    other = lib.library?.items.find((i) => i.kind === "track");
    if (Date.now() - t > 20_000) throw new Error("second library not indexed");
  }
  // From an album's page: Add to playlist → New playlist, with its tracks.
  await p.goto(`${BASE}/f/Media/Music`);
  await p.click(".md-wall .md-tile >> text=Waveforms", { timeout: 30_000 });
  await p.click(".md-hero .md-btn >> text=Add to playlist");
  await p.click(".mc-result >> text=New playlist");
  await p.fill('.mc-drawer input[aria-label="Name"]', "Road trip");
  await p.click(".mc-drawer button[type=submit] >> text=Create with 3 items");
  await p.waitForSelector(".mc-drawer", { state: "detached" });
  const { collections } = await call("/p/media/collections?library=%2FMedia%2FMusic");
  const trip = collections.find((c) => c.name === "Road trip");
  if (!trip || trip.count !== 3 || trip.kind !== "playlist") throw new Error(JSON.stringify(collections));
  // A song from another media gallery and a film are both refused.
  const wrongGallery = await call("/p/media/collection/add", { id: trip.id, items: [{ library: "/Media/Mixtape", item: other.id }] });
  if (!wrongGallery.error) throw new Error("a song from another gallery went into a playlist");
  errors.splice(errors.findIndex((e) => e.startsWith("400") && e.includes("/collection/add")), 1);
  const films = await call("/p/media/library?path=/Media/Films");
  const refused = await call("/p/media/collection/add", { id: trip.id, items: [{ library: "/Media/Films", item: films.library.items.find((i) => i.kind === "movie").id }] });
  if (!refused.error) throw new Error("a film went into a playlist");
  // That refusal (400) was the point, not a page error.
  errors.splice(errors.findIndex((e) => e.startsWith("400") && e.includes("/collection/add")), 1);
  // Its own row on the library's home, and its page.
  await p.goto(`${BASE}/f/Media/Music`);
  await p.click(".md-shelf h2:text-is('Playlists') ~ .md-shelf-row .md-tile >> text=Road trip", { timeout: 30_000 });
  await p.waitForSelector(".mc-coll h1 >> text=Road trip");
  await shot("playlist");
  const order = () => p.$$eval(".mc-playlist .md-track-title", (l) => l.map((e) => e.firstChild?.textContent?.trim()));
  if ((await order()).join("|") !== "Sine|Higher|Highest") throw new Error((await order()).join("|"));
  // Plays in order within this gallery.
  await p.click(".mc-coll .md-btn.primary >> text=Play");
  await p.waitForSelector(".md-mini-title >> text=Sine");
  await p.click('.md-mini button[title="Next"]');
  await p.waitForSelector(".md-mini-title >> text=Higher");
  // Alt+↓ moves the first song down; the order is kept.
  await p.focus(".mc-playlist li:nth-child(1) .md-track");
  await p.keyboard.press("Alt+ArrowDown");
  await p.waitForFunction(() => document.querySelectorAll(".mc-playlist .md-track-title")[1]?.firstChild?.textContent?.trim() === "Sine");
  await p.waitForTimeout(400);
  const again = await call(`/p/media/collection?id=${trip.id}&library=%2FMedia%2FMusic`);
  if (again.items.map((i) => i.title).join("|") !== "Higher|Sine|Highest") throw new Error(again.items.map((i) => i.title).join("|"));
  // Shuffle plays every song once, in some order.
  await p.click(".mc-coll .md-btn >> text=Shuffle");
  await p.waitForSelector(".md-mini-title");
  await p.click('.md-mini button[title="Queue"]');
  const queued = await p.$$eval(".md-queue li", (l) => l.length);
  if (queued !== 3) throw new Error(`queue of ${queued}`);
  await p.click('.md-mini button[title="Queue"]');
  // A playlist created in Clips stays there and does not appear in Music.
  const clips = await call("/p/media/library?path=/Media/Clips");
  const clip = clips.library.items.find((i) => i.kind === "video");
  const clipList = await call("/p/media/collections", {
    name: "Clip queue", kind: "playlist", gallery: "/Media/Clips",
    items: [{ library: "/Media/Clips", item: clip.id }],
  });
  if (clipList.error) throw new Error(clipList.error);
  const musicLists = await call("/p/media/collections?library=%2FMedia%2FMusic");
  const clipLists = await call("/p/media/collections?library=%2FMedia%2FClips");
  if (!musicLists.collections.some((c) => c.name === "Road trip") || musicLists.collections.some((c) => c.name === "Clip queue")) throw new Error("music playlists are not isolated");
  if (!clipLists.collections.some((c) => c.name === "Clip queue") || clipLists.collections.some((c) => c.name === "Road trip")) throw new Error("clip playlists are not isolated");
  await p.goto(`${BASE}/f/Media/Clips`);
  await p.waitForSelector(".md-shelf h2:text-is('Playlists') ~ .md-shelf-row .md-tile >> text=Clip queue");
  if (await p.$(".md-shelf h2:text-is('Playlists') ~ .md-shelf-row .md-tile >> text=Road trip")) throw new Error("music playlist appeared in Clips");

  // Only you, then deleted; the files stay.
  await p.goto(`${BASE}/f/Media/Music`);
  await p.click(".md-shelf h2:text-is('Playlists') ~ .md-shelf-row .md-tile >> text=Road trip");
  await p.waitForSelector(".mc-coll h1 >> text=Road trip");
  await p.click(".mc-coll .md-btn >> text=Shared");
  await p.waitForSelector(".mc-coll .md-btn >> text=Only you");
  await p.click(".mc-coll .md-btn >> text=Delete");
  await p.click(".mc-coll .md-btn.mc-danger");
  await p.waitForSelector(".mc-coll", { state: "detached" });
  if (!fs.existsSync(`${ws}/Media/Mixtape/Tapes/01 - Tape 1.flac`)) throw new Error("a file went with it");
});

await step("photos: a camera roll becomes a timeline with places, a lightbox with EXIF, favourites and albums", async () => {
  const dir = `${ws}/Media/Photos`;
  fs.mkdirSync(`${dir}/Rome trip`, { recursive: true });
  const picture = (file, colours, exif) => {
    execFileSync("magick", ["-size", "900x600", `gradient:${colours}`, `${dir}/${file}`]);
    if (exif) fs.writeFileSync(`${dir}/${file}`, withExif(fs.readFileSync(`${dir}/${file}`), exif));
  };
  picture("Rome trip/beach.jpg", "skyblue-sandybrown", { taken: "2024:07:14 18:03:22", gps: [41.9028, 12.4964], f: 2.8, exposure: [1, 250], iso: 100, focal: 24 });
  picture("Rome trip/dinner.jpg", "maroon-gold", { taken: "2024:07:14 21:10:05", gps: [41.8986, 12.4769], model: "Canon EOS R5" });
  picture("old.jpg", "gray-white", { taken: "2019:03:02 10:00:00", make: "Apple", model: "iPhone 8" });
  // A phone's HEIC (shown through ffmpeg), and a camera RAW (its own preview).
  execFileSync("magick", ["-size", "800x600", "gradient:navy-orange", `${dir}/phone.png`]);
  execFileSync("heif-enc", ["-q", "60", `${dir}/phone.png`, "-o", `${dir}/phone.heic`], { stdio: "ignore" });
  fs.rmSync(`${dir}/phone.png`);
  execFileSync("magick", ["-size", "1200x800", "plasma:fractal", `${dir}/preview.jpg`]);
  fs.writeFileSync(`${dir}/camera.nef`, Buffer.concat([Buffer.from("II*\0\x08\0\0\0junk-raw-sensor-data"), fs.readFileSync(`${dir}/preview.jpg`), Buffer.alloc(4096)]));
  fs.rmSync(`${dir}/preview.jpg`);
  fs.copyFileSync(`${ws}/Media/Clips/Garden/2026-05-01 Bees.mp4`, `${dir}/Rome trip/waves.mp4`);
  await call("/p/media/enable", { path: "/Media/Photos", kind: "photos" });
  // No map tiles from the internet in tests.
  await call("/p/media/prefs", { scope: "", prefs: { map_tiles: "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7" } });
  await p.goto(`${BASE}/f/Media/Photos`);
  await p.waitForSelector(".ph-tile", { timeout: 30_000 });
  await p.waitForFunction(() => document.querySelectorAll(".ph-tile").length === 6, null, { timeout: 30_000 });
  // Newest first, by when they were taken; one day holds the trip.
  const days = await p.$$eval(".ph-section h3", (l) => l.map((e) => e.textContent?.trim()));
  if (!days.some((d) => d.includes("2024") && d.includes("14"))) throw new Error(days.join(" | "));
  if (!days.at(-1).includes("2019")) throw new Error(`oldest last: ${days.join(" | ")}`);
  // Every tile shows a picture: HEIC and RAW previews included.
  await p.waitForFunction(() => [...document.querySelectorAll(".ph-tile img")].every((i) => i.complete && i.naturalWidth > 0), null, { timeout: 30_000 });
  await shot("photos-timeline");
  // The lightbox: EXIF, zoom, favourite, next.
  const lib = await call("/p/media/library?path=/Media/Photos");
  const beach = lib.library.items.find((i) => i.title === "beach");
  if (beach.photo?.camera !== "Canon EOS R5" || Math.abs(beach.photo.gps[0] - 41.9028) > 0.001) throw new Error(JSON.stringify(beach.photo));
  await p.click(`.ph-tile[data-item="${beach.id}"]`);
  await p.waitForSelector(".ph-box .ph-img");
  await p.keyboard.press("i");
  await p.waitForSelector(".ph-info >> text=Canon EOS R5");
  await p.waitForSelector(".ph-info >> text=f/2.8 · 1/250 s · ISO 100 · 24 mm");
  await p.waitForSelector(".ph-info >> text=41.90280");
  await shot("photos-lightbox");
  await p.click('.ph-box button[title="Zoom in (+)"]');
  await p.waitForFunction(() => /scale\((?!1\))/.test(document.querySelector(".ph-img")?.style.transform ?? ""));
  await p.keyboard.press("f");
  await p.waitForSelector('.ph-box button[title="Unfavourite (f)"]');
  await p.keyboard.press("ArrowRight");
  await p.waitForSelector(".ph-box-title >> text=/ 6/");
  await p.keyboard.press("Escape");
  await p.waitForSelector(".ph-box", { state: "detached" });
  // Favourites keep it.
  await p.click(".mc-node >> text=Favourites");
  await p.waitForFunction(() => document.querySelectorAll(".ph-tile").length === 1);
  // Two selected become an album; the trip's folder is an album already.
  await p.click(".mc-node >> text=Photos");
  await p.waitForSelector(".ph-tile");
  for (const t of ["beach", "dinner"]) {
    const it = lib.library.items.find((i) => i.title === t);
    await p.click(`.ph-cell:has(.ph-tile[data-item="${it.id}"]) .ph-check`);
  }
  await p.waitForSelector(".ph-selbar >> text=2 selected");
  await shot("photos-selection");
  await p.click(".ph-selbar .md-btn >> text=Add to album");
  await p.click(".mc-result >> text=New album");
  await p.fill('.mc-drawer input[aria-label="Name"]', "Rome");
  await p.click(".mc-drawer button[type=submit] >> text=Create with 2 items");
  await p.waitForSelector(".ph-selbar", { state: "detached" });
  await p.click(".mc-node >> text=Albums");
  await p.waitForSelector(".md-shelf >> text=Rome trip");
  await shot("photos-albums");
  await p.click(".md-tile >> text=Rome");
  await p.waitForFunction(() => document.querySelectorAll(".ph-tile").length === 2);
  await p.keyboard.press("Backspace");
  await p.click(".md-tile >> text=Rome trip");
  await p.waitForFunction(() => document.querySelectorAll(".ph-tile").length === 3);
  await p.keyboard.press("Backspace");
  // Places: the two Rome pictures gather into one pin of 2 at the start.
  await p.click(".mc-node >> text=Places");
  await p.waitForSelector(".ph-places >> text=2 of 5 photos have a place");
  await p.waitForSelector(".ph-pin");
  await shot("photos-places");
  // Years: a year at a glance; the database index finds by camera.
  await p.click(".mc-node >> text=Photos");
  await p.click(".ph-zoom button >> text=Years");
  await p.waitForSelector(".ph-section h3 >> text=2019");
  await shot("photos-years");
  const found = await call("/p/media/search?q=iPhone");
  if (found.items?.[0]?.title !== "old") throw new Error(JSON.stringify(found));
});

await step("no page errors", async () => {
  if (errors.length) throw new Error(errors.join(" | "));
});
await b.close();
console.log(failed ? "\nmedia tests FAILED" : "\nmedia tests passed");
process.exit(failed ? 1 : 0);
