import { For, Show, createMemo, createSignal } from "solid-js";
import type { AppProps } from "@stilla/sdk";
import { Button, Icon } from "@stilla/ui";
import { live } from "../../shared/live";
import { FIELD_TYPES, today, valueText } from "./types";
import type { Base, Field, FieldType, RecordRow, View } from "./types";

type Modal = { kind: "record"; record?: RecordRow; initial?: Record<string, unknown> } | { kind: "field"; field?: Field } | undefined;
type Kind = View["type"];

const fieldLabel = (field: Field) => field.name || "Untitled field";
const recordTitle = (base: Base, record: RecordRow) => {
  const titleField = base.fields.find((field) => field.required && ["text", "long_text"].includes(field.type)) ?? base.fields[0];
  return titleField ? valueText(record.values[titleField.id]) || "Untitled record" : "Untitled record";
};
const monthName = (date: Date) => date.toLocaleDateString(undefined, { month: "long", year: "numeric" });
const dateKey = (date: Date) => `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;

export function BaseApp(props: AppProps) {
  const base = live<Base>(props.sdk, "bases", "base", () => props.path);
  const [activeViewId, setActiveViewId] = createSignal("");
  const [query, setQuery] = createSignal("");
  const [sort, setSort] = createSignal<{ field: string; direction: 1 | -1 }>();
  const [modal, setModal] = createSignal<Modal>();
  const [titleDraft, setTitleDraft] = createSignal<string>();
  const [descriptionDraft, setDescriptionDraft] = createSignal<string>();
  const [month, setMonth] = createSignal(new Date(new Date().getFullYear(), new Date().getMonth(), 1));
  const [busy, setBusy] = createSignal(false);
  const [localError, setLocalError] = createSignal("");
  const data = () => base.data();
  const views = () => data()?.views ?? [];
  const activeView = createMemo(() => views().find((view) => view.id === activeViewId()) ?? views()[0]);
  const activeKind = () => activeView()?.type ?? "table";
  const recordDialog = () => { const current = modal(); return current?.kind === "record" ? current : undefined; };
  const fieldDialog = () => { const current = modal(); return current?.kind === "field" ? current : undefined; };
  const fields = () => data()?.fields ?? [];
  const records = createMemo(() => {
    const b = data();
    if (!b) return [];
    const q = query().trim().toLocaleLowerCase();
    const filtered = b.records.filter((record) => !q || b.fields.some((field) => valueText(record.values[field.id]).toLocaleLowerCase().includes(q)));
    const s = sort();
    if (!s) return filtered;
    const field = b.fields.find((candidate) => candidate.id === s.field);
    if (!field) return filtered;
    return [...filtered].sort((a, c) => {
      const av = a.values[field.id], cv = c.values[field.id];
      const compared = field.type === "number" ? Number(av ?? 0) - Number(cv ?? 0) : valueText(av).localeCompare(valueText(cv), undefined, { numeric: true, sensitivity: "base" });
      return compared * s.direction;
    });
  });

  const act = async (op: unknown | unknown[]) => {
    setBusy(true);
    setLocalError("");
    try { await base.op(op); return true; }
    catch (error) { setLocalError(error instanceof Error ? error.message : String(error)); return false; }
    finally { setBusy(false); }
  };
  const saveRecord = async (record: RecordRow | undefined, values: Record<string, unknown>) => {
    const ok = await act(record ? { op: "update_record", id: record.id, values } : { op: "create_record", values });
    if (ok) setModal(undefined);
    return ok;
  };
  const addField = async (field: { name: string; type: FieldType; required: boolean; options: string[] }) => {
    const ok = await act({ op: "add_field", field });
    if (ok) setModal(undefined);
  };
  const updateField = async (field: Field, patch: { name?: string; required?: boolean; options?: string[] }) => {
    const ok = await act({ op: "update_field", id: field.id, ...patch });
    if (ok) setModal(undefined);
  };
  const removeField = async (field: Field) => {
    if (!window.confirm(`Delete “${field.name}” and its values from every record?`)) return false;
    return act({ op: "delete_field", id: field.id });
  };
  const addView = async (kind: Kind) => {
    const names: Record<Kind, string> = { table: "New table", kanban: "New board", calendar: "New calendar", form: "New form" };
    const ok = await act({ op: "add_view", view: { name: names[kind], type: kind } });
    if (!ok) return;
    const latest = base.data();
    const created = latest?.views.at(-1);
    if (created) setActiveViewId(created.id);
  };
  const createRecord = (initial?: Record<string, unknown>) => setModal({ kind: "record", initial });
  const exportCsv = () => {
    const b = data();
    if (!b) return;
    const quote = (value: unknown) => `"${valueText(value).replaceAll('"', '""')}"`;
    const lines = [b.fields.map((field) => quote(field.name)).join(","), ...b.records.map((record) => b.fields.map((field) => quote(record.values[field.id])).join(","))];
    const blob = new Blob(["\uFEFF" + lines.join("\r\n")], { type: "text/csv;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a"); a.href = url; a.download = `${b.title || "base"}.csv`; a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  };

  return <main class="bs-app">
    <Show when={data()} fallback={<div class="bs-loading"><span class="bs-loader" /> Opening your base…</div>}>
      {(b) => <>
        <header class="bs-header">
          <div class="bs-brand"><span class="bs-brand-icon"><Icon name="grid" /></span><span>BASE</span></div>
          <div class="bs-header-main">
            <input class="bs-title" aria-label="Base name" value={titleDraft() ?? b().title} onInput={(event) => setTitleDraft(event.currentTarget.value)} onBlur={async (event) => { const title = event.currentTarget.value; if (title !== b().title && await act({ op: "update_base", title })) setTitleDraft(undefined); }} />
            <input class="bs-description" aria-label="Base description" placeholder="Add a short description…" value={descriptionDraft() ?? b().description} onInput={(event) => setDescriptionDraft(event.currentTarget.value)} onBlur={async (event) => { const description = event.currentTarget.value; if (description !== b().description && await act({ op: "update_base", description })) setDescriptionDraft(undefined); }} />
          </div>
          <div class="bs-header-actions">
            <span class={`bs-saved ${base.saving() ? "saving" : ""}`}><span class="bs-save-dot" />{base.saving() ? "Saving" : "Saved"}</span>
            <Button icon="download" onClick={exportCsv}>Export CSV</Button>
          </div>
        </header>

        <div class="bs-workspace">
          <aside class="bs-sidebar" aria-label="Base views">
            <div class="bs-sidebar-label">VIEWS <span>{views().length}</span></div>
            <nav class="bs-view-list">
              <For each={views()}>{(view) => <button class={`bs-view ${activeView()?.id === view.id ? "active" : ""}`} onClick={() => setActiveViewId(view.id)}>
                <span class={`bs-view-icon ${view.type}`}>{view.type === "table" ? "▦" : view.type === "kanban" ? "▤" : view.type === "calendar" ? "▣" : "＋"}</span>
                <span>{view.name}</span>
                <span class="bs-view-count">{view.type === "form" ? "↗" : records().length}</span>
              </button>}</For>
            </nav>
            <div class="bs-add-view">
              <span class="bs-sidebar-label">CREATE A VIEW</span>
              <button onClick={() => void addView("table")}><span>▦</span>Table</button>
              <button onClick={() => void addView("kanban")}><span>▤</span>Kanban board</button>
              <button onClick={() => void addView("calendar")}><span>▣</span>Calendar</button>
              <button onClick={() => void addView("form")}><span>＋</span>Form</button>
            </div>
            <div class="bs-sidebar-foot"><span class="bs-live-mark" />Your data lives in this workspace</div>
          </aside>

          <section class="bs-content">
            <div class="bs-view-head">
              <div class="bs-view-heading">
                <span class={`bs-view-icon large ${activeKind()}`}>{activeKind() === "table" ? "▦" : activeKind() === "kanban" ? "▤" : activeKind() === "calendar" ? "▣" : "＋"}</span>
                <div><h1>{activeView()?.name ?? "All records"}</h1><p>{activeKind() === "form" ? "A focused form for adding records" : `${records().length} ${records().length === 1 ? "record" : "records"} in this view`}</p></div>
              </div>
              <div class="bs-view-toolbar">
                <label class="bs-search"><Icon name="search" /><input value={query()} onInput={(event) => setQuery(event.currentTarget.value)} placeholder="Find a record" aria-label="Search records" /></label>
                <Show when={query()}><Button onClick={() => setQuery("")}>Clear</Button></Show>
                <Show when={activeKind() !== "form"}><Button icon="plus" variant="primary" onClick={() => createRecord()}>New record</Button></Show>
              </div>
            </div>

            <Show when={localError() || base.error()}><div class="bs-error" role="alert"><Icon name="info" />{localError() || base.error()}</div></Show>

            <Show when={activeKind() === "table"}>
              <TableView base={b()} records={records()} sort={sort()} onSort={(field) => setSort((old) => old?.field === field ? { field, direction: old.direction === 1 ? -1 : 1 } : { field, direction: 1 })} onOpen={(record) => setModal({ kind: "record", record })} onCreate={() => createRecord()} onAddField={() => setModal({ kind: "field" })} onEditField={(field) => setModal({ kind: "field", field })} />
            </Show>
            <Show when={activeKind() === "kanban"}>
              <KanbanView base={b()} view={activeView()} records={records()} onOpen={(record) => setModal({ kind: "record", record })} onCreate={(value) => createRecord(value)} onMove={(record, field, value) => void act({ op: "update_record", id: record.id, values: { [field.id]: value } })} onGroupChange={(field) => { const view = activeView(); if (view) void act({ op: "update_view", id: view.id, group_by: field.id, date_field: view.date_field ?? null }); }} onAddField={() => setModal({ kind: "field" })} />
            </Show>
            <Show when={activeKind() === "calendar"}>
              <CalendarView base={b()} view={activeView()} records={records()} month={month()} onMonth={setMonth} onOpen={(record) => setModal({ kind: "record", record })} onCreate={(day) => { const field = b().fields.find((item) => item.id === activeView()?.date_field) ?? b().fields.find((item) => item.type === "date"); createRecord(day && field ? { [field.id]: day } : undefined); }} onDateChange={(field) => { const view = activeView(); if (view) void act({ op: "update_view", id: view.id, group_by: view.group_by ?? null, date_field: field.id }); }} onAddField={() => setModal({ kind: "field" })} />
            </Show>
            <Show when={activeKind() === "form"}>
              <section class="bs-form-page"><div class="bs-form-cover"><div class="bs-form-mark">＋</div><span>NEW ENTRY</span></div><div class="bs-form-page-body"><div><p class="bs-eyebrow">CREATE A RECORD</p><h2>{b().title}</h2><p class="bs-form-description">{b().description || "Add a record to this collection. Your changes are saved to the workspace."}</p></div><RecordFields fields={fields()} initial={{}} onSubmit={(values) => saveRecord(undefined, values)} busy={busy()} submitLabel="Create record" /></div></section>
            </Show>
          </section>
        </div>

        <Show when={modal()}>{(currentModal) => <div class="bs-overlay" role="presentation" onMouseDown={(event) => { if (event.target === event.currentTarget) setModal(undefined); }}>
          <section class="bs-dialog" role="dialog" aria-modal="true" aria-labelledby="bs-dialog-title">
            <header class="bs-dialog-head"><div><span class="bs-eyebrow">{recordDialog() ? recordDialog()!.record ? "RECORD" : "NEW ENTRY" : fieldDialog()?.field ? "FIELD SETTINGS" : "SCHEMA"}</span><h2 id="bs-dialog-title">{recordDialog() ? recordDialog()!.record ? recordTitle(b(), recordDialog()!.record!) : "Create a record" : fieldDialog()?.field ? `Edit ${fieldDialog()!.field!.name}` : "Add a field"}</h2></div><button class="bs-close" aria-label="Close" onClick={() => setModal(undefined)}>×</button></header>
            <Show when={localError()}><p class="bs-dialog-error" role="alert">{localError()}</p></Show>
            <Show when={recordDialog()}>{(entry) => <>
              <RecordFields fields={fields()} initial={entry().record?.values ?? entry().initial ?? {}} onSubmit={(values) => void saveRecord(entry().record, values)} busy={busy()} submitLabel={entry().record ? "Save changes" : "Create record"} />
              <Show when={entry().record}>{(record) => <button class="bs-delete-record" onClick={async () => { if (window.confirm("Delete this record?")) { const ok = await act({ op: "delete_record", id: record().id }); if (ok) setModal(undefined); } }}>Delete this record</button>}</Show>
            </>}</Show>
            <Show when={fieldDialog()}>{(entry) => <FieldForm field={entry().field!} busy={busy()} onAdd={addField} onSave={(patch) => { const field = entry().field; if (field) void updateField(field, patch); }} onDelete={async () => { const field = entry().field; if (field && await removeField(field)) setModal(undefined); }} />}</Show>
          </section>
        </div>}</Show>
      </>}
    </Show>
  </main>;
}

