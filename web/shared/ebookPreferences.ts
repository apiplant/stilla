export type EbookLayout = "two-page" | "single-page";

export interface EbookPreferences {
  layout: EbookLayout;
  pageTurn: boolean;
}

const key = "stilla.appearance.ebooks";
const defaults: EbookPreferences = { layout: "two-page", pageTurn: true };

export function ebookPreferences(): EbookPreferences {
  try {
    const value = JSON.parse(localStorage.getItem(key) ?? "null") as Partial<EbookPreferences> | null;
    return {
      layout: value?.layout === "single-page" ? "single-page" : defaults.layout,
      pageTurn: value?.pageTurn !== false,
    };
  } catch {
    return { ...defaults };
  }
}

export function saveEbookPreferences(value: EbookPreferences): void {
  try { localStorage.setItem(key, JSON.stringify(value)); } catch { /* storage disabled */ }
}
