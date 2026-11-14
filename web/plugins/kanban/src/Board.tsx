// The board (doc 08): columns with WIP limits, drag and drop (and keyboard
// moves), swimlanes, filters, a table view, and a card drawer.

import { For, Show, createEffect, createMemo, createSignal, onSettled } from "solid-js";
import type { AppProps, Member } from "@stilla/sdk";
import { dueClass, formatDue, handle, hue, initials, live, members } from "../../shared/live";
import { CardDrawer } from "./Drawer";
import { rankBetween } from "./rank";
import type { Board, Card, Column } from "./types";

type Lane = { key: string; title: string; match: (c: Card) => boolean };

export function BoardApp(props: AppProps) {
  const board = live<Board>(props.sdk, "kanban", "board", () => props.path);
  const [people, setPeople] = createSignal<Member[]>([]);
  onSettled(() => {
    void members(props.sdk).then(setPeople);
  });
  const [query, setQuery] = createSignal("");
  const [mine, setMine] = createSignal(false);
  const [lanes, setLanes] = createSignal<"none" | "assignee" | "label" | "priority">("none");
  const [view, setView] = createSignal<"board" | "table">("board");
  const [open, setOpen] = createSignal<string>();
  const [selected, setSelected] = createSignal<Set<string>>(new Set());
  const [showArchive, setShowArchive] = createSignal(false);
  const linkedCard = new URLSearchParams(window.location.search).get("card")?.trim() ?? "";
  const [cardLinkMessage, setCardLinkMessage] = createSignal("");
  let cardLinkResolved = !linkedCard;
  const [dragging, setDragging] = createSignal<string>();
  const [drop, setDrop] = createSignal<{ column: string; before?: string; lane?: string }>();
  const [adding, setAdding] = createSignal<string>();
  const [editingCol, setEditingCol] = createSignal<string>();
  const [colMenu, setColMenu] = createSignal<string>();
  const [error, setError] = createSignal("");

  // Git commit messages can link straight to a card with ?card=STL-12.
  // Resolve this once after the board loads so a later live refresh cannot
  // reopen the drawer after someone closes it.
  createEffect(() => board.data(), (data) => {
    if (!data || cardLinkResolved) return;
    cardLinkResolved = true;
    const requested = linkedCard.toLocaleLowerCase();
    const activeCard = data.cards.find((card) => card.id.toLocaleLowerCase() === requested);
    const archivedCard = data.archive?.find((card) => card.id.toLocaleLowerCase() === requested);
    const card = activeCard ?? archivedCard;
    if (!card) {
      setCardLinkMessage(`Card “${linkedCard}” was not found on this board.`);
      return;
    }
    if (archivedCard) setShowArchive(true);
    setOpen(card.id);
  });

  const [myHandle, setMyHandle] = createSignal("");
  onSettled(() => {
    void props.sdk.client
      .me()
      .then((u) => setMyHandle(u.email.split("@")[0] ?? ""))
      .catch(() => {});
  });

  const run = (ops: unknown | unknown[]) =>
    board.op(ops).catch((e) => {
      setError(e instanceof Error ? e.message : String(e));
      setTimeout(() => setError(""), 4000);
      return [] as unknown[];
    });

  const visible = (c: Card) => {
    const q = query().trim().toLowerCase();
    if (mine() && !(c.assignees ?? []).includes(myHandle())) return false;
    if (!q) return true;
    return (
      c.id.toLowerCase().includes(q) ||
      c.title.toLowerCase().includes(q) ||
      (c.labels ?? []).some((l) => l.includes(q)) ||
      (c.assignees ?? []).some((a) => a.toLowerCase().includes(q))
    );
  };

  const cardsOf = (column: string, lane?: Lane) =>
    (board.data()?.cards ?? [])
      .filter((c) => c.column === column && visible(c) && (!lane || lane.match(c)))
      .sort((a, b) => (a.rank < b.rank ? -1 : a.rank > b.rank ? 1 : 0));

  const laneList = createMemo<Lane[]>(() => {
    const b = board.data();
    if (!b || lanes() === "none") return [{ key: "", title: "", match: () => true }];
    const cards = b.cards;
    if (lanes() === "assignee") {
      const names = [...new Set(cards.flatMap((c) => c.assignees ?? []))].sort();
      return [
        ...names.map((n) => ({ key: n, title: n, match: (c: Card) => (c.assignees ?? [])[0] === n })),
        { key: "-", title: "Unassigned", match: (c: Card) => !(c.assignees ?? []).length },
      ];
    }
    if (lanes() === "label") {
      const ids = [...new Set(cards.flatMap((c) => c.labels ?? []))].sort();
      return [
        ...ids.map((n) => ({ key: n, title: labelName(n), match: (c: Card) => (c.labels ?? [])[0] === n })),
        { key: "-", title: "No label", match: (c: Card) => !(c.labels ?? []).length },
      ];
    }
    return [
      ...["urgent", "high", "medium", "low"].map((p) => ({ key: p, title: p[0]!.toUpperCase() + p.slice(1), match: (c: Card) => c.priority === p })),
      { key: "-", title: "No priority", match: (c: Card) => !c.priority },
    ];
  });

  const labelName = (id: string) => board.data()?.labels?.find((l) => l.id === id)?.name ?? id;
  const labelColor = (id: string) => board.data()?.labels?.find((l) => l.id === id)?.color ?? "gray";

  // --- moving cards ---------------------------------------------------

  /** Move, guessing the result at once. */
  const move = (id: string, column: string, before?: string, lane?: string) => {
    board.guess((b) => {
      const card = b.cards.find((c) => c.id === id);
      if (!card) return;
      card.column = column;
      const others = b.cards.filter((c) => c.column === column && c.id !== id).sort((x, y) => (x.rank < y.rank ? -1 : 1));
      const at = before ? others.findIndex((c) => c.id === before) : others.length;
      card.rank = rankBetween(others[at - 1]?.rank, others[at]?.rank);
    });
    const ops: unknown[] = [{ op: "move_card", id, column, before: before ?? null }];
    // Dropped in another swimlane: take that lane's value.
    if (lane !== undefined && lanes() !== "none") {
      const card = board.data()?.cards.find((c) => c.id === id);
      const value = lane === "-" ? null : lane;
      if (lanes() === "assignee" && card && (card.assignees ?? [])[0] !== (value ?? undefined))
        ops.push({ op: "update_card", id, assignees: value ? [value, ...(card.assignees ?? []).filter((a) => a !== value)] : [] });
      if (lanes() === "label" && card && (card.labels ?? [])[0] !== (value ?? undefined))
        ops.push({ op: "update_card", id, labels: value ? [value, ...(card.labels ?? []).filter((a) => a !== value)] : [] });
      if (lanes() === "priority" && card && (card.priority ?? null) !== value) ops.push({ op: "update_card", id, priority: value });
    }
    void run(ops);
  };

  const onCardKey = (e: KeyboardEvent, card: Card) => {
    const b = board.data();
    if (!b) return;
    const ci = b.columns.findIndex((c) => c.id === card.column);
    if (e.key === "Enter") {
      e.preventDefault();
      setOpen(card.id);
      return;
    }
    if (!e.altKey) return;
    const list = cardsOf(card.column);
    const i = list.findIndex((c) => c.id === card.id);
    let target: [string, string | undefined] | undefined;
    if (e.key === "ArrowLeft" && ci > 0) target = [b.columns[ci - 1]!.id, undefined];
    if (e.key === "ArrowRight" && ci < b.columns.length - 1) target = [b.columns[ci + 1]!.id, undefined];
    if (e.key === "ArrowUp" && i > 0) target = [card.column, list[i - 1]!.id];
    if (e.key === "ArrowDown" && i < list.length - 1) target = [card.column, list[i + 2]?.id];
    if (!target) return;
    e.preventDefault();
    move(card.id, target[0], target[1]);
    // Keep focus on the card in its new place.
    requestAnimationFrame(() => document.querySelector<HTMLElement>(`.kb-card[data-id="${card.id}"]`)?.focus());
  };

  const onDragOver = (e: DragEvent, column: string, lane?: string) => {
    if (!dragging()) return;
    e.preventDefault();
    e.dataTransfer!.dropEffect = "move";
    const list = e.currentTarget as HTMLElement;
    const cards = [...list.querySelectorAll<HTMLElement>(".kb-card:not(.dragging)")];
    const after = cards.find((el) => {
      const r = el.getBoundingClientRect();
      return e.clientY < r.top + r.height / 2;
    });
    setDrop({ column, before: after?.dataset.id, lane });
  };

  const onDrop = (e: DragEvent) => {
    e.preventDefault();
    const id = dragging();
    const at = drop();
    setDragging(undefined);
    setDrop(undefined);
    if (!id || !at) return;
    const ids = selected().has(id) ? [...selected()] : [id];
    for (const cid of ids) move(cid, at.column, at.before === cid ? undefined : at.before, at.lane);
  };

  // --- columns ---------------------------------------------------------

  const addCard = async (column: string, title: string, lane?: string) => {
    const input: Record<string, unknown> = { op: "create_card", title, column };
    if (lane && lane !== "-") {
      if (lanes() === "assignee") input.assignees = [lane];
      if (lanes() === "label") input.labels = [lane];
      if (lanes() === "priority") input.priority = lane;
    }
    await run(input);
  };

  const bulkMove = (column: string) => {
    for (const id of selected()) move(id, column);
    setSelected(new Set<string>());
  };

  const toggleSelect = (id: string) => {
    const s = new Set(selected());
    if (s.has(id)) s.delete(id);
    else s.add(id);
    setSelected(s);
  };

  const ColumnHead = (p: { col: Column; count: number }) => (
    <header class="kb-col-head">
      <Show
        when={editingCol() === p.col.id}
        fallback={
          <h3 class="kb-col-name" onDblClick={() => setEditingCol(p.col.id)} title="Double-click to rename">
            {p.col.name}
            <Show when={p.col.done}>
              <span class="kb-done-mark" title="Cards here are done">✓</span>
            </Show>
          </h3>
        }
      >
        <input
          class="kb-col-input"
          value={p.col.name}
          ref={(el) => requestAnimationFrame(() => el.select())}
          onKeyDown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
            if (e.key === "Escape") setEditingCol(undefined);
          }}
          onBlur={(e) => {
            const name = e.currentTarget.value.trim();
            setEditingCol(undefined);
            if (name && name !== p.col.name) void run({ op: "update_column", id: p.col.id, name });
          }}
        />
      </Show>
      <span class={["kb-count", { over: !!p.col.wip && p.count > p.col.wip }]} title={p.col.wip ? `WIP limit ${p.col.wip}` : "Cards"}>
        {p.count}
        {p.col.wip ? ` / ${p.col.wip}` : ""}
      </span>
      <button type="button" class="kb-icon" title="Column options" onClick={() => setColMenu(colMenu() === p.col.id ? undefined : p.col.id)}>
        ⋯
      </button>
      <Show when={colMenu() === p.col.id}>
        <ColumnMenu col={p.col} />
      </Show>
    </header>
  );

  const ColumnMenu = (p: { col: Column }) => {
    const b = () => board.data()!;
    const index = () => b().columns.findIndex((c) => c.id === p.col.id);
    const close = () => setColMenu(undefined);
    return (
      <div class="kb-menu" onMouseLeave={close}>
        <button type="button" onClick={() => (setEditingCol(p.col.id), close())}>Rename</button>
        <label class="kb-menu-row">
          WIP limit
          <input
            type="number"
            min="0"
            value={p.col.wip ?? ""}
            placeholder="none"
            onChange={(e) => void run({ op: "update_column", id: p.col.id, wip: Number(e.currentTarget.value) || null })}
          />
        </label>
        <button type="button" onClick={() => (void run({ op: "update_column", id: p.col.id, done: !p.col.done }), close())}>
          {p.col.done ? "Not a done column" : "Mark as done column"}
        </button>
        <Show when={index() > 0}>
          <button type="button" onClick={() => (void run({ op: "move_column", id: p.col.id, index: index() - 1 }), close())}>← Move left</button>
        </Show>
        <Show when={index() < b().columns.length - 1}>
          <button type="button" onClick={() => (void run({ op: "move_column", id: p.col.id, index: index() + 1 }), close())}>Move right →</button>
        </Show>
        <Show when={b().columns.length > 1}>
          <button type="button" class="danger" onClick={() => (void run({ op: "delete_column", id: p.col.id }), close())}>
            Delete column (cards move left)
          </button>
        </Show>
      </div>
    );
  };

  const CardView = (p: { card: Card }) => {
    const c = () => p.card;
    const checklist = () => c().checklist ?? [];
    const done = () => board.data()?.columns.find((col) => col.id === c().column)?.done ?? false;
    return (
      <article
        class={["kb-card", { dragging: dragging() === c().id, selected: selected().has(c().id), done: done() }]}
        data-id={c().id}
        tabindex="0"
        draggable="true"
        onDragStart={(e) => {
          e.dataTransfer!.setData("text/plain", c().id);
          e.dataTransfer!.effectAllowed = "move";
          setDragging(c().id);
        }}
        onDragEnd={() => {
          setDragging(undefined);
          setDrop(undefined);
        }}
        onClick={(e) => {
          if (e.shiftKey || e.metaKey || e.ctrlKey) {
            e.preventDefault();
            toggleSelect(c().id);
            return;
          }
          setOpen(c().id);
        }}
        onKeyDown={(e) => onCardKey(e, c())}
      >
        <Show when={(c().labels ?? []).length}>
          <div class="kb-labels">
            <For each={c().labels ?? []}>{(l) => <span class={`kb-label c-${labelColor(l)}`}>{labelName(l)}</span>}</For>
          </div>
        </Show>
        <div class="kb-card-title">{c().title}</div>
        <div class="kb-card-meta">
          <span class="kb-id">{c().id}</span>
          <Show when={c().priority}>
            <span class={`kb-prio p-${c().priority}`} title={`Priority: ${c().priority}`}>
              {c().priority === "urgent" ? "‼" : c().priority === "high" ? "↑" : c().priority === "low" ? "↓" : "–"}
            </span>
          </Show>
          <Show when={c().due}>
            <span class={["kb-due", dueClass(c().due, done())]}>📅 {formatDue(c().due!)}</span>
          </Show>
          <Show when={checklist().length}>
            <span class={["kb-check", { all: checklist().every((x) => x.done) }]}>
              ☑ {checklist().filter((x) => x.done).length}/{checklist().length}
            </span>
          </Show>
          <Show when={(c().comments ?? []).length}>
            <span class="kb-comments">💬 {(c().comments ?? []).length}</span>
          </Show>
          <Show when={(c().links ?? []).some((l) => l.kind === "requirement")}>
            <span class="kb-req" title="Linked to a requirement">⛓</span>
          </Show>
          <span class="kb-avatars">
            <For each={c().assignees ?? []}>
              {(a) => (
                <span class="kb-avatar" style={{ background: `hsl(${hue(a)} 55% 52%)` }} title={a}>
                  {initials(a)}
                </span>
              )}
            </For>
          </span>
        </div>
      </article>
    );
  };

  const AddCard = (p: { column: string; lane?: string }) => {
    const key = () => `${p.column}|${p.lane ?? ""}`;
    return (
      <Show
        when={adding() === key()}
        fallback={
          <div class="kb-add-row">
            <button type="button" class="kb-add" onClick={() => setAdding(key())}>
              + Add a card
            </button>
            <Show when={(board.data()?.templates ?? []).length}>
              <select
                class="kb-template-pick"
                title="New card from a template"
                value=""
                onChange={(e) => {
                  const name = e.currentTarget.value;
                  e.currentTarget.value = "";
                  if (name) void run({ op: "create_card", title: "", template: name, column: p.column });
                }}
              >
                <option value="">From template…</option>
                <For each={board.data()?.templates ?? []}>{(t) => <option value={t.name}>{t.name}</option>}</For>
              </select>
            </Show>
          </div>
        }
      >
        <textarea
          class="kb-add-input"
          placeholder="Card title… (Enter to add, Esc to stop)"
          rows={2}
          ref={(el) => requestAnimationFrame(() => el.focus())}
          onKeyDown={(e) => {
            if (e.key === "Escape") setAdding(undefined);
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              const title = e.currentTarget.value.trim();
              if (title) void addCard(p.column, title, p.lane);
              e.currentTarget.value = "";
            }
          }}
          onBlur={(e) => {
            const title = e.currentTarget.value.trim();
            if (title) void addCard(p.column, title, p.lane);
            setAdding(undefined);
          }}
        />
      </Show>
    );
  };

  const openCard = createMemo(() => {
    const id = open();
    const b = board.data();
    if (!id || !b) return undefined;
    return b.cards.find((c) => c.id === id) ?? b.archive?.find((c) => c.id === id);
  });

  return (
    <div class="kb-app" onDragOver={(e) => dragging() && e.preventDefault()}>
      <Show when={cardLinkMessage()}>
        <div class="kb-link-notice" role="status">
          <span>{cardLinkMessage()}</span>
          <button type="button" aria-label="Dismiss message" onClick={() => setCardLinkMessage("")}>×</button>
        </div>
      </Show>
      <div class="kb-toolbar">
        <Show when={board.data()}>
          {(b) => (
            <input
              class="kb-title"
              value={b().title}
              aria-label="Board title"
              onChange={(e) => void run({ op: "set_board", title: e.currentTarget.value })}
            />
          )}
        </Show>
        <input class="kb-search" type="search" placeholder="Filter cards…" value={query()} onInput={(e) => setQuery(e.currentTarget.value)} />
        <button type="button" class={["kb-tb", { on: mine() }]} onClick={() => setMine(!mine())} title="Only cards assigned to me">
          Mine
        </button>
        <label class="kb-tb-select">
          Swimlanes
          <select value={lanes()} onChange={(e) => setLanes(e.currentTarget.value as never)}>
            <option value="none">None</option>
            <option value="assignee">Assignee</option>
            <option value="label">Label</option>
            <option value="priority">Priority</option>
          </select>
        </label>
        <div class="kb-seg">
          <button type="button" class={{ on: view() === "board" }} onClick={() => setView("board")}>Board</button>
          <button type="button" class={{ on: view() === "table" }} onClick={() => setView("table")}>Table</button>
        </div>
        <button type="button" class={["kb-tb", { on: showArchive() }]} onClick={() => setShowArchive(!showArchive())}>
          Archive ({board.data()?.archive?.length ?? 0})
        </button>
        <span class={["kb-sync", { saving: board.saving() }]}>{board.saving() ? "Saving…" : "Saved"}</span>
      </div>
      <Show when={selected().size}>
        <div class="kb-bulk">
          {selected().size} selected — move to
          <For each={board.data()?.columns ?? []}>
            {(col) => (
              <button type="button" onClick={() => bulkMove(col.id)}>
                {col.name}
              </button>
            )}
          </For>
          <button type="button" onClick={() => (void run([...selected()].map((id) => ({ op: "archive_card", id }))), setSelected(new Set<string>()))}>
            Archive
          </button>
          <button type="button" class="kb-link" onClick={() => setSelected(new Set<string>())}>
            Clear
          </button>
        </div>
      </Show>
      <Show when={error() || board.error()}>
        <p class="kb-error">{error() || board.error()}</p>
      </Show>
      <Show when={board.data()} fallback={<p class="kb-loading">Loading board…</p>}>
        {(b) => (
          <Show
            when={view() === "board"}
            fallback={<Table board={b()} visible={visible} onOpen={setOpen} labelName={labelName} />}
          >
            <div class="kb-board" onDrop={onDrop}>
              <For each={laneList()}>
                {(lane) => (
                  <section class="kb-lane">
                    <Show when={lane.title}>
                      <h4 class="kb-lane-title">{lane.title}</h4>
                    </Show>
                    <div class="kb-columns">
                      <For each={b().columns}>
                        {(col) => {
                          const cards = () => cardsOf(col.id, lanes() === "none" ? undefined : lane);
                          return (
                            <div class={["kb-column", { "drop-here": drop()?.column === col.id && drop()?.lane === (lanes() === "none" ? undefined : lane.key) }]} data-column={col.id}>
                              <ColumnHead col={col} count={cardsOf(col.id).length} />
                              <div
                                class="kb-cards"
                                onDragOver={(e) => onDragOver(e, col.id, lanes() === "none" ? undefined : lane.key)}
                                onDrop={onDrop}
                              >
                                <For each={cards()}>
                                  {(card) => (
                                    <>
                                      <Show when={drop()?.column === col.id && drop()?.before === card.id && dragging() !== card.id}>
                                        <div class="kb-drop-line" />
                                      </Show>
                                      <CardView card={card} />
                                    </>
                                  )}
                                </For>
                                <Show when={drop()?.column === col.id && !drop()?.before && (lanes() === "none" || drop()?.lane === lane.key)}>
                                  <div class="kb-drop-line" />
                                </Show>
                                <AddCard column={col.id} lane={lanes() === "none" ? undefined : lane.key} />
                              </div>
                            </div>
                          );
                        }}
                      </For>
                      <Show when={!lane.key || lane === laneList()[0]}>
                        <div class="kb-column kb-new-col">
                          <input
                            class="kb-add-col"
                            placeholder="+ Add a column"
                            onKeyDown={(e) => {
                              if (e.key === "Enter" && e.currentTarget.value.trim()) {
                                void run({ op: "add_column", name: e.currentTarget.value.trim() });
                                e.currentTarget.value = "";
                              }
                            }}
                          />
                        </div>
                      </Show>
                    </div>
                  </section>
                )}
              </For>
            </div>
          </Show>
        )}
      </Show>
      <Show when={showArchive() && board.data()}>
        {(b) => (
          <aside class="kb-archive">
            <h3>Archived cards</h3>
            <Show when={(b().archive ?? []).length} fallback={<p class="kb-muted">Nothing archived.</p>}>
              <For each={b().archive ?? []}>
                {(c) => (
                  <div class="kb-archived">
                    <span class="kb-id">{c.id}</span> {c.title}
                    <button type="button" onClick={() => void run({ op: "restore_card", id: c.id })}>Restore</button>
                  </div>
                )}
              </For>
            </Show>
          </aside>
        )}
      </Show>
      <Show when={openCard()}>
        {(card) => (
          <CardDrawer
            card={card()}
            board={board.data()!}
            people={people()}
            sdk={props.sdk}
            run={run}
            onClose={() => setOpen(undefined)}
          />
        )}
      </Show>
    </div>
  );
}

