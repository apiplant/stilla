import { For, Show, createSignal } from "solid-js";
import { ebookPreferences, saveEbookPreferences } from "../../../shared/ebookPreferences";
import { Icon } from "./Icon";
import { mediaTheme, mediaThemes, saveMediaTheme } from "./appearance";

const fits = [
  { id: "center", label: "Centered", detail: "Show the entire image." },
  { id: "crop", label: "Fill & crop", detail: "Fill the card, trimming the edges." },
] as const;

export type ArtworkFit = typeof fits[number]["id"];

export function GalleryAppearance(props: { artworkFit: ArtworkFit; onArtworkFit: (fit: ArtworkFit) => Promise<void>; ebookSettings?: boolean }) {
  const [selected, setSelected] = createSignal(mediaTheme());
  const [reading, setReading] = createSignal(ebookPreferences());
  const [saving, setSaving] = createSignal(false);
  const [note, setNote] = createSignal("");
  const updateReading = (change: Partial<ReturnType<typeof ebookPreferences>>) => {
    const next = { ...reading(), ...change };
    setReading(next);
    saveEbookPreferences(next);
  };
  const setFit = async (fit: ArtworkFit) => {
    if (saving() || props.artworkFit === fit) return;
    setSaving(true);
    setNote("");
    try {
      await props.onArtworkFit(fit);
      setNote("Artwork preference saved.");
    } catch {
      setNote("Could not save the artwork preference.");
    } finally {
      setSaving(false);
    }
  };

  return <>
    <section class="mc-appearance-section" aria-labelledby="media-theme-heading">
      <h3 id="media-theme-heading">Gallery theme</h3>
      <p class="set-row-desc">Applies to every gallery on this device.</p>
      <div class="mc-theme-grid" role="group" aria-labelledby="media-theme-heading">
        <For each={mediaThemes}>{(theme) => <button type="button" class="mc-theme-card" aria-label={theme.label}
          aria-pressed={selected() === theme.id ? "true" : "false"} onClick={() => {
            saveMediaTheme(theme.id);
            setSelected(theme.id);
          }}>
          <span class="mc-theme-preview" data-media-theme-preview={theme.id} aria-hidden="true">
            <span class="mc-theme-preview-header"><Icon name="film" size={13} /><b>Gallery</b><Icon name="search" size={11} /></span>
            <span class="mc-theme-preview-hero"><i /><i /><b><Icon name="play" size={9} /> Play</b></span>
            <span class="mc-theme-preview-shelf"><i /><i /><i /></span>
          </span>
          <span class="mc-theme-caption">
            <span><strong>{theme.label}</strong><small>{theme.detail}</small></span>
            <Show when={selected() === theme.id}><span class="mc-theme-check" aria-hidden="true"><Icon name="check" size={13} /></span></Show>
          </span>
        </button>}</For>
      </div>
    </section>
    <section class="mc-appearance-section" aria-labelledby="gallery-artwork-heading">
      <h3 id="gallery-artwork-heading">Gallery artwork</h3>
      <p class="set-row-desc">Controls how artwork fits its cards across this workspace.</p>
      <div class="mc-theme-grid" role="group" aria-labelledby="gallery-artwork-heading">
        <For each={fits}>{(fit) => <button type="button" class="mc-theme-card" aria-label={fit.label} disabled={saving()}
          aria-pressed={props.artworkFit === fit.id ? "true" : "false"} onClick={() => void setFit(fit.id)}>
          <span class="mc-fit-preview" data-fit={fit.id} aria-hidden="true"><i /></span>
          <span class="mc-theme-caption">
            <span><strong>{fit.label}</strong><small>{fit.detail}</small></span>
            <Show when={props.artworkFit === fit.id}><span class="mc-theme-check" aria-hidden="true"><Icon name="check" size={13} /></span></Show>
          </span>
        </button>}</For>
      </div>
      <Show when={note()}><p class="set-note" role="status">{note()}</p></Show>
    </section>
    <Show when={props.ebookSettings}>
      <section class="mc-appearance-section" aria-labelledby="ebook-reading-heading">
        <h3 id="ebook-reading-heading">eBook reading</h3>
        <p class="set-row-desc">Choose a page layout and the page turn effect for this device.</p>
        <div class="mc-ebook-layouts" role="group" aria-label="eBook page layout">
          <button type="button" class="mc-ebook-layout" aria-pressed={reading().layout === "two-page" ? "true" : "false"} onClick={() => updateReading({ layout: "two-page" })}>
            <span class="mc-ebook-layout-preview spread" aria-hidden="true"><i /><i /></span>
            <span><strong>Two pages</strong><small>Read a full spread like an open book</small></span>
            <Show when={reading().layout === "two-page"}><Icon name="check" size={16} /></Show>
          </button>
          <button type="button" class="mc-ebook-layout" aria-pressed={reading().layout === "single-page" ? "true" : "false"} onClick={() => updateReading({ layout: "single-page" })}>
            <span class="mc-ebook-layout-preview single" aria-hidden="true"><i /></span>
            <span><strong>One page</strong><small>Focus on one page at a time</small></span>
            <Show when={reading().layout === "single-page"}><Icon name="check" size={16} /></Show>
          </button>
        </div>
        <label class="mc-ebook-page-turn">
          <span class="mc-ebook-page-turn-icon"><Icon name="book" size={18} /></span>
          <span><strong>Page turning effect</strong><small>Animate page turns with a soft paper flip.</small></span>
          <input type="checkbox" checked={reading().pageTurn} onChange={(event) => updateReading({ pageTurn: event.currentTarget.checked })} />
        </label>
      </section>
    </Show>
  </>;
}
