import { createSignal, Show } from "solid-js";

export type CropRect = { x: number; y: number; w: number; h: number };

export function CroppedArtwork(p: { src: string; crop?: CropRect; class?: string; alt?: string; loading?: "lazy" | "eager" }) {
  let frame!: HTMLSpanElement;
  const [size, setSize] = createSignal({ w: 1, h: 1, iw: 1, ih: 1 });
  let observer: ResizeObserver | undefined;
  const measure = () => {
    if (!frame) return;
    setSize(s => ({ ...s, w: frame.clientWidth || 1, h: frame.clientHeight || 1 }));
  };
  const style = () => {
    const c = crop();
    const s = size();
    if (!c || !s.iw || !s.ih) return {};
    // Fit the complete selected rectangle inside the gallery frame.
    const scale = Math.min(s.w / (s.iw * c.w), s.h / (s.ih * c.h));
    const width = s.iw * scale, height = s.ih * scale;
    return { width: `${width}px`, height: `${height}px`, left: `${s.w / 2 - (c.x + c.w / 2) * width}px`, top: `${s.h / 2 - (c.y + c.h / 2) * height}px` };
  };
  const crop = () => p.crop && (p.crop.x > 0.0001 || p.crop.y > 0.0001 || p.crop.w < 0.9999 || p.crop.h < 0.9999) ? p.crop : undefined;
  const square = () => {
    const c = crop(), s = size();
    const ratio = c ? (s.iw * c.w) / (s.ih * c.h) : s.iw / s.ih;
    return Math.abs(ratio - 1) < 0.03;
  };
  const loaded = (e: Event & { currentTarget: HTMLImageElement }) => setSize(s => ({ ...s, iw: e.currentTarget.naturalWidth || 1, ih: e.currentTarget.naturalHeight || 1 }));
  return <Show when={crop()} fallback={<img class={`${p.class ?? ""}${square() ? " md-art-square" : ""}`} src={p.src} alt={p.alt ?? ""} loading={p.loading ?? "lazy"} onLoad={loaded} />}>
    <span class={`md-crop-art${p.class ? ` ${p.class}` : ""}`} ref={el => {
      frame = el;
      observer = new ResizeObserver(measure);
      observer.observe(el);
      measure();
    }}>
      <img class={`md-crop-art-image${square() ? " md-art-square" : ""}`} src={p.src} alt={p.alt ?? ""} loading={p.loading ?? "lazy"} onLoad={loaded} style={style()} />
    </span>
  </Show>;
}

/** Drag across the artwork to choose the area used by gallery tiles. */
export function CropSelection(p: {
  src: string;
  title: string;
  initial?: CropRect;
  onClose: () => void;
  onSave: (crop: CropRect) => void;
}) {
  let stage!: HTMLDivElement;
  let image!: HTMLImageElement;
  const [crop, setCrop] = createSignal<CropRect>(p.initial ?? { x: 0, y: 0, w: 1, h: 1 });
  const [drag, setDrag] = createSignal<{ mode: "draw" | "resize"; anchor: { x: number; y: number }; corner?: string }>();
  const [dragBase, setDragBase] = createSignal<CropRect>();
  const imageBox = () => {
    if (!stage || !image) return { left: 0, top: 0, width: 1, height: 1 };
    const s = stage.getBoundingClientRect();
    const i = image.getBoundingClientRect();
    return { left: i.left - s.left, top: i.top - s.top, width: i.width, height: i.height };
  };
  const point = (e: PointerEvent) => {
    const r = image.getBoundingClientRect();
    return { x: Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)), y: Math.max(0, Math.min(1, (e.clientY - r.top) / r.height)) };
  };
  const down = (e: PointerEvent) => {
    const target = e.target as HTMLElement;
    const corner = target.dataset.corner;
    if (target !== image && !corner) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    const at = point(e);
    const c = crop();
    setDragBase(c);
    if (corner) {
      const anchors = { nw: { x: c.x + c.w, y: c.y + c.h }, ne: { x: c.x, y: c.y + c.h }, sw: { x: c.x + c.w, y: c.y }, se: { x: c.x, y: c.y } };
      setDrag({ mode: "resize", anchor: anchors[corner as keyof typeof anchors], corner });
    } else setDrag({ mode: "draw", anchor: at });
  };
  const move = (e: PointerEvent) => {
    const active = drag();
    if (!active) return;
    const end = point(e);
    const x = Math.min(active.anchor.x, end.x), y = Math.min(active.anchor.y, end.y);
    let w = Math.abs(end.x - active.anchor.x), h = Math.abs(end.y - active.anchor.y);
    if (active.mode === "resize") {
      w = Math.max(0.01, w);
      h = Math.max(0.01, h);
      setCrop({ x: Math.min(1 - w, x), y: Math.min(1 - h, y), w, h });
    } else setCrop({ x, y, w, h });
  };
  const up = () => {
    if (drag()?.mode === "draw" && (crop().w < 0.01 || crop().h < 0.01)) setCrop(dragBase() ?? { x: 0, y: 0, w: 1, h: 1 });
    setDrag(undefined);
    setDragBase(undefined);
  };
  const box = () => {
    const b = imageBox(), c = crop();
    return { left: `${b.left + c.x * b.width}px`, top: `${b.top + c.y * b.height}px`, width: `${c.w * b.width}px`, height: `${c.h * b.height}px` };
  };
  return <div class="mc-scrim md-crop-scrim" onClick={p.onClose}>
    <section class="md-crop-dialog md-crop-select" role="dialog" aria-modal="true" aria-label="Select artwork area" onClick={(e) => e.stopPropagation()}>
      <header><div><strong>Select artwork area</strong><small>{p.title} · drag over the image, then adjust the corners</small></div><button type="button" class="mc-icon-btn" onClick={p.onClose} aria-label="Close">×</button></header>
      <div class="md-crop-stage" ref={stage} onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={up}>
        <img ref={image} src={p.src} alt="Artwork to crop" draggable={false} />
        <div class="md-crop-selection" style={box()}>
          <button type="button" aria-label="Resize crop from top left" data-corner="nw" />
          <button type="button" aria-label="Resize crop from top right" data-corner="ne" />
          <button type="button" aria-label="Resize crop from bottom left" data-corner="sw" />
          <button type="button" aria-label="Resize crop from bottom right" data-corner="se" />
        </div>
      </div>
      <footer><button type="button" class="md-btn" onClick={() => setCrop({ x: 0, y: 0, w: 1, h: 1 })}>Select all</button><span class="md-grow"/><button type="button" class="md-btn" onClick={p.onClose}>Cancel</button><button type="button" class="md-btn primary" onClick={() => p.onSave(crop())}>Use selection</button></footer>
    </section>
  </div>;
}
