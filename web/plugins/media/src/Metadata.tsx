import { For, Show, createSignal, onCleanup } from "solid-js";
import type { Sdk } from "@stilla/sdk";
import { artUrl, type Item } from "./api";
import { Icon } from "./Icon";
import { Drawer, json } from "./Panels";
import { CropSelection, type CropRect } from "./CropSelection";

type Values = Record<string, unknown>;
type Field = { key: string; label: string; type?: "text" | "integer" | "number" | "list" | "textarea" | "gps" };
export type CollectionMetadata = { id: string; name: string; overview?: string; poster?: string };

const title: Field = { key: "title", label: "Title" };
const year: Field = { key: "year", label: "Year", type: "integer" };
const artist: Field = { key: "artist", label: "Artist" };
const genres: Field = { key: "genres", label: "Genres (comma separated)", type: "list" };
const overview: Field = { key: "overview", label: "Description", type: "textarea" };
const date: Field = { key: "date", label: "Date (YYYY-MM-DD)" };
const photoFields: Field[] = [
  { key: "photo.description", label: "Photo description", type: "textarea" },
  { key: "photo.tags", label: "Keywords (comma separated)", type: "list" },
  { key: "photo.taken", label: "Taken (ISO date and time)" },
  { key: "photo.gps", label: "Latitude, longitude", type: "gps" },
  ...([
    ["camera", "Camera"], ["lens", "Lens"], ["exposure", "Exposure"], ["aperture", "Aperture"],
    ["focal", "Focal length"], ["software", "Software"], ["artist", "Photographer"], ["copyright", "Copyright"],
    ["program", "Exposure program"], ["metering", "Metering"], ["white_balance", "White balance"], ["flash", "Flash"],
  ] as const).map(([key, label]) => ({ key: `photo.${key}`, label })),
  { key: "photo.iso", label: "ISO", type: "integer" },
];

export const hasMetadataEditor = (item: Item) => ["movie", "video", "episode", "photo", "track", "album", "show", "game", "ebook"].includes(item.kind);

function itemFields(item: Item): Field[] {
  const fields = [title, overview];
  if (item.kind === "photo") return [title, ...photoFields];
  fields.push(year, genres);
  if (item.kind === "track" || item.kind === "album") fields.push(artist);
  if (item.kind === "ebook") fields.push({ ...artist, label: "Author" });
  if (item.kind === "track") fields.push({ key: "number", label: "Track number", type: "integer" }, { key: "disc", label: "Disc number", type: "integer" });
  if (item.kind === "video") fields.push(date);
  if (["movie", "video", "episode", "show", "game"].includes(item.kind)) {
    fields.push({ key: "people", label: "Cast and crew (comma separated)", type: "list" }, { key: "rating", label: "Rating", type: "number" });
  }
  if (item.kind !== "video") fields.push({ key: "link", label: "Reference URL" });
  if (item.ids?.tmdb || ["movie", "show"].includes(item.kind)) fields.push({ key: "ids.tmdb", label: "TMDB ID" });
  if (item.ids?.imdb || ["movie", "show"].includes(item.kind)) fields.push({ key: "ids.imdb", label: "IMDb ID" });
  return fields;
}

function valueAt(values: Values, key: string) {
  const [root, child] = key.split(".");
  const value = values[root!];
  const actual = child ? (value as Values | undefined)?.[child] : value;
  return Array.isArray(actual) ? actual.join(", ") : actual == null ? "" : String(actual);
}

function parse(field: Field, raw: string): unknown {
  const value = raw.trim();
  if (field.type === "list") return value.split(",").map((part) => part.trim()).filter(Boolean);
  if (field.type === "gps") {
    if (!value) return null;
    const pair = value.split(",").map((part) => part.trim());
    if (pair.length !== 2 || pair.some((part) => !part || !Number.isFinite(Number(part)))) throw new Error("Enter latitude and longitude separated by a comma.");
    return pair.map(Number);
  }
  if (field.type === "integer" || field.type === "number") return value ? Number(value) : null;
  if (field.type === "textarea" || field.key === "title" || field.key === "name") return value;
  return value || null;
}

