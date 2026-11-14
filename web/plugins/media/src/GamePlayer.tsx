import { Icon } from "./Icon";
import type { Sdk } from "@stilla/sdk";
import { createEffect, createSignal, onCleanup } from "solid-js";

const CORE_BY_SYSTEM: Record<string, string> = {
  "Game Boy": "mgba",
  "Game Boy Color": "mgba",
  "Game Boy Advance": "mgba",
  "Nintendo Entertainment System": "nestopia",
  "Super Nintendo": "snes9x",
  "Nintendo 64": "mupen64plus_next",
  "Sega Genesis": "genesis_plus_gx",
  "Master System": "genesis_plus_gx",
  "Game Gear": "genesis_plus_gx",
  "Atari Lynx": "handy",
  "Neo Geo Pocket": "mednafen_ngp",
  WonderSwan: "mednafen_wswan",
  "Virtual Boy": "mednafen_vb",
  "Nintendo DS": "melonds",
  "Atari 2600": "stella2014",
  "Atari 7800": "prosystem",
  "Fairchild Channel F": "freechaf",
  Intellivision: "freeintv",
  ColecoVision: "gearcoleco",
  Vectrex: "vecx",
  "Atari Jaguar": "virtualjaguar",
  PlayStation: "mednafen_psx_hw",
};