function TableView(props: { base: Base; records: RecordRow[]; sort?: { field: string; direction: 1 | -1 }; onSort: (id: string) => void; onOpen: (record: RecordRow) => void; onCreate: () => void; onAddField: () => void; onEditField: (field: Field) => void }) {
  const [shown, setShown] = createSignal(100);
  const visible = () => props.records.slice(0, shown());
  return <div class="bs-table-wrap"><table class="bs-table"><thead><tr><th class="bs-row-number">#</th><For each={props.base.fields}>{(field) => <th><button class={`bs-th ${props.sort?.field === field.id ? "sorted" : ""}`} onClick={() => props.onSort(field.id)}><FieldGlyph field={field} /><span>{fieldLabel(field)}</span>{props.sort?.field === field.id && <span>{props.sort.direction === 1 ? "↑" : "↓"}</span>}<span class="bs-col-settings" title="Field settings" onClick={(event) => { event.stopPropagation(); props.onEditField(field); }}>···</span></button></th>}</For><th class="bs-add-column"><button onClick={props.onAddField} aria-label="Add field">＋</button></th></tr></thead>
    <tbody><For each={visible()}>{(record, index) => <tr tabindex={0} onClick={() => props.onOpen(record)} onKeyDown={(event) => { if (event.key === "Enter" || event.key === " ") { event.preventDefault(); props.onOpen(record); } }}><td class="bs-row-number">{String(index() + 1).padStart(2, "0")}</td><For each={props.base.fields}>{(field) => <td><CellValue field={field} value={record.values[field.id]} /></td>}</For><td /></tr>}</For><Show when={!props.records.length}><tr><td colspan={props.base.fields.length + 2}><div class="bs-empty"><span>▦</span><strong>No records yet</strong><p>Add your first record to start shaping this base.</p><button class="bs-button primary" onClick={(event) => { event.stopPropagation(); props.onCreate(); }}>＋ Add first record</button></div></td></tr></Show>
    <tr class="bs-table-add"><td class="bs-row-number">＋</td><td colspan={props.base.fields.length + 1}><button onClick={() => props.onCreate()}>Add a record</button></td></tr></tbody></table><div class="bs-table-footer"><span>Showing {visible().length} of {props.records.length} records</span><Show when={visible().length < props.records.length}><button onClick={() => setShown((count) => count + 100)}>Load 100 more</button></Show></div></div>;
}

