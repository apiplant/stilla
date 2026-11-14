// The fragment belongs to the gallery. The shell still routes the library path.
import { createSignal, onCleanup } from "solid-js";

const fields = ["mode", "id", "collection", "folder", "photo", "photoLibrary", "person", "personSheet", "track", "trackLibrary"] as const;
type Field = typeof fields[number];
export type GalleryLocation = Partial<Record<Field, string>>;

function readLocation(): GalleryLocation {
  if (!window.location.hash.startsWith("#media?")) return {};
  const params = new URLSearchParams(window.location.hash.slice(7));
  const route: GalleryLocation = {};
  for (const field of fields) {
    const value = params.get(field);
    if (value !== null) route[field] = value;
  }
  return route;
}

export function useGalleryLocation() {
  const libraryUrl = window.location.pathname + window.location.search;
  const [location, setLocation] = createSignal(readLocation());
  const onLocation = () => {
    if (window.location.pathname + window.location.search === libraryUrl) setLocation(readLocation());
  };
  window.addEventListener("popstate", onLocation);
  window.addEventListener("hashchange", onLocation);
  onCleanup(() => {
    window.removeEventListener("popstate", onLocation);
    window.removeEventListener("hashchange", onLocation);
  });

  const go = (route: GalleryLocation, replace = false) => {
    const params = new URLSearchParams();
    for (const field of fields) {
      const value = route[field];
      if (value !== undefined && (field !== "mode" || value !== "home")) params.set(field, value);
    }
    const hash = params.size ? `#media?${params}` : "";
    if (window.location.hash === hash) return;
    const previous = replace ? history.state?.mediaFrom : window.location.hash;
    const state = { ...history.state, mediaFrom: previous };
    if (replace) history.replaceState(state, "", libraryUrl + hash);
    else history.pushState(state, "", libraryUrl + hash);
    setLocation(readLocation());
  };

  const back = (fallback: GalleryLocation) => {
    if (typeof history.state?.mediaFrom === "string") history.back();
    else go(fallback, true);
  };

  return { location, go, back };
}
