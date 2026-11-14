// Places that are not folders: Starred, Recent, Search results, Trash.

import { For, Show, createSignal, onSettled, untrack } from "solid-js";
import type { FileMeta, SearchHit, TrashItem } from "@stilla/sdk";
import { Button, ConfirmDialog, EmptyState, Icon, Menu, Spinner, toast, type IconName, type MenuEntry } from "@stilla/ui";
import { useEntryActions } from "./Folder";
import { EntryView } from "./files/EntryView";
import type { InspectorTab } from "./files/Inspector";
import { iconFor } from "./files/icons";
import { formatSize, formatTime, parentOf } from "./format";
import { fileHref, navigate } from "./router";
import { useSession } from "./session";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

function Header(props: { icon: IconName; title: string; children?: unknown }) {
  return (
    <header class="toolbar">
      <h1 class="page-title">
        <Icon name={props.icon} /> {props.title}
      </h1>
      <div class="toolbar-actions">{props.children as never}</div>
    </header>
  );
}

/** Starred or Recent: a list of files from anywhere in the workspace. */
export function FileCollection(props: { kind: "starred" | "recent"; onInspect: (path: string, tab: InspectorTab) => void }) {
  const session = useSession();
  const [entries, setEntries] = createSignal<FileMeta[] | undefined>();
  const [selected, setSelected] = createSignal<Set<string>>(new Set());
  const [menu, setMenu] = createSignal<{ x: number; y: number; items: MenuEntry[] } | undefined>();
  const load = async () => {
    const r = untrack(() => props.kind) === "starred" ? await session.client.starred() : await session.client.recent();
    setEntries(r.entries);
  };
  const actions = useEntryActions({ reload: load, onInspect: props.onInspect });
  onSettled(() => {
    void load();
    return session.client.events(() => void load());
  });
  const starred = () => props.kind === "starred";
  return (
    <section class="folder">
      <Header icon={starred() ? "star" : "clock"} title={starred() ? "Starred" : "Recent"} />
      <Show when={entries()} fallback={<div class="center"><Spinner /></div>}>
        {(list) => (
          <Show
            when={list().length}
            fallback={
              <EmptyState icon={starred() ? "star" : "clock"} title={starred() ? "Nothing starred yet" : "Nothing opened yet"}>
                <span>{starred() ? "Star files and folders from their menu to find them here." : "Files you open show up here."}</span>
              </EmptyState>
            }
          >
            <EntryView
              entries={list()}
              mode="list"
              showLocation
              selected={selected()}
              onClick={(_, e) => setSelected(new Set([e.path]))}
              onOpen={(e) => navigate(fileHref(e.path))}
              onMenu={(x, y, entry) => setMenu({ x, y, items: actions.menuFor(entry, { remove: () => void actions.trash([entry]) }) })}
            />
          </Show>
        )}
      </Show>
      <Show when={menu()}>{(m) => <Menu x={m().x} y={m().y} items={m().items} onClose={() => setMenu(undefined)} />}</Show>
    </section>
  );
}

export function SearchPage(props: { query: string }) {
  const session = useSession();
  const [hits, setHits] = createSignal<SearchHit[] | undefined>();
  const [error, setError] = createSignal("");
  onSettled(() => {
    void session.client.search(untrack(() => props.query), 100).then(
      (r) => setHits(r.hits),
      (e) => setError(message(e)),
    );
  });
  return (
    <section class="folder">
      <Header icon="search" title={`Results for “${props.query}”`} />
      <Show when={!error()} fallback={<p class="muted pad">{error()}</p>}>
        <Show when={hits()} fallback={<div class="center"><Spinner /></div>}>
          {(list) => (
            <Show when={list().length} fallback={<EmptyState icon="search" title="Nothing matched" />}>
              <ol class="results">
                <For each={list()}>
                  {(h) => (
                    <li>
                      <a
                        href={fileHref(h.path)}
                        onClick={(e) => {
                          e.preventDefault();
                          navigate(fileHref(h.path));
                        }}
                      >
                        <Icon name={iconFor(h)} class={h.kind === "dir" ? "icon-folder" : "icon-file"} />
                        <strong>{h.name}</strong>
                        <span class="muted small">{parentOf(h.path) === "/" ? "Home" : parentOf(h.path).slice(1)}</span>
                        <span class="muted small result-meta">
                          {h.kind === "file" ? formatSize(h.size) + " · " : ""}
                          {formatTime(h.mtime)}
                        </span>
                      </a>
                      <Show when={h.snippet}>
                        <p class="result-snippet" innerHTML={h.snippet} />
                      </Show>
                    </li>
                  )}
                </For>
              </ol>
            </Show>
          )}
        </Show>
      </Show>
    </section>
  );
}

