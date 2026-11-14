// A small history router: the shell has a handful of routes (doc 05), and
// owning this keeps it independent of a router still in prerelease.

import { createSignal } from "solid-js";

const [location, setLocation] = createSignal({
  pathname: window.location.pathname,
  search: window.location.search,
});

window.addEventListener("popstate", () => {
  const { pathname, search } = window.location;
  // Plugins can own the fragment without remounting the shell's current view.
  const current = location();
  if (current.pathname !== pathname || current.search !== search) setLocation({ pathname, search });
});

export { location };

export function navigate(to: string, opts: { replace?: boolean } = {}) {
  const url = new URL(to, window.location.origin);
  if (opts.replace) history.replaceState(null, "", url);
  else history.pushState(null, "", url);
  setLocation({ pathname: url.pathname, search: url.search });
}

/** `/f/Work/Spec.sdoc` → `/Work/Spec.sdoc`. */
export function filePath(pathname: string): string | undefined {
  if (pathname === "/f" || pathname === "/f/") return "/";
  if (!pathname.startsWith("/f/")) return undefined;
  const decoded = pathname
    .slice(2)
    .split("/")
    .map((s) => decodeURIComponent(s))
    .join("/");
  return decoded.replace(/\/+$/, "") || "/";
}

export function fileHref(path: string): string {
  return "/f" + path.split("/").map(encodeURIComponent).join("/").replace(/^\/\//, "/");
}
