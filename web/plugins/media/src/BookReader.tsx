import { For, Show, createEffect, createSignal, onCleanup } from "solid-js";
import type { AppProps, Sdk } from "@stilla/sdk";
import { ebookPreferences, saveEbookPreferences } from "../../../shared/ebookPreferences";
import { Icon } from "./Icon";

type BookReaderProps = {
  sdk: Sdk;
  path: string;
  title: string;
  onBack?: () => void;
  position?: number;
  lastPosition?: number | null;
  onPage?: (position: number, lastPosition: number) => void;
};

interface Book {
  pages: number;
  reflowable: boolean;
  chapters: { title: string; page: number; depth: number }[];
}

export const ebookFormat = (path: string) => path.split(".").pop()?.toUpperCase() ?? "";

const ebookUrl = (path: string, font: number, page?: number) => {
  const query = new URLSearchParams({ path, font: String(font) });
  if (page !== undefined) query.set("page", String(page));
  return `/p/media/ebook?${query}`;
};

function pageStart(number: number, pages: number, layout: "two-page" | "single-page") {
  const bounded = Math.min(Math.max(Math.round(number), 1), pages);
  return layout === "two-page" ? Math.floor((bounded - 1) / 2) * 2 + 1 : bounded;
}

async function fetchPage(sdk: Sdk, path: string, font: number, page: number, signal: AbortSignal) {
  const response = await sdk.fetch(ebookUrl(path, font, page), { signal });
  if (!response.ok) {
    const body = await response.json().catch(() => undefined);
    throw new Error(body?.error ?? "Could not load this page.");
  }
  return URL.createObjectURL(await response.blob());
}