function Table(p: { board: Board; visible: (c: Card) => boolean; onOpen: (id: string) => void; labelName: (id: string) => string }) {
  const [sort, setSort] = createSignal<"id" | "title" | "column" | "due" | "priority">("column");
  const order = ["urgent", "high", "medium", "low"];
  const rows = createMemo(() => {
    const colIndex = (c: Card) => p.board.columns.findIndex((x) => x.id === c.column);
    const num = (c: Card) => Number(c.id.split("-").pop()) || 0;
    const list = p.board.cards.filter(p.visible);
    const by = sort();
    return list.sort((a, b) => {
      if (by === "id") return num(a) - num(b);
      if (by === "title") return a.title.localeCompare(b.title);
      if (by === "due") return (a.due ?? "9999").localeCompare(b.due ?? "9999");
      if (by === "priority") return (order.indexOf(a.priority ?? "") + 5) % 9 - (order.indexOf(b.priority ?? "") + 5) % 9;
      return colIndex(a) - colIndex(b) || (a.rank < b.rank ? -1 : 1);
    });
  });
  const Th = (q: { k: "id" | "title" | "column" | "due" | "priority"; children: string }) => (
    <th class={{ sorted: sort() === q.k }} onClick={() => setSort(q.k)}>
      {q.children}
    </th>
  );
  return (
    <table class="kb-table">
      <thead>
        <tr>
          <Th k="id">ID</Th>
          <Th k="title">Title</Th>
          <Th k="column">Status</Th>
          <th>Assignees</th>
          <th>Labels</th>
          <Th k="priority">Priority</Th>
          <Th k="due">Due</Th>
        </tr>
      </thead>
      <tbody>
        <For each={rows()}>
          {(c) => (
            <tr onClick={() => p.onOpen(c.id)} tabindex="0" onKeyDown={(e) => e.key === "Enter" && p.onOpen(c.id)}>
              <td class="kb-id">{c.id}</td>
              <td>{c.title}</td>
              <td>{p.board.columns.find((x) => x.id === c.column)?.name}</td>
              <td>{(c.assignees ?? []).join(", ")}</td>
              <td>{(c.labels ?? []).map(p.labelName).join(", ")}</td>
              <td>{c.priority ?? ""}</td>
              <td class={dueClass(c.due)}>{c.due ? formatDue(c.due) : ""}</td>
            </tr>
          )}
        </For>
      </tbody>
    </table>
  );
}

export { handle };