export function TrashPage() {
  const session = useSession();
  const [items, setItems] = createSignal<TrashItem[] | undefined>();
  const [confirm, setConfirm] = createSignal<"all" | TrashItem | undefined>();
  const load = async () => setItems((await session.client.trash()).items);
  onSettled(() => {
    void load();
    return session.client.events(() => void load());
  });
  const restore = async (item: TrashItem) => {
    try {
      const r = await session.client.untrash([item.id]);
      const res = r.results[0];
      if (!res?.ok) throw new Error(res?.error ?? "could not restore");
      toast(`Restored “${item.name}”`, {
        action: { label: "Show", run: () => navigate(fileHref(parentOf(item.original_path))) },
      });
      await load();
    } catch (e) {
      toast(`${item.name}: ${message(e)}`, { error: true });
    }
  };
  const purge = async (what: "all" | TrashItem) => {
    try {
      await session.client.purge(what === "all" ? "all" : [what.id]);
      await load();
    } catch (e) {
      toast(message(e), { error: true });
    }
  };
  return (
    <section class="folder">
      <Header icon="trash" title="Trash">
        <Show when={items()?.length}>
          <Button variant="danger" icon="trash" onClick={() => setConfirm("all")}>
            Empty trash
          </Button>
        </Show>
      </Header>
      <p class="muted small pad trash-note">Items are deleted for good after 30 days. Their history is kept until retention removes it.</p>
      <Show when={items()} fallback={<div class="center"><Spinner /></div>}>
        {(list) => (
          <Show when={list().length} fallback={<EmptyState icon="trash" title="The trash is empty" />}>
            <div class="table">
              <div class="row head">
                <span>Name</span>
                <span class="num">Size</span>
                <span>Deleted</span>
                <span />
              </div>
              <For each={list()}>
                {(item) => (
                  <div class="row static">
                    <span class="name">
                      <Icon name={item.kind === "dir" ? "folder" : iconFor({ kind: "file", mime: "", name: item.name })} class={item.kind === "dir" ? "icon-folder" : "icon-file"} />
                      <span class="ellipsis">{item.name}</span>
                      <span class="location ellipsis">{parentOf(item.original_path) === "/" ? "Home" : parentOf(item.original_path).slice(1)}</span>
                    </span>
                    <span class="num muted">{formatSize(item.size)}</span>
                    <span class="muted">{formatTime(Date.parse(item.deleted_at))}</span>
                    <span class="row-actions visible trash-actions">
                      <Button icon="restore" variant="ghost" title="Restore" onClick={() => void restore(item)} />
                      <Button icon="x" variant="ghost" title="Delete for good" onClick={() => setConfirm(item)} />
                    </span>
                  </div>
                )}
              </For>
            </div>
          </Show>
        )}
      </Show>
      <Show when={confirm()}>
        {(c) => (
          <ConfirmDialog
            title={c() === "all" ? "Empty the trash?" : `Delete “${(c() as TrashItem).name}” for good?`}
            message="This cannot be undone. File history stays until retention removes it."
            confirm={c() === "all" ? "Empty trash" : "Delete"}
            danger
            onConfirm={() => void purge(c())}
            onClose={() => setConfirm(undefined)}
          />
        )}
      </Show>
    </section>
  );
}