/** RetroArch's WebAssembly frontend, hosted by this media plugin. */
export function GamePlayer(p: { sdk: Sdk; title: string; file: string; system: string; onClose: () => void }) {
  const [frame, setFrame] = createSignal<HTMLIFrameElement>();
  const [player, setPlayer] = createSignal<HTMLElement>();
  const [menuOpen, setMenuOpen] = createSignal(false);
  const [ready, setReady] = createSignal(false);
  const [paused, setPaused] = createSignal(false);
  const [showHint, setShowHint] = createSignal(false);
  let pausedByMenu = false;
  let observer: MutationObserver | undefined;
  let poll: number | undefined;
  const trigger = (id: string) => {
    const target = frame()?.contentDocument?.getElementById(id) as HTMLElement | null;
    if (target && !target.classList.contains("disabled")) target.click();
  };
  const fullscreen = () => void player()?.requestFullscreen();
  const isPaused = () => frame()?.contentDocument?.getElementById("pause")?.textContent?.trim() === "Resume";
  const openMenu = () => {
    if (menuOpen()) return;
    pausedByMenu = ready() && !isPaused();
    if (pausedByMenu) trigger("pause");
    setMenuOpen(true);
  };
  const closeMenu = () => {
    if (!menuOpen()) return;
    if (pausedByMenu && isPaused()) trigger("pause");
    pausedByMenu = false;
    setMenuOpen(false);
  };
  const menu = () => menuOpen() ? closeMenu() : openMenu();
  createEffect(() => frame(), (iframe) => {
    if (!iframe) return;
    let hintTimer: number | undefined;
    const key = (event: KeyboardEvent) => {
      if (event.key.toLowerCase() !== "m" || event.altKey || event.ctrlKey || event.metaKey) return;
      if ((event.target as HTMLElement)?.matches("input,textarea,[contenteditable=true]")) return;
      event.preventDefault();
      menu();
    };
    const inspect = () => {
      try {
        const doc = iframe.contentDocument;
        if (!doc) return;
        setPaused(doc.body.classList.contains("paused"));
        if (doc.getElementById("menubutton")?.classList.contains("disabled")) return;
        if (ready()) return;
        setReady(true);
        setShowHint(true);
        hintTimer = window.setTimeout(() => setShowHint(false), 7000);
      } catch { /* the same-origin embedded player is required for controls */ }
    };
    const attach = () => {
      iframe.contentDocument?.addEventListener("keydown", key);
      observer = new MutationObserver(inspect);
      try {
        const button = iframe.contentDocument?.getElementById("menubutton");
        if (button) observer.observe(button, { attributes: true, attributeFilter: ["class"] });
      } catch { /* loaded below by the polling fallback */ }
      poll = window.setInterval(inspect, 500);
    };
    window.addEventListener("keydown", key);
    iframe.addEventListener("load", attach);
    onCleanup(() => {
      window.removeEventListener("keydown", key);
      iframe.removeEventListener("load", attach);
      iframe.contentDocument?.removeEventListener("keydown", key);
      observer?.disconnect();
      if (poll) window.clearInterval(poll);
      if (hintTimer) window.clearTimeout(hintTimer);
    });
  });
  const rom = new URL(p.sdk.client.rawUrl(p.file), window.location.origin).href;
  const src = new URL("/plugins/media/ui/retroarch/index.html", window.location.origin);
  src.searchParams.set("core", CORE_BY_SYSTEM[p.system] ?? "autodetect");
  src.searchParams.set("rom", rom);
  src.searchParams.set("noautorefocus", "1");
  return (
    <section ref={setPlayer} class="md-game-player" aria-label={`Playing ${p.title}`} onClick={(e) => { if (e.target === e.currentTarget) closeMenu(); }}>
      <iframe ref={setFrame} class="md-game-frame" src={src.href} title={`RetroArch: ${p.title}`} allow="autoplay; fullscreen; gamepad" allowfullscreen />
      <div class={`md-game-hint${showHint() ? " on" : ""}`}>Press <kbd>M</kbd> to open the game menu</div>
      <aside class={`md-game-drawer${menuOpen() ? " open" : ""}`} aria-hidden={menuOpen() ? "false" : "true"}>
        <header class="md-game-drawer-head"><div><small>NOW PLAYING</small><strong>{p.title}</strong><span>{p.system}</span></div><button type="button" aria-label="Close menu" onClick={closeMenu}>×</button></header>
        <div class="md-game-actions">
          <button class="md-game-back" onClick={p.onClose}><span>←</span>Back to gallery</button>
          <div class="md-game-action-row">
            <button onClick={() => trigger("pause")}><span>{paused() ? "▶" : "Ⅱ"}</span>{paused() ? "Resume" : "Pause"}</button>
            <button onClick={fullscreen}><span>⛶</span>Fullscreen</button>
          </div>
          <h3>Save &amp; load</h3>
          <button onClick={() => trigger("savestate")}><span>◉</span>Save state<kbd>F2</kbd></button>
          <button onClick={() => trigger("loadstate")}><span>↶</span>Load state<kbd>F3</kbd></button>
          <button onClick={() => trigger("undosavestate")}><span>↩</span>Undo state save</button>
          <button onClick={() => trigger("undoloadstate")}><span>↪</span>Undo state load</button>
          <button onClick={() => trigger("exportstate")}><span>⇧</span>Export state</button>
          <button onClick={() => trigger("importstate")}><span>⇩</span>Import state</button>
          <button onClick={() => trigger("savegame")}><span>▣</span>Save in-game data</button>
          <button onClick={() => trigger("exportsave")}><span>⇧</span>Export SRAM</button>
          <button onClick={() => trigger("importsave")}><span>⇩</span>Import SRAM</button>
          <button onClick={() => trigger("savesbutton")}><span>◷</span>Manage saves</button>
          <button onClick={() => trigger("statesbutton")}><span>◷</span>Manage save states</button>
          <h3>Game tools</h3>
          <button onClick={() => trigger("takescreenshot")}><span>▧</span>Take screenshot<kbd>F4</kbd></button>
          <button onClick={() => trigger("screenshotsbutton")}><span>▤</span>View screenshots</button>
          <button onClick={() => trigger("keybindsbutton")}><span>⌘</span>Controls &amp; key bindings</button>
          <button onClick={() => trigger("menubutton")}><span>⚙</span>RetroArch quick menu</button>
          <button onClick={() => trigger("resetbutton")}><span>⟳</span>Reset game</button>
          <button onClick={() => trigger("consolebutton")}><span>⌁</span>Console</button>
        </div>
        <footer><span class={ready() ? "live" : "loading"} />{ready() ? "Game running" : "Starting game…"}<kbd>M</kbd><span>close</span></footer>
      </aside>
      {menuOpen() && <button class="md-game-scrim" aria-label="Close game menu" onClick={closeMenu} />}
    </section>
  );
}
