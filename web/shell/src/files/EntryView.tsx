// The entries of a folder (or of Starred, Recent, Search) as a list or a
// grid. Virtualised: only the rows in view are in the DOM, so a folder of
// 100k files scrolls like one of ten (doc 13 M1 DoD).

import { For, Show, createMemo, createSignal, onSettled } from "solid-js";
import type { FileMeta } from "@stilla/sdk";
import { Button, Icon } from "@stilla/ui";
import { formatSize, formatTime } from "../format";
import { iconFor } from "./icons";
import { useSession } from "../session";

export type ViewMode = "list" | "grid";

const ROW = 38;
const TILE_W = 168;
const TILE_H = 196;
const OVERSCAN = 6;

export interface EntryViewProps {
  entries: FileMeta[];
  mode: ViewMode;
  selected: Set<string>;
  /** Show the folder each entry is in (Starred, Recent, Search). */
  showLocation?: boolean;
  /** Highlighted drop target while dragging. */
  dropTarget?: string;
  onClick: (e: MouseEvent, entry: FileMeta) => void;
  onOpen: (entry: FileMeta) => void;
  onMenu: (x: number, y: number, entry: FileMeta) => void;
  onDragStart?: (e: DragEvent, entry: FileMeta) => void;
  onDragOverEntry?: (e: DragEvent, entry: FileMeta) => void;
  onDropOnEntry?: (e: DragEvent, entry: FileMeta) => void;
  onDragLeaveEntry?: (entry: FileMeta) => void;
}

function useViewport() {
  const [height, setHeight] = createSignal(600);
  const [width, setWidth] = createSignal(800);
  const [scroll, setScroll] = createSignal(0);
  let el: HTMLDivElement | undefined;
  onSettled(() => {
    if (!el) return;
    const ro = new ResizeObserver(() => {
      setHeight(el!.clientHeight);
      setWidth(el!.clientWidth);
    });
    ro.observe(el);
    return () => ro.disconnect();
  });
  return {
    ref: (e: HTMLDivElement) => (el = e),
    onScroll: (e: Event) => setScroll((e.currentTarget as HTMLElement).scrollTop),
    height,
    width,
    scroll,
  };
}

export function EntryView(props: EntryViewProps) {
  const vp = useViewport();
  return (
    <div class="entries" ref={vp.ref} onScroll={vp.onScroll} role="grid" aria-rowcount={props.entries.length}>
      <Show when={props.mode === "list"} fallback={<Grid {...props} vp={vp} />}>
        <List {...props} vp={vp} />
      </Show>
    </div>
  );
}

type Vp = ReturnType<typeof useViewport>;

function rowEvents(props: EntryViewProps, entry: () => FileMeta) {
  return {
    draggable: "true" as const,
    onClick: (e: MouseEvent) => props.onClick(e, entry()),
    onDblClick: () => props.onOpen(entry()),
    onContextMenu: (e: MouseEvent) => {
      e.preventDefault();
      props.onMenu(e.clientX, e.clientY, entry());
    },
    onDragStart: (e: DragEvent) => props.onDragStart?.(e, entry()),
    onDragOver: (e: DragEvent) => props.onDragOverEntry?.(e, entry()),
    onDragLeave: () => props.onDragLeaveEntry?.(entry()),
    onDrop: (e: DragEvent) => props.onDropOnEntry?.(e, entry()),
  };
}

function locationOf(path: string) {
  const i = path.lastIndexOf("/");
  return i <= 0 ? "Home" : path.slice(1, i);
}