export function MetadataEditor(p: {
  sdk: Sdk;
  target: { library: string; item: Item } | { collection: CollectionMetadata };
  onClose: () => void;
  onSaved: () => void | Promise<void>;
  crop?: CropRect;
  onCrop?: (crop: CropRect | null) => void | Promise<void>;
}) {
  const item = "item" in p.target ? p.target.item : undefined;
  const collection = "collection" in p.target ? p.target.collection : undefined;
  const [initial, setInitial] = createSignal((item ?? collection) as unknown as Values);
  const fields: Field[] = item ? itemFields(item) : [{ key: "name", label: "Name" }, overview];
  const query = item && "library" in p.target
    ? new URLSearchParams({ path: p.target.library, id: item.id })
    : new URLSearchParams({ id: collection!.id });
  const api = `/p/media/${item ? "item" : "collection"}`;
  const metadata = `${api}/metadata?${query}`;
  const [stored, setStored] = createSignal<Values>(collection ? { name: collection.name, overview: collection.overview ?? "" } : {});
  const [loading, setLoading] = createSignal(!!item);
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal("");
  const [artwork, setArtwork] = createSignal<File | Blob>();
  const [preview, setPreview] = createSignal("");
  const [crop, setCrop] = createSignal<CropRect | undefined>(p.crop);
  const [cropTouched, setCropTouched] = createSignal(false);
  const [selectingCrop, setSelectingCrop] = createSignal(false);
  const [sidecar, setSidecar] = createSignal("");
  let uploadInput!: HTMLInputElement;

  if (item) void json<{ fields: Values; path: string; detected?: Values }>(p.sdk, metadata).then(
    (response) => {
      const { track_order: _order, ...fields } = response.fields;
      setStored(fields);
      setSidecar(response.path);
      if (item.kind === "photo") {
        setInitial({ ...initial(), photo: { ...response.detected, ...item.photo, ...(response.fields.photo as Values | undefined) } });
      }
      setLoading(false);
    },
    (e) => setError(String(e.message ?? e)),
  );
  onCleanup(() => { if (preview()) URL.revokeObjectURL(preview()); });

  const choose = (file: Blob | undefined) => {
    if (!file || busy()) return;
    if (file.type && !file.type.startsWith("image/")) {
      setError("Choose an image file.");
      return;
    }
    if (preview()) URL.revokeObjectURL(preview());
    setArtwork(file);
    setPreview(URL.createObjectURL(file));
    if (item && p.onCrop) { setCrop(undefined); setCropTouched(true); }
    setError("");
  };
  const paste = async () => {
    try {
      for (const entry of await navigator.clipboard.read()) {
        const type = entry.types.find((type) => type.startsWith("image/"));
        if (type) { choose(await entry.getType(type)); return; }
      }
      setError("The clipboard does not contain an image.");
    } catch {
      setError("Paste an image into the artwork area with your keyboard, or choose a file.");
    }
  };
  const save = async (e: SubmitEvent & { currentTarget: HTMLFormElement }) => {
    e.preventDefault();
    const form = new FormData(e.currentTarget);
    setError("");
    setBusy(true);
    try {
      const overrides: Values = { ...stored() };
      let changed = false;
      for (const field of fields) {
        const value = String(form.get(field.key) ?? "");
        if (value === valueAt(initial(), field.key)) continue;
        changed = true;
        const [root, child] = field.key.split(".") as [string, string?];
        const parsed = parse(field, value);
        if (child) {
          const group = { ...(root === "ids" ? (initial().ids as Values | undefined) : undefined), ...(overrides[root] as Values | undefined) };
          if (root === "ids" && parsed === null) delete group[child];
          else group[child] = parsed;
          overrides[root] = group;
        } else {
          overrides[root] = parsed;
        }
      }
      if (changed && JSON.stringify(overrides) !== JSON.stringify(stored())) {
        await json(p.sdk, metadata, overrides);
        setStored(overrides);
      }
      const file = artwork();
      if (file) {
        const response = await p.sdk.fetch(`${api}/icon?${query}`, { method: "POST", body: file });
        if (!response.ok) {
          const body = await response.json().catch(() => ({}));
          throw new Error(body.error ?? response.statusText);
        }
      }
      if (cropTouched()) await p.onCrop?.(crop() ?? null);
      await p.onSaved();
      p.onClose();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div class="mc-metadata-overlay">
    <Drawer title={`Edit ${item?.kind === "track" ? "song" : item?.kind === "video" ? "clip" : item?.kind === "show" ? "TV show" : item?.kind ?? "collection"}`} onClose={() => { if (!busy()) p.onClose(); }}>
      <form class="mc-form mc-metadata-form" onSubmit={save} onPaste={(e) => {
        const file = Array.from(e.clipboardData?.files ?? []).find((file) => file.type.startsWith("image/"));
        if (file) { e.preventDefault(); choose(file); }
      }}>
        <div class="mc-artwork-edit" tabindex={0} aria-label="Artwork" onDragOver={(e) => e.preventDefault()} onDrop={(e) => {
          e.preventDefault();
          choose(e.dataTransfer?.files[0]);
        }}>
          <Show when={preview() || artUrl(p.sdk, item?.poster ?? collection?.poster, 240)} fallback={<span class="mc-artwork-preview"><Icon name="image" size={24} /></span>}>
            {(src) => <img class="mc-artwork-preview" src={src()} alt="Artwork preview" />}
          </Show>
          <div>
            <strong>Artwork</strong>
            <p class="md-muted">Drop or paste an image here.</p>
            <div class="mc-artwork-actions">
              <div class="mc-artwork-action-row">
                <button type="button" class="mc-btn" disabled={busy()} onClick={() => uploadInput.click()}>Choose image</button>
                <Show when={typeof navigator.clipboard?.read === "function"}>
                  <button type="button" class="mc-btn" disabled={busy()} onClick={() => void paste()}>Paste image</button>
                </Show>
              </div>
              <Show when={item && p.onCrop && (preview() || item.poster)}>
                <div class="mc-artwork-action-row">
                  <button type="button" class="mc-btn" disabled={busy()} onClick={() => setSelectingCrop(true)}>Select crop</button>
                  <Show when={crop()}><button type="button" class="mc-btn" disabled={busy()} onClick={() => { setCrop(undefined); setCropTouched(true); }}>Reset crop</button></Show>
                </div>
              </Show>
            </div>
            <input ref={(el) => (uploadInput = el)} type="file" hidden accept="image/*" onChange={(e) => choose(e.currentTarget.files?.[0])} />
          </div>
        </div>
        <fieldset class="mc-metadata-fields" disabled={loading() || busy()}>
        <For each={fields}>
          {(field) => (
            <label class="mc-metadata-field">
              <span>{field.label}</span>
              <Show when={field.type === "textarea"} fallback={
                <input class="mc-input" name={field.key} value={valueAt(initial(), field.key)}
                  required={field.key === "title" || field.key === "name"}
                  type={field.type === "integer" || field.type === "number" ? "number" : "text"}
                  step={field.type === "number" ? "any" : undefined} min={field.type === "integer" ? 0 : undefined} />
              }>
                <textarea class="mc-input" rows={3} name={field.key} value={valueAt(initial(), field.key)} />
              </Show>
            </label>
          )}
        </For>
        </fieldset>
        <Show when={sidecar()}>{(path) => <p class="md-muted mc-sidecar-path">{path()}</p>}</Show>
        <Show when={error()}>{(message) => <p class="mc-error" role="alert">{message()}</p>}</Show>
        <button class="mc-btn primary" type="submit" disabled={loading() || busy()}>{busy() ? "Saving…" : "Save changes"}</button>
      </form>
    </Drawer>
    <Show when={selectingCrop()}>
      <CropSelection src={preview() || artUrl(p.sdk, item?.poster, 1600) || ""} title={item?.title ?? "Artwork"} initial={crop()} onClose={() => setSelectingCrop(false)} onSave={(value) => { setCrop(value); setCropTouched(true); setSelectingCrop(false); }} />
    </Show>
    </div>
  );
}