function FieldGlyph(props: { field: Field }) {
  const glyph: Record<FieldType, string> = { text: "Aa", long_text: "¶", number: "#", date: "▦", checkbox: "□", select: "●", person: "◉", url: "↗" };
  return <span class={`bs-field-glyph ${props.field.type}`}>{glyph[props.field.type]}</span>;
}

function CellValue(props: { field: Field; value: unknown }) {
  if (props.field.type === "checkbox") return <span class={`bs-check-cell ${props.value ? "checked" : ""}`}>{props.value ? "✓" : ""}</span>;
  if (props.field.type === "select" && props.value) return <span class="bs-select-pill">{valueText(props.value)}</span>;
  if (props.field.type === "date" && props.value) return <span class="bs-date-cell">{new Date(`${props.value}T00:00:00`).toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" })}</span>;
  if (props.field.type === "person" && props.value) return <span class="bs-person-cell"><i>{valueText(props.value).slice(0, 1).toUpperCase()}</i>{valueText(props.value)}</span>;
  return <span class={`bs-cell-text ${!props.value ? "empty" : ""}`}>{valueText(props.value) || "—"}</span>;
}

function KanbanView(props: { base: Base; view?: View; records: RecordRow[]; onOpen: (record: RecordRow) => void; onCreate: (values?: Record<string, unknown>) => void; onMove: (record: RecordRow, field: Field, value: string | null) => void; onGroupChange: (field: Field) => void; onAddField: () => void }) {
  const statusField = () => props.base.fields.find((field) => field.id === props.view?.group_by) ?? props.base.fields.find((field) => field.type === "select");
  const groupField = () => statusField() ?? props.base.fields[0]!;
  const options = () => groupField().type === "select" ? groupField().options : [...new Set(props.records.map((record) => valueText(record.values[groupField().id])).filter(Boolean))];
  const columnOptions = () => [...options(), "No value"];
  const [drag, setDrag] = createSignal("");
  const [expanded, setExpanded] = createSignal<Set<string>>(new Set());
  return <div class="bs-board-wrap"><div class="bs-board-meta"><span class="bs-board-legend"><i /> Drag records to update <b>{groupField().name}</b></span><label class="bs-group-picker">Group by <select value={groupField().id} onChange={(event) => { const field = props.base.fields.find((candidate) => candidate.id === event.currentTarget.value); if (field) props.onGroupChange(field); }}><For each={props.base.fields.filter((field) => field.type === "select")}>{(field) => <option value={field.id}>{field.name}</option>}</For></select></label><span>{columnOptions().length} groups</span></div>
    <div class="bs-board" onDragOver={(event) => event.preventDefault()}>
      <For each={columnOptions()}>{(option) => {
        const value = option === "No value" ? "" : option;
        const cards = () => props.records.filter((record) => valueText(record.values[groupField().id]) === value);
        return <section class="bs-board-column" onDragEnter={() => setDrag(value)} onDragLeave={() => setDrag("")} onDrop={(event) => { event.preventDefault(); const record = props.records.find((row) => row.id === event.dataTransfer?.getData("text/plain")); if (record) props.onMove(record, groupField(), value || null); setDrag(""); }}>
          <header class={`bs-board-column-head ${drag() === value ? "dropping" : ""}`}><span class={`bs-column-dot color-${Math.max(0, options().indexOf(option)) % 6}`} /><strong>{option}</strong><span>{cards().length}</span><button aria-label={`Add record to ${option}`} onClick={() => props.onCreate(value ? { [groupField().id]: value } : undefined)}>＋</button></header>
          <div class="bs-board-cards"><For each={expanded().has(option) ? cards() : cards().slice(0, 100)}>{(record) => <article class="bs-record-card" draggable="true" onDragStart={(event) => { event.dataTransfer?.setData("text/plain", record.id); if (event.dataTransfer) event.dataTransfer.effectAllowed = "move"; }} onClick={() => props.onOpen(record)}>
            <div class="bs-record-card-top"><span class="bs-record-id">{record.id.slice(0, 6).toUpperCase()}</span><span class="bs-card-menu">···</span></div><h3>{recordTitle(props.base, record)}</h3>
            <For each={props.base.fields.filter((field) => field.id !== groupField().id && record.values[field.id] != null).slice(0, 3)}>{(field) => <div class="bs-card-property"><FieldGlyph field={field} /><span>{valueText(record.values[field.id])}</span></div>}</For>
            <div class="bs-card-footer"><span class="bs-card-updated">Updated {record.updated ? new Date(record.updated).toLocaleDateString(undefined, { month: "short", day: "numeric" }) : "just now"}</span><span class="bs-card-arrow">↗</span></div>
          </article>}</For><Show when={!expanded().has(option) && cards().length > 100}><button class="bs-show-more" onClick={() => setExpanded((current) => new Set([...current, option]))}>Show {cards().length - 100} more</button></Show><button class="bs-board-add" onClick={() => props.onCreate(value ? { [groupField().id]: value } : undefined)}>＋ Add record</button></div>
        </section>;
      }}</For>
      <Show when={!props.base.fields.some((field) => field.type === "select")}><button class="bs-board-new-column" onClick={props.onAddField}>＋ Add a select field to create groups</button></Show>
    </div></div>;
}

function CalendarView(props: { base: Base; view?: View; records: RecordRow[]; month: Date; onMonth: (date: Date) => void; onOpen: (record: RecordRow) => void; onCreate: (day?: string) => void; onDateChange: (field: Field) => void; onAddField: () => void }) {
  const dateField = () => props.base.fields.find((field) => field.id === props.view?.date_field && field.type === "date") ?? props.base.fields.find((field) => field.type === "date");
  const first = () => new Date(props.month.getFullYear(), props.month.getMonth(), 1);
  const days = () => {
    const start = new Date(first());
    start.setDate(1 - ((start.getDay() + 6) % 7));
    return Array.from({ length: 42 }, (_, i) => { const day = new Date(start); day.setDate(start.getDate() + i); return day; });
  };
  const items = (date: Date) => props.records.filter((record) => record.values[dateField()?.id ?? ""] === dateKey(date));
  const stepMonth = (delta: number) => props.onMonth(new Date(props.month.getFullYear(), props.month.getMonth() + delta, 1));
  return <div class="bs-calendar-wrap"><div class="bs-calendar-toolbar"><div class="bs-calendar-nav"><button aria-label="Previous month" onClick={() => stepMonth(-1)}>‹</button><button class="bs-today" onClick={() => props.onMonth(new Date(new Date().getFullYear(), new Date().getMonth(), 1))}>Today</button><button aria-label="Next month" onClick={() => stepMonth(1)}>›</button><h2>{monthName(props.month)}</h2></div><Show when={dateField()}>{(field) => <label class="bs-calendar-field">Date field <select value={field().id} onChange={(event) => { const next = props.base.fields.find((item) => item.id === event.currentTarget.value); if (next) props.onDateChange(next); }}><For each={props.base.fields.filter((item) => item.type === "date")}>{(item) => <option value={item.id}>{item.name}</option>}</For></select></label>}</Show></div>
    <Show when={dateField()} fallback={<div class="bs-calendar-empty"><span>▣</span><h3>Calendar needs a date field</h3><p>Add one to place your records on the calendar.</p><Button icon="plus" variant="primary" onClick={props.onAddField}>Add a field</Button></div>}><div class="bs-calendar-grid"><div class="bs-calendar-weekdays">{["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map((day) => <span>{day}</span>)}</div>
      <div class="bs-calendar-days"><For each={days()}>{(day) => {
        const inMonth = day.getMonth() === props.month.getMonth();
        const todayFlag = dateKey(day) === today();
        return <div class={`bs-day ${inMonth ? "" : "outside"} ${todayFlag ? "today" : ""}`}>
          <div class="bs-day-head"><span class="bs-day-number">{day.getDate()}</span><button aria-label={`Add record on ${day.toLocaleDateString()}`} onClick={() => props.onCreate(dateKey(day))}>＋</button></div>
          <div class="bs-day-events"><For each={items(day).slice(0, 3)}>{(record) => <button class="bs-day-event" onClick={() => props.onOpen(record)}><span />{recordTitle(props.base, record)}</button>}</For>
            <Show when={items(day).length > 3}><span class="bs-more-events">+{items(day).length - 3} more</span></Show></div>
        </div>;
      }}</For></div>
    </div></Show></div>;
}

function RecordFields(props: { fields: Field[]; initial: Record<string, unknown>; onSubmit: (values: Record<string, unknown>) => Promise<boolean> | boolean | void; busy: boolean; submitLabel: string }) {
  const [values, setValues] = createSignal<Record<string, unknown>>({ ...props.initial });
  const set = (field: Field, raw: string | boolean) => setValues((old) => ({ ...old, [field.id]: raw }));
  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    const clean: Record<string, unknown> = {};
    for (const field of props.fields) {
      const value = values()[field.id];
      if (field.type === "checkbox") { if (typeof value === "boolean") clean[field.id] = value; continue; }
      if (value === undefined || value === "") { clean[field.id] = null; continue; }
      if (field.type === "number") {
        const number = Number(value);
        if (!Number.isFinite(number)) continue;
        clean[field.id] = number;
      } else clean[field.id] = value;
    }
    void Promise.resolve(props.onSubmit(clean)).then((saved) => { if (saved !== false) setValues({ ...props.initial }); });
  };
  return <form class="bs-record-form" onSubmit={submit}>
    <div class="bs-form-fields"><For each={props.fields}>{(field) => <label class={`bs-field-control ${field.type === "long_text" ? "wide" : ""}`}>
      <span>{field.name}{field.required && <b>*</b>}</span>
      {field.type === "select" ? <select required={field.required} value={valueText(values()[field.id])} onChange={(event) => set(field, event.currentTarget.value)}><option value="">Choose…</option><For each={field.options}>{(option) => <option value={option}>{option}</option>}</For></select>
        : field.type === "checkbox" ? <span class="bs-checkbox-control"><input type="checkbox" checked={Boolean(values()[field.id])} onChange={(event) => set(field, event.currentTarget.checked)} />{Boolean(values()[field.id]) ? "Yes" : "No"}</span>
        : field.type === "long_text" ? <textarea required={field.required} rows={4} value={valueText(values()[field.id])} placeholder="Add details…" onInput={(event) => set(field, event.currentTarget.value)} />
        : <input required={field.required} type={field.type === "number" ? "number" : field.type === "date" ? "date" : field.type === "url" ? "url" : "text"} step={field.type === "number" ? "any" : undefined} value={valueText(values()[field.id])} placeholder={field.type === "person" ? "Name or email" : "Enter a value"} onInput={(event) => set(field, event.currentTarget.value)} />}
    </label>}</For></div>
    <div class="bs-form-actions"><span>Saved with version history</span><Button type="submit" variant="primary" disabled={props.busy}>{props.busy ? "Saving…" : props.submitLabel}</Button></div>
  </form>;
}

function FieldForm(props: { field?: Field; busy: boolean; onAdd: (field: { name: string; type: FieldType; required: boolean; options: string[] }) => void; onSave: (patch: { name?: string; required?: boolean; options?: string[] }) => void; onDelete: () => void | Promise<void> }) {
  const [name, setName] = createSignal(props.field?.name ?? "");
  const [type, setType] = createSignal<FieldType>(props.field?.type ?? "text");
  const [required, setRequired] = createSignal(props.field?.required ?? false);
  const [optionsText, setOptionsText] = createSignal(props.field?.options.join("\n") ?? "Option 1\nOption 2");
  const options = () => optionsText().split(/[\n,]/).map((item) => item.trim()).filter(Boolean);
  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    if (props.field) props.onSave({ name: name().trim(), required: required(), options: options() });
    else props.onAdd({ name: name().trim(), type: type(), required: required(), options: options() });
  };
  return <form class="bs-field-form" onSubmit={submit}>
    <label class="bs-field-control"><span>Field name</span><input required maxlength={80} value={name()} onInput={(event) => setName(event.currentTarget.value)} placeholder="e.g. Project owner" /></label>
    <Show when={!props.field}><label class="bs-field-control"><span>Field type</span><select value={type()} onChange={(event) => setType(event.currentTarget.value as FieldType)}><For each={FIELD_TYPES}>{(option) => <option value={option.id}>{option.name} — {option.detail}</option>}</For></select></label></Show>
    <Show when={type() === "select"}><label class="bs-field-control"><span>Options <small>One per line</small></span><textarea rows={4} value={optionsText()} onInput={(event) => setOptionsText(event.currentTarget.value)} /></label></Show>
    <label class="bs-required-toggle"><input type="checkbox" checked={required()} onChange={(event) => setRequired(event.currentTarget.checked)} /><span><strong>Require a value</strong><small>New and edited records must fill this field.</small></span></label>
    <div class="bs-form-actions"><Show when={props.field}><button type="button" class="bs-danger-text" onClick={props.onDelete}>Delete field</button></Show><span class="bs-grow" /><Button type="submit" variant="primary" disabled={props.busy}>{props.busy ? "Saving…" : props.field ? "Save field" : "Add field"}</Button></div>
  </form>;
}
