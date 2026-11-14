const key = "stilla.servers";
const fragment = "#stilla-servers=";

function serverOrigin(value: string) {
  try {
    const url = new URL(value.trim());
    if (["http:", "https:"].includes(url.protocol) && !url.username && !url.password
        && url.pathname === "/" && !url.search && !url.hash) return url.origin;
  } catch { /* use the same message for invalid syntax and unsupported origins */ }
  throw new Error("Enter a server origin, such as http://localhost:8640.");
}

function origins(values: unknown): string[] {
  if (!Array.isArray(values)) return [];
  return values.slice(0, 32).flatMap((value) => {
    try { return typeof value === "string" ? [serverOrigin(value)] : []; }
    catch { return []; }
  });
}

function storedServers() {
  try { return origins(JSON.parse(localStorage.getItem(key) ?? "[]")); }
  catch { return []; }
}

function remember(values: string[]) {
  const servers = [...new Set([window.location.origin, ...values])].slice(0, 32);
  try { localStorage.setItem(key, JSON.stringify(servers)); } catch { /* storage disabled */ }
  return servers;
}

export function restoreServers() {
  if (!window.location.hash.startsWith(fragment)) return;
  try {
    const incoming = JSON.parse(decodeURIComponent(window.location.hash.slice(fragment.length)));
    remember([...storedServers(), ...origins(incoming)]);
  } catch { /* malformed server list */ }
  history.replaceState(history.state, "", window.location.pathname + window.location.search);
}

export function savedServers(): string[] {
  const current = window.location.origin;
  return [current, ...storedServers().filter((server) => server !== current)];
}

export function connectServer(value: string) {
  const target = serverOrigin(value);
  if (target === window.location.origin) return false;
  const list = remember([target, ...savedServers()]);
  // Only origins travel with the navigation. The destination uses its own session.
  window.location.assign(target + "/f/" + fragment + encodeURIComponent(JSON.stringify(list)));
  return true;
}