function List(props: EntryViewProps & { vp: Vp }) {
  const range = createMemo(() => {
    const first = Math.max(0, Math.floor(props.vp.scroll() / ROW) - OVERSCAN);
    const count = Math.ceil(props.vp.height() / ROW) + OVERSCAN * 2;
    return { first, items: props.entries.slice(first, first + count) };
  });
  return (
    <>
      <div class="row head" role="row">
        <span>Name</span>
        <span class="num">Size</span>
        <span>Modified</span>
        <span />
      </div>
      <div class="virtual" style={{ height: `${props.entries.length * ROW}px` }}>
        <For each={range().items} keyed={(e: FileMeta) => e.path}>
          {(entry, i) => (
            <div
              class={[
                "row",
                {
                  selected: props.selected.has(entry().path),
                  "drop-target": props.dropTarget === entry().path,
                },
              ]}
              role="row"
              aria-selected={props.selected.has(entry().path) ? "true" : "false"}
              style={{ transform: `translateY(${(range().first + i()) * ROW}px)` }}
              {...rowEvents(props, entry)}
            >
              <span class="name">
                <Icon name={iconFor(entry())} class={entry().kind === "dir" ? "icon-folder" : "icon-file"} />
                <span class="ellipsis">{entry().name}</span>
                <Show when={entry().starred}>
                  <Icon name="star" class="star-mark" size={13} />
                </Show>
                <Show when={props.showLocation}>
                  <span class="location ellipsis">{locationOf(entry().path)}</span>
                </Show>
              </span>
              <span class="num muted">{entry().kind === "dir" ? "—" : formatSize(entry().size)}</span>
              <span class="muted">{formatTime(entry().mtime)}</span>
              <span class="row-actions">
                <Button
                  icon="more"
                  variant="ghost"
                  title="More"
                  onClick={(e) => {
                    e.stopPropagation();
                    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
                    props.onMenu(r.right - 200, r.bottom + 4, entry());
                  }}
                />
              </span>
            </div>
          )}
        </For>
      </div>
    </>
  );
}

function Grid(props: EntryViewProps & { vp: Vp }) {
  const session = useSession();
  const columns = createMemo(() => Math.max(1, Math.floor((props.vp.width() - 32) / TILE_W)));
  const range = createMemo(() => {
    const cols = columns();
    const firstRow = Math.max(0, Math.floor(props.vp.scroll() / TILE_H) - 2);
    const rows = Math.ceil(props.vp.height() / TILE_H) + 4;
    const first = firstRow * cols;
    return { first, cols, items: props.entries.slice(first, first + rows * cols) };
  });
  const thumbable = (m: FileMeta) => m.kind === "file" && (/^(image|video)\//.test(m.mime) || m.mime === "application/pdf");
  return (
    <div class="virtual grid" style={{ height: `${Math.ceil(props.entries.length / columns()) * TILE_H + 16}px` }}>
      <For each={range().items} keyed={(e: FileMeta) => e.path}>
        {(entry, i) => (
          <div
            class={["tile", { selected: props.selected.has(entry().path), "drop-target": props.dropTarget === entry().path }]}
            role="gridcell"
            style={{
              transform: `translate(${((range().first + i()) % range().cols) * TILE_W + 16}px, ${
                Math.floor((range().first + i()) / range().cols) * TILE_H + 8
              }px)`,
            }}
            {...rowEvents(props, entry)}
          >
            <div class="tile-art">
              <Show
                when={thumbable(entry()) || entry().mime === "image/svg+xml"}
                fallback={<Icon name={iconFor(entry())} size={44} class={entry().kind === "dir" ? "icon-folder" : "icon-file"} />}
              >
                <img
                  loading="lazy"
                  alt=""
                  src={entry().mime === "image/svg+xml" ? session.client.rawUrl(entry().path) : session.client.thumbUrl(entry(), 256)}
                  onError={(e) => (e.currentTarget.style.visibility = "hidden")}
                />
              </Show>
              <Show when={entry().starred}>
                <Icon name="star" class="star-mark tile-star" size={14} />
              </Show>
            </div>
            <div class="tile-name ellipsis" title={entry().name}>
              {entry().name}
            </div>
            <div class="tile-meta muted ellipsis">
              {props.showLocation ? locationOf(entry().path) : entry().kind === "dir" ? "Folder" : formatSize(entry().size)}
            </div>
          </div>
        )}
      </For>
    </div>
  );
}
