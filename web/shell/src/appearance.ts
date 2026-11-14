export const filesThemes = [
  { id: "system", label: "System", detail: "Follows your device" },
  { id: "light", label: "Light", detail: "White and cobalt" },
  { id: "dark", label: "Dark", detail: "Charcoal and blue" },
  { id: "parchment", label: "Parchment", detail: "Cream and terracotta" },
  { id: "sage", label: "Sage", detail: "Soft green and moss" },
  { id: "mist", label: "Mist", detail: "Pale blue and teal" },
  { id: "midnight", label: "Midnight", detail: "Navy and ice blue" },
  { id: "dusk", label: "Dusk", detail: "Aubergine and lilac" },
] as const;

export type FilesTheme = typeof filesThemes[number]["id"];
const key = "stilla.theme.files";

export function filesTheme(): FilesTheme {
  let value = document.documentElement.dataset.filesTheme;
  try { value ??= localStorage.getItem(key) ?? undefined; } catch { /* storage disabled */ }
  return filesThemes.find((theme) => theme.id === value)?.id ?? "system";
}

export function applyFilesTheme(value = filesTheme()) {
  document.documentElement.dataset.filesTheme = value;
}

export function saveFilesTheme(value: FilesTheme) {
  applyFilesTheme(value);
  try { localStorage.setItem(key, value); } catch { /* storage disabled */ }
}