export function BookReader(props: BookReaderProps) {
  const [book, setBook] = createSignal<Book>();
  const pages = () => book()?.pages ?? 0;
  const [font, setFont] = createSignal(13);
  const [page, setPage] = createSignal(1);
  const [zoom, setZoom] = createSignal(1);
  const [images, setImages] = createSignal<string[]>();
  const [error, setError] = createSignal("");
  const [loading, setLoading] = createSignal(false);
  const [turning, setTurning] = createSignal<"forward" | "backward" | "">("");
  const [preferences, setPreferences] = createSignal(ebookPreferences());
  let scroll!: HTMLDivElement;
  let openedPath: string | undefined;
  let displayedPage: number | undefined;
  let readingPosition = 0;
  let readingLength = 0;
  let turnTimer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(turnTimer));

  const updatePreferences = (change: Partial<ReturnType<typeof ebookPreferences>>) => {
    const next = { ...preferences(), ...change };
    setPreferences(next);
    saveEbookPreferences(next);
  };

  createEffect(() => [props.path, font()] as const, ([path, size]) => {
    const controller = new AbortController();
    if (path !== openedPath) {
      openedPath = path;
      displayedPage = undefined;
      readingPosition = props.position ?? 0;
      readingLength = props.lastPosition ?? 0;
      setZoom(1);
    }
    setBook(undefined);
    images()?.forEach(URL.revokeObjectURL);
    setImages(undefined);
    setError("");
    void props.sdk.client.json<Book>(ebookUrl(path, size), { signal: controller.signal })
      .then((next) => {
        if (controller.signal.aborted) return;
        const resumed = readingLength > 0
          ? readingPosition / readingLength * (next.pages - 1)
          : readingPosition;
        setPage(pageStart(resumed + 1, next.pages, preferences().layout));
        setBook(next);
      })
      .catch((reason) => {
        if (!controller.signal.aborted) setError(reason instanceof Error ? reason.message : String(reason));
      });
    return () => controller.abort();
  });

  createEffect(() => [preferences().layout, pages()] as const, ([layout, total]) => {
    if (total) setPage((current) => pageStart(current, total, layout));
  });

  createEffect(() => [props.path, pages(), page(), font(), preferences().layout] as const,
    ([path, total, number, size, layout]) => {
      if (!total) return;
      const controller = new AbortController();
      const previous = images();
      let committed = false;
      setLoading(true);
      setError("");
      scroll?.scrollTo(0, 0);
      const requested = layout === "two-page" && number < total ? [number, number + 1] : [number];
      const urls: string[] = [];
      void Promise.all(requested.map(async (pageNumber) => {
        const url = await fetchPage(props.sdk, path, size, pageNumber, controller.signal);
        urls.push(url);
        return url;
      })).then((next) => {
        if (controller.signal.aborted) {
          next.forEach(URL.revokeObjectURL);
          return;
        }
        previous?.forEach(URL.revokeObjectURL);
        committed = true;
        setImages(next);
        setLoading(false);
        readingPosition = number - 1;
        readingLength = total - 1;
        props.onPage?.(readingPosition, readingLength);
        if (previous && displayedPage !== undefined && displayedPage !== number && preferences().pageTurn) {
          setTurning(number > displayedPage ? "forward" : "backward");
          clearTimeout(turnTimer);
          turnTimer = setTimeout(() => setTurning(""), 680);
        }
        displayedPage = number;
      }).catch((reason) => {
        urls.forEach(URL.revokeObjectURL);
        if (!controller.signal.aborted) {
          setLoading(false);
          setError(reason instanceof Error ? reason.message : String(reason));
        }
      });
      return () => {
        controller.abort();
        if (!committed) urls.forEach(URL.revokeObjectURL);
      };
    });

  const step = () => preferences().layout === "two-page" ? 2 : 1;
  const go = (number: number) => {
    if (pages() && Number.isFinite(number)) setPage(pageStart(number, pages(), preferences().layout));
  };
  const adjustZoom = (amount: number) => setZoom((value) => Math.min(2.5, Math.max(1, value + amount)));
  const visibleEnd = () => Math.min(pages(), page() + (preferences().layout === "two-page" ? 1 : 0));

  return (
    <section class="md-ebook md-focus-first" aria-label="eBook reader" tabindex="0" onKeyDown={(event) => {
      if (event.target instanceof HTMLInputElement || event.target instanceof HTMLSelectElement
          || event.altKey || event.ctrlKey || event.metaKey) return;
      const delta = { ArrowLeft: -step(), ArrowRight: step(), PageUp: -step(), PageDown: step() }[event.key];
      if (delta === undefined) return;
      event.preventDefault();
      event.stopPropagation();
      go(page() + delta);
    }}>
      <header class="md-ebook-head">
        <Show when={props.onBack}><button type="button" class="mc-icon-btn md-ebook-back" aria-label="Back to eBook gallery" title="Back to eBook gallery" onClick={() => props.onBack?.()}><Icon name="back" size={20} /></button></Show>
        <div class="md-ebook-bookmark"><span class="md-ebook-book-icon"><Icon name="book" size={18} /></span><h2 title={props.title}>{props.title}</h2></div>
        <Show when={book()?.chapters.length}>
          <select aria-label="Contents" value="" onChange={(event) => {
            go(Number(event.currentTarget.value));
            event.currentTarget.value = "";
          }}>
            <option value="" disabled>Contents</option>
            <For each={book()?.chapters}>{(chapter) => (
              <option value={chapter.page}>{" ".repeat(chapter.depth)}{chapter.title}</option>
            )}</For>
          </select>
        </Show>
        <Show when={book()?.reflowable}>
          <select aria-label="Text size" value={font()} onChange={(event) => setFont(Number(event.currentTarget.value))}>
            <option value="13">Standard text</option>
            <option value="17">Large text</option>
            <option value="21">Largest text</option>
          </select>
        </Show>
        <button type="button" class="md-btn md-ebook-layout" aria-pressed={preferences().layout === "two-page" ? "true" : "false"}
          title={preferences().layout === "two-page" ? "Switch to one page" : "Switch to two pages"}
          onClick={() => updatePreferences({ layout: preferences().layout === "two-page" ? "single-page" : "two-page" })}>
          <Icon name="book" size={17} /><span>{preferences().layout === "two-page" ? "Two pages" : "One page"}</span>
        </button>
        <a class="md-btn md-ebook-download" href={props.sdk.client.rawUrl(props.path, true)} aria-label="Download original" title="Download original"><Icon name="download" size={18} /></a>
      </header>
      <div class="md-ebook-stage" ref={scroll} aria-busy={loading() ? "true" : "false"}>
        <Show when={images()} fallback={<div class="md-ebook-opening" role={error() ? "alert" : "status"}>
          <span class="md-ebook-opening-icon"><Icon name={error() ? "info" : "book"} size={25} /></span>
          <strong>{error() || (pages() ? "Preparing your pages…" : "Opening your book…")}</strong>
          <Show when={!error()}><span class="md-ebook-loader" /></Show>
        </div>}>
          {(pagesShown) => <div class={"md-ebook-spread " + (preferences().layout === "single-page" ? "single" : "two")
            + (turning() ? ` turning-${turning()}` : "") + (preferences().pageTurn ? " page-turn-enabled" : "")}
            style={{ "--page-zoom": zoom() }}>
            <For each={pagesShown()}>{(src, index) => <div class={"md-book-leaf " + (index() === 0 ? "is-left" : "is-right")}>
              <img src={src} alt={`Page ${page() + index()} of ${pages()}`} />
            </div>}</For>
            <Show when={turning() && preferences().pageTurn}><span class="md-page-flip" aria-hidden="true" /></Show>
          </div>}
        </Show>
        <Show when={loading() && images()}><span class="md-ebook-loading-pill" role="status"><span class="md-ebook-loader" />Turning pages…</span></Show>
      </div>
      <Show when={pages()}>
        <footer class="md-ebook-controls">
          <div class="md-ebook-page-controls" role="group" aria-label="Page navigation">
            <button type="button" class="mc-icon-btn md-ebook-arrow" disabled={page() <= 1 || loading()} aria-label="Previous page" title="Previous page" onClick={() => go(page() - step())}><Icon name="back" size={20} /></button>
            <label class="md-ebook-counter">Page <input aria-label="First page number" type="number" min="1" max={pages()} value={page()} onChange={(event) => {
              go(event.currentTarget.valueAsNumber);
              event.currentTarget.value = String(page());
            }} />{visibleEnd() > page() && <span>– {visibleEnd()}</span>} <i>of {pages()}</i></label>
            <button type="button" class="mc-icon-btn md-ebook-arrow" disabled={visibleEnd() >= pages() || loading()} aria-label="Next page" title="Next page" onClick={() => go(page() + step())}><Icon name="arrowRight" size={20} /></button>
          </div>
          <div class="md-ebook-progress" role="progressbar" aria-label="Reading progress" aria-valuemin="0" aria-valuemax="100"
            aria-valuenow={Math.round(page() / pages() * 100)}><span style={{ width: `${page() / pages() * 100}%` }} /></div>
          <div class="md-ebook-zoom" role="group" aria-label="Zoom controls">
            <button type="button" class="md-btn" disabled={zoom() <= 1} aria-label="Zoom out" title="Zoom out" onClick={() => adjustZoom(-0.25)}>−</button>
            <button type="button" class="md-btn md-ebook-zoom-value" disabled={zoom() === 1} aria-label="Reset zoom" title="Reset zoom" onClick={() => setZoom(1)}>{Math.round(zoom() * 100)}%</button>
            <button type="button" class="md-btn" disabled={zoom() >= 2.5} aria-label="Zoom in" title="Zoom in" onClick={() => adjustZoom(0.25)}>+</button>
          </div>
        </footer>
      </Show>
    </section>
  );
}

export function FileBookReader(props: AppProps) {
  return <BookReader sdk={props.sdk} path={props.path} title={props.meta.name} />;
}
