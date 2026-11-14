export const mediaThemes = [
  { id: "cinema", label: "Cinema", detail: "Signature blue" },
  { id: "ocean", label: "Ocean", detail: "Deep blue and aqua" },
  { id: "plum", label: "Plum", detail: "Berry and lilac" },
  { id: "ember", label: "Ember", detail: "Charcoal and copper" },
  { id: "forest", label: "Forest", detail: "Pine and mint" },
  { id: "noir", label: "Noir", detail: "Graphite and silver" },
  { id: "indigo", label: "Indigo", detail: "Ink and periwinkle" },
] as const;

export type MediaTheme = typeof mediaThemes[number]["id"];
const key = "stilla.theme.media";

export function mediaTheme(): MediaTheme {
  let value = document.documentElement.dataset.mediaTheme;
  try { value ??= localStorage.getItem(key) ?? undefined; } catch { /* storage disabled */ }
  return mediaThemes.find((theme) => theme.id === value)?.id ?? "cinema";
}

export function applyMediaTheme(value = mediaTheme()) {
  document.documentElement.dataset.mediaTheme = value;
}

export function saveMediaTheme(value: MediaTheme) {
  applyMediaTheme(value);
  try { localStorage.setItem(key, value); } catch { /* storage disabled */ }
}
