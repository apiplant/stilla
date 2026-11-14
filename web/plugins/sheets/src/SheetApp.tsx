import { For, Show, createMemo, createSignal, onCleanup, onSettled } from "solid-js";
import type { AppProps } from "@stilla/sdk";
import { ApiError } from "@stilla/sdk";
import { Button, Icon, Spinner } from "@stilla/ui";
import { Model } from "@ironcalc/wasm-xlsx";
import { cellAddress, columnLabel, decodeWorkbook, downloadBytes, encodeWorkbook, extensionOf, init, newWorkbook, parseDelimited, toDelimited } from "./codec";

const CELL_WIDTH = 132;
const ROW_HEIGHT = 28;
const ROW_HEADER = 52;
const WINDOW_ROWS = 38;
const WINDOW_COLUMNS = 12;
const MAX_ROWS = 100_000;
const MAX_COLUMNS = 1_000;
const MAX_IMPORT_CELLS = 1_000_000;
const EMPTY_STYLES = { "background-color": undefined, color: undefined, "font-weight": undefined, "font-style": undefined, "text-decoration": undefined, "text-align": "left" as const };

type Position = { row: number; column: number };
type Viewport = { row: number; column: number };
type ScrollOffset = { top: number; left: number };

function errorText(error: unknown): string {
  if (error instanceof ApiError && error.status === 412) return "This file changed somewhere else. Reload the sheet before saving to keep both sets of edits.";
  return error instanceof Error ? error.message : String(error);
}

function workbookName(path: string): string {
  const name = path.split("/").at(-1) ?? "Untitled";
  return name.replace(/\.(ssheet|xlsx|csv)$/i, "");
}

function cellStyle(model: Model, sheet: number, row: number, column: number) {
  try {
    const style = model.getCellStyle(sheet, row, column).style;
    const fill = model.resolveColor(style.fill.color);
    const color = model.resolveColor(style.font.color);
    const align = style.alignment?.horizontal;
    const input = model.getCellContent(sheet, row, column);
    const generalAlignment = input.startsWith("=") || /^[-+]?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?$/i.test(input.trim()) ? "right" : "left";
    return {
      "background-color": fill || undefined,
      color: color || undefined,
      "font-weight": style.font.b ? "700" : undefined,
      "font-style": style.font.i ? "italic" : undefined,
      "text-decoration": style.font.u ? "underline" : style.font.strike ? "line-through" : undefined,
      "text-align": align === "left" || align === "center" || align === "right" ? align : generalAlignment as "left" | "center" | "right",
    };
  } catch {
    return EMPTY_STYLES;
  }
}

function maxUsedRange(model: Model, sheet: number): { rows: number; columns: number } {
  const usedRows = new Set<number>();
  for (let column = 1; column <= MAX_COLUMNS; column += 1) {
    for (const row of model.getRowsWithData(sheet, column)) usedRows.add(row);
  }
  let rows = 1;
  for (const row of usedRows) rows = Math.max(rows, row);
  const usedColumns = new Set<number>();
  for (const row of usedRows) {
    for (const column of model.getColumnsWithData(sheet, row)) usedColumns.add(column);
  }
  let columns = 1;
  for (const column of usedColumns) columns = Math.max(columns, column);
  return { rows, columns };
}

function matrixIsTooLarge(rows: string[][]): boolean {
  let columns = 1;
  for (const row of rows) columns = Math.max(columns, row.length);
  return rows.length * columns > MAX_IMPORT_CELLS;
}

function rowsForCsv(model: Model, sheet: number): string[][] {
  const extent = maxUsedRange(model, sheet);
  if (extent.rows * extent.columns > MAX_IMPORT_CELLS) {
    throw new Error("This sheet is too large to export as CSV. Export the workbook as XLSX to preserve the full sheet.");
  }
  return Array.from({ length: extent.rows }, (_, r) =>
    Array.from({ length: extent.columns }, (_, c) => model.getCellContent(sheet, r + 1, c + 1)),
  );
}

export function SheetApp(props: AppProps) {
  const [model, setModel] = createSignal<Model>();
  const [sheet, setSheet] = createSignal(0);
  const [active, setActive] = createSignal<Position>({ row: 1, column: 1 });
  const [edit, setEdit] = createSignal<{ address: string; value: string }>();
  const [formulaValue, setFormulaValue] = createSignal("");
  const [dirty, setDirty] = createSignal(false);
  const [saving, setSaving] = createSignal(false);
  const [loading, setLoading] = createSignal(true);
  const [error, setError] = createSignal("");
  const [status, setStatus] = createSignal("All changes saved");
  const [etag, setEtag] = createSignal(props.meta.etag);
  const [revision, setRevision] = createSignal(0);
  const [viewport, setViewport] = createSignal<Viewport>({ row: 1, column: 1 });
  const [scrollOffset, setScrollOffset] = createSignal<ScrollOffset>({ top: 0, left: 0 });
  const [renaming, setRenaming] = createSignal(false);
  const canEdit = () => props.mode === "edit";
  const currentSheet = () => sheet();
  const properties = createMemo(() => {
    revision();
    return model()?.getWorksheetsProperties() ?? [];
  });
  const sheetName = createMemo(() => properties()[currentSheet()]?.name ?? "Sheet1");
  const rows = createMemo(() => Array.from({ length: Math.min(WINDOW_ROWS, MAX_ROWS - viewport().row + 1) }, (_, i) => viewport().row + i));
  const columns = createMemo(() => Array.from({ length: Math.min(WINDOW_COLUMNS, MAX_COLUMNS - viewport().column + 1) }, (_, i) => viewport().column + i));
  const selectedAddress = createMemo(() => cellAddress(active().row, active().column));
  let grid!: HTMLDivElement;

  const refreshCell = (position = active()) => {
    const workbook = model();
    if (!workbook) return;
    setFormulaValue(workbook.getCellContent(currentSheet(), position.row, position.column));
  };

  onSettled(() => {
    let canceled = false;
    const load = async () => {
      setLoading(true);
      setError("");
      try {
        await init();
        const ext = extensionOf(props.path);
        let loaded: Model;
        if (ext === "ssheet") {
          loaded = decodeWorkbook(await props.sdk.file(props.path).text(), workbookName(props.path));
        } else {
          const response = await props.sdk.client.read(props.path);
          if (ext === "xlsx") {
            loaded = Model.fromXlsx(new Uint8Array(await response.arrayBuffer()), workbookName(props.path), "en", "UTC", "en");
          } else {
            loaded = newWorkbook(workbookName(props.path));
            const entries = parseDelimited(await response.text());
            if (matrixIsTooLarge(entries)) {
              throw new Error("This CSV has more than one million cells. Split it into smaller sheets before opening it here.");
            }
            for (let r = 0; r < entries.length; r += 1) {
              for (let c = 0; c < entries[r]!.length; c += 1) {
                const value = entries[r]![c]!;
                if (value !== "") loaded.setUserInput(0, r + 1, c + 1, value);
              }
            }
          }
        }
        loaded.evaluate();
        if (canceled) { loaded.free(); return; }
        setModel(loaded);
        setSheet(loaded.getSelectedSheet());
        setActive({ row: 1, column: 1 });
        setFormulaValue(loaded.getCellContent(loaded.getSelectedSheet(), 1, 1));
        setDirty(false);
        setStatus("All changes saved");
      } catch (loadError) {
        setError(errorText(loadError));
      } finally {
        if (!canceled) setLoading(false);
      }
    };
    void load();
    return () => { canceled = true; };
  });

  onCleanup(() => model()?.free());

  const commitInput = (value: string) => {
    const workbook = model();
    if (!workbook || !canEdit()) return;
    try {
      workbook.setUserInput(currentSheet(), active().row, active().column, value);
      workbook.evaluate();
      setRevision((n) => n + 1);
      setDirty(true);
      setStatus("Unsaved changes");
      setFormulaValue(value);
      setEdit(undefined);
      setError("");
    } catch (valueError) {
      setError(errorText(valueError));
    }
  };

  const save = async () => {
    const workbook = model();
    if (!workbook || !dirty() || !canEdit()) return;
    setSaving(true);
    setError("");
    setStatus("Saving…");
    try {
      const ext = extensionOf(props.path);
      if (ext === "xlsx") {
        const xlsx = workbook.toXlsx();
        const body = xlsx.buffer.slice(xlsx.byteOffset, xlsx.byteOffset + xlsx.byteLength) as ArrayBuffer;
        const result = await props.sdk.file(props.path).write(body, etag());
        setEtag(result.etag);
      } else if (ext === "csv") {
        const result = await props.sdk.file(props.path).write(toDelimited(rowsForCsv(workbook, currentSheet())), etag());
        setEtag(result.etag);
      } else {
        const result = await props.sdk.file(props.path).write(encodeWorkbook(workbook), etag());
        setEtag(result.etag);
      }
      setDirty(false);
      setStatus("All changes saved");
    } catch (saveError) {
      setError(errorText(saveError));
      setStatus("Could not save");
    } finally {
      setSaving(false);
    }
  };

  const activate = (row: number, column: number) => {
    if (row < 1 || row > MAX_ROWS || column < 1 || column > MAX_COLUMNS) return;
    const workbook = model();
    if (!workbook) return;
    workbook.setSelectedSheet(currentSheet());
    workbook.setSelectedCell(row, column);
    setActive({ row, column });
    setFormulaValue(workbook.getCellContent(currentSheet(), row, column));
    if (edit()) setEdit(undefined);
  };

  const startEdit = (row: number, column: number, value?: string) => {
    if (!canEdit()) return;
    const workbook = model();
    if (!workbook) return;
    activate(row, column);
    const address = cellAddress(row, column);
    const initial = value ?? workbook.getCellContent(currentSheet(), row, column);
    setEdit({ address, value: initial });
    setFormulaValue(initial);
    requestAnimationFrame(() => document.querySelector<HTMLInputElement>(`.ss-cell-input[data-cell="${address}"]`)?.focus());
  };

  const move = (row: number, column: number) => {
    activate(row, column);
    const current = viewport();
    const firstRow = row < current.row ? row : row >= current.row + WINDOW_ROWS ? row - WINDOW_ROWS + 1 : current.row;
    const firstColumn = column < current.column ? column : column >= current.column + WINDOW_COLUMNS ? column - WINDOW_COLUMNS + 1 : current.column;
    setViewport({ row: Math.max(1, firstRow), column: Math.max(1, firstColumn) });
    requestAnimationFrame(() => {
      const top = row * ROW_HEIGHT;
      const left = ROW_HEADER + (column - 1) * CELL_WIDTH + (grid.scrollLeft > 0 ? ROW_HEADER : 0);
      if (top < grid.scrollTop + ROW_HEIGHT) grid.scrollTop = Math.max(0, top - ROW_HEIGHT);
      else if (top + ROW_HEIGHT > grid.scrollTop + grid.clientHeight) grid.scrollTop = top + ROW_HEIGHT - grid.clientHeight;
      if (left < grid.scrollLeft + ROW_HEADER) grid.scrollLeft = Math.max(ROW_HEADER, ROW_HEADER + (column - 1) * CELL_WIDTH);
      else if (left + CELL_WIDTH > grid.scrollLeft + grid.clientWidth) grid.scrollLeft = left + CELL_WIDTH - grid.clientWidth;
      document.querySelector<HTMLButtonElement>(`.ss-cell[data-cell="${cellAddress(row, column)}"]`)?.focus();
    });
  };

  const keyCell = (event: KeyboardEvent, row: number, column: number) => {
    if (event.key === "ArrowUp" || event.key === "ArrowDown" || event.key === "ArrowLeft" || event.key === "ArrowRight" || event.key === "Tab" || event.key === "Enter") {
      event.preventDefault();
      if (event.key === "ArrowUp") move(row - 1, column);
      else if (event.key === "ArrowDown" || event.key === "Enter") move(row + 1, column);
      else if (event.key === "ArrowLeft") move(row, column - 1);
      else move(row, column + (event.shiftKey ? -1 : 1));
    } else if (event.key === "F2") {
      event.preventDefault();
      startEdit(row, column);
    } else if (canEdit() && event.key.length === 1 && !event.metaKey && !event.ctrlKey && !event.altKey) {
      event.preventDefault();
      startEdit(row, column, event.key);
    }
  };

  const importFile = async (event: Event & { currentTarget: HTMLInputElement }) => {
    const file = event.currentTarget.files?.[0];
    event.currentTarget.value = "";
    if (!file || !canEdit()) return;
    try {
      await init();
      let replacement: Model;
      if (/\.xlsx$/i.test(file.name)) {
        replacement = Model.fromXlsx(new Uint8Array(await file.arrayBuffer()), file.name.replace(/\.xlsx$/i, ""), "en", "UTC", "en");
        replacement.evaluate();
      } else if (/\.csv$/i.test(file.name)) {
        replacement = newWorkbook(file.name.replace(/\.csv$/i, ""));
        const entries = parseDelimited(await file.text());
        if (matrixIsTooLarge(entries)) {
          throw new Error("This file has more than one million cells. Split it into smaller sheets before importing.");
        }
        for (let r = 0; r < entries.length; r += 1) {
          for (let c = 0; c < entries[r]!.length; c += 1) {
            const value = entries[r]![c]!;
            if (value !== "") replacement.setUserInput(0, r + 1, c + 1, value);
          }
        }
        replacement.evaluate();
      } else throw new Error("Choose an .xlsx or .csv file.");
      model()?.free();
      setModel(replacement);
      setSheet(replacement.getSelectedSheet());
      setActive({ row: 1, column: 1 });
      setFormulaValue(replacement.getCellContent(replacement.getSelectedSheet(), 1, 1));
      setViewport({ row: 1, column: 1 });
      setScrollOffset({ top: 0, left: 0 });
      grid.scrollTop = 0;
      grid.scrollLeft = 0;
      setRevision((n) => n + 1);
      setDirty(true);
      setStatus("Imported · save to keep these changes");
      setError("");
    } catch (importError) {
      setError(errorText(importError));
    }
  };

  const exportXlsx = () => {
    const workbook = model();
    if (!workbook) return;
    try {
      downloadBytes(workbook.toXlsx(), `${workbookName(props.path)}.xlsx`, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet");
    } catch (exportError) { setError(errorText(exportError)); }
  };

  const exportCsv = () => {
    const workbook = model();
    if (!workbook) return;
    try {
      const bytes = new TextEncoder().encode(toDelimited(rowsForCsv(workbook, currentSheet())));
      downloadBytes(bytes, `${sheetName()}.csv`, "text/csv;charset=utf-8");
    } catch (exportError) { setError(errorText(exportError)); }
  };

  const addSheet = () => {
    const workbook = model();
    if (!workbook || !canEdit()) return;
    workbook.newSheet();
    const next = workbook.getWorksheetsProperties().length - 1;
    workbook.setSelectedSheet(next);
    setSheet(next);
    setActive({ row: 1, column: 1 });
    setFormulaValue("");
    setViewport({ row: 1, column: 1 });
    setScrollOffset({ top: 0, left: 0 });
    grid.scrollTop = 0;
    grid.scrollLeft = 0;
    setRevision((n) => n + 1);
    setDirty(true);
  };

  const selectSheet = (index: number) => {
    const workbook = model();
    if (!workbook) return;
    workbook.setSelectedSheet(index);
    setSheet(index);
    setActive({ row: 1, column: 1 });
    setFormulaValue(workbook.getCellContent(index, 1, 1));
    setViewport({ row: 1, column: 1 });
    setScrollOffset({ top: 0, left: 0 });
    grid.scrollTop = 0;
    grid.scrollLeft = 0;
    setRevision((n) => n + 1);
    setRenaming(false);
  };

  const renameSheet = (value: string) => {
    const name = value.trim();
    if (!name) { setRenaming(false); return; }
    try {
      model()?.renameSheet(currentSheet(), name);
      setRevision((n) => n + 1);
      setDirty(true);
    } catch (renameError) { setError(errorText(renameError)); }
    setRenaming(false);
  };

  const undo = () => {
    const workbook = model();
    if (!workbook?.canUndo() || !canEdit()) return;
    workbook.undo();
    workbook.evaluate();
    setRevision((n) => n + 1);
    setDirty(true);
    refreshCell();
  };

  const redo = () => {
    const workbook = model();
    if (!workbook?.canRedo() || !canEdit()) return;
    workbook.redo();
    workbook.evaluate();
    setRevision((n) => n + 1);
    setDirty(true);
    refreshCell();
  };

  const onScroll = (event: Event & { currentTarget: HTMLDivElement }) => {
    const target = event.currentTarget;
    if (target.scrollLeft > 0 && target.scrollLeft < ROW_HEADER) target.scrollLeft = ROW_HEADER;
    setScrollOffset({ top: target.scrollTop, left: target.scrollLeft });
    const next = {
      row: Math.max(1, Math.floor(target.scrollTop / ROW_HEIGHT) + 1),
      column: Math.max(1, Math.floor(Math.max(0, target.scrollLeft - ROW_HEADER) / CELL_WIDTH) + 1),
    };
    setViewport((old) => old.row === next.row && old.column === next.column ? old : next);
  };

  const onGridPaste = (event: ClipboardEvent) => {
    if (!canEdit() || !model()) return;
    if (event.target instanceof HTMLInputElement || (event.target instanceof HTMLElement && event.target.isContentEditable)) return;
    const text = event.clipboardData?.getData("text/plain");
    if (!text) return;
    event.preventDefault();
    const table = parseDelimited(text, text.includes("\t") ? "\t" : undefined);
    if (matrixIsTooLarge(table)) { setError("That paste contains more than one million cells."); return; }
    const workbook = model()!;
    for (let r = 0; r < table.length; r += 1) {
      for (let c = 0; c < table[r]!.length; c += 1) {
        const row = active().row + r;
        const column = active().column + c;
        if (row <= MAX_ROWS && column <= MAX_COLUMNS) {
          workbook.setUserInput(currentSheet(), row, column, table[r]![c]!);
        }
      }
    }
    workbook.evaluate();
    setRevision((n) => n + 1);
    setDirty(true);
    setStatus("Pasted · unsaved changes");
    setFormulaValue(workbook.getCellContent(currentSheet(), active().row, active().column));
  };

  return (
    <section class="ss-app" aria-label="Spreadsheet editor">
      <Show when={!loading()} fallback={<div class="ss-loading"><Spinner /><span>Opening spreadsheet…</span></div>}>
        <Show when={model()} fallback={<div class="ss-error ss-fatal" role="alert"><Icon name="file" /><div><strong>Spreadsheet could not be opened</strong><span>{error()}</span></div></div>}>
          {(workbook) => (
            <>
              <div class="ss-toolbar" aria-label="Spreadsheet toolbar">
                <div class="ss-toolbar-group ss-history-tools">
                  <Button icon="restore" disabled={!canEdit() || !workbook().canUndo()} onClick={undo} title="Undo" />
                  <Button icon="refresh" disabled={!canEdit() || !workbook().canRedo()} onClick={redo} title="Redo" />
                </div>
                <span class="ss-toolbar-separator" />
                <div class="ss-toolbar-group ss-cell-tools">
                  <input class="ss-name-box" aria-label="Cell reference" value={selectedAddress()} onKeyDown={(event) => {
                    if (event.key !== "Enter") return;
                    const match = /^([A-Z]+)([1-9][0-9]*)$/i.exec(event.currentTarget.value.trim());
                    if (!match) return;
                    let column = 0;
                    for (const char of match[1]!.toUpperCase()) column = column * 26 + char.charCodeAt(0) - 64;
                    move(Number(match[2]), column);
                  }} onBlur={(event) => { event.currentTarget.value = selectedAddress(); }} />
                  <span class="ss-toolbar-separator" />
                  <span class="ss-formula-mark">ƒx</span>
                  <input class="ss-formula-input" aria-label="Formula bar" value={formulaValue()} disabled={!canEdit()} onInput={(event) => setFormulaValue(event.currentTarget.value)} onKeyDown={(event) => {
                    if (event.key === "Enter") { event.preventDefault(); commitInput(event.currentTarget.value); }
                    if (event.key === "Escape") {
                      const original = model()?.getCellContent(currentSheet(), active().row, active().column) ?? "";
                      setFormulaValue(original);
                      event.currentTarget.value = original;
                      event.currentTarget.blur();
                    }
                  }} onBlur={(event) => {
                    const workbook = model();
                    if (workbook && canEdit() && event.currentTarget.value !== workbook.getCellContent(currentSheet(), active().row, active().column)) commitInput(event.currentTarget.value);
                  }} />
                </div>
                <span class="ss-toolbar-separator ss-style-divider" />
                <div class="ss-toolbar-group ss-format-tools">
                  <span class="ss-format-label">Format</span>
                  <select aria-label="Apply a cell style" disabled={!canEdit()} value="" onChange={(event) => {
                    const name = event.currentTarget.value;
                    if (!name) return;
                    try {
                      workbook().setSelectedCell(active().row, active().column);
                      workbook().onApplyNamedStyle(name);
                      setRevision((n) => n + 1);
                      setDirty(true);
                    } catch (styleError) { setError(errorText(styleError)); }
                    event.currentTarget.value = "";
                  }}>
                    <option value="">Cell style</option>
                    <For each={workbook().getBuiltinNamedStyles()}>{(style) => <option value={style.name}>{style.name}</option>}</For>
                  </select>
                </div>
                <div class="ss-toolbar-spacer" />
                <span class="ss-range-readout">{selectedAddress()}</span>
                <div class="ss-toolbar-actions">
                  <span class="ss-filetype"><span class="ss-filetype-dot" />{extensionOf(props.path).toUpperCase()}</span>
                  <div class={["ss-save-state", { pending: dirty(), busy: saving() }]} aria-live="polite">
                    <span class="ss-save-dot" />{saving() ? "Saving" : dirty() ? "Unsaved" : "Saved"}
                  </div>
                  <Button icon="download" onClick={exportXlsx} title="Export as Excel workbook" />
                  <Button icon="upload" disabled={!canEdit()} onClick={() => document.querySelector<HTMLInputElement>("#ss-import")?.click()} title="Import XLSX or CSV" />
                  <Show when={canEdit()}><Button icon="check" variant="primary" disabled={!dirty() || saving()} onClick={() => void save()}>{saving() ? "Saving…" : "Save"}</Button></Show>
                  <input id="ss-import" class="ss-hidden-input" type="file" accept=".xlsx,.csv" onChange={importFile} />
                </div>
              </div>

              <Show when={error()}><div class="ss-notice" role="alert"><Icon name="info" /><span>{error()}</span><button aria-label="Dismiss" onClick={() => setError("")}>×</button></div></Show>

              <main class="ss-grid-frame">
                <div class="ss-grid-viewport" ref={grid} onScroll={onScroll} onPaste={onGridPaste}>
                  <div class="ss-grid-canvas" style={{ width: `${2 * ROW_HEADER + MAX_COLUMNS * CELL_WIDTH}px`, height: `${(MAX_ROWS + 1) * ROW_HEIGHT}px` }}>
                    <div class="ss-grid-corner" style={{ top: `${scrollOffset().top}px`, left: `${scrollOffset().left}px` }} />
                    <For each={columns()}>{(column) => (
                      <div class={["ss-column-header", { selected: active().column === column }]} style={{ top: `${scrollOffset().top}px`, left: `${ROW_HEADER + (column - 1) * CELL_WIDTH + (scrollOffset().left > 0 ? ROW_HEADER : 0)}px`, width: `${CELL_WIDTH}px` }}>
                        {columnLabel(column)}
                      </div>
                    )}</For>
                    <For each={rows()}>{(row) => (
                      <div class={["ss-row-header", { selected: active().row === row }]} style={{ top: `${(row - 1) * ROW_HEIGHT + ROW_HEIGHT}px`, left: `${scrollOffset().left}px` }}>{row}</div>
                    )}</For>
                    <For each={rows()}>{(row) => (
                      <For each={columns()}>{(column) => {
                        const address = cellAddress(row, column);
                        const isSelected = () => active().row === row && active().column === column;
                        const displayed = () => { revision(); return workbook().getFormattedCellValue(currentSheet(), row, column); };
                        const original = () => { revision(); return workbook().getCellContent(currentSheet(), row, column); };
                        const editValue = () => edit()?.address === address ? edit()!.value : undefined;
                        const appearance = () => { revision(); return cellStyle(workbook(), currentSheet(), row, column); };
                        return <div class="ss-cell-wrap" style={{ top: `${(row - 1) * ROW_HEIGHT + ROW_HEIGHT}px`, left: `${ROW_HEADER + (column - 1) * CELL_WIDTH + (scrollOffset().left > 0 ? ROW_HEADER : 0)}px` }}>
                          <Show when={edit()?.address === address} fallback={
                            <button class={["ss-cell", { selected: isSelected(), calculated: original().startsWith("=") }]} data-cell={address} tabindex={isSelected() ? 0 : -1} aria-label={`${address}${displayed() ? `, ${displayed()}` : ", blank"}`} style={appearance()} onClick={() => activate(row, column)} onDblClick={() => startEdit(row, column)} onKeyDown={(event) => keyCell(event, row, column)}>{displayed()}</button>
                          }>
                            <input class="ss-cell-input" data-cell={address} value={editValue()} onInput={(event) => { setEdit({ address, value: event.currentTarget.value }); setFormulaValue(event.currentTarget.value); }} onBlur={(event) => {
                              const value = event.currentTarget.value;
                              if (edit()?.address === address) commitInput(value);
                            }} onKeyDown={(event) => {
                              if (event.key === "Enter" || event.key === "Tab") {
                                event.preventDefault();
                                const value = event.currentTarget.value;
                                commitInput(value);
                                move(row + (event.key === "Enter" ? 1 : 0), column + (event.key === "Tab" ? (event.shiftKey ? -1 : 1) : 0));
                              } else if (event.key === "Escape") { setEdit(undefined); setFormulaValue(original()); }
                            }} />
                          </Show>
                        </div>;
                      }}</For>
                    )}</For>
                  </div>
                </div>
              </main>

              <footer class="ss-footer">
                <div class="ss-tabs" role="tablist" aria-label="Sheets">
                  <For each={properties()}>{(tab, index) => (
                    <Show when={renaming() && index() === currentSheet()} fallback={
                      <button class={["ss-sheet-tab", { active: index() === currentSheet() }]} role="tab" aria-selected={index() === currentSheet() ? "true" : "false"} onClick={() => selectSheet(index())} onDblClick={() => {
                        if (!canEdit()) return;
                        setRenaming(true);
                        requestAnimationFrame(() => document.querySelector<HTMLInputElement>(".ss-rename-input")?.focus());
                      }} title="Double-click to rename this sheet">
                        <span class="ss-tab-color" style={{ "background-color": workbook().resolveColor(tab.color) || undefined }} />{tab.name}
                      </button>
                    }>
                      <input class="ss-rename-input" value={tab.name} aria-label="Rename sheet" onFocus={(event) => event.currentTarget.select()} onBlur={(event) => renameSheet(event.currentTarget.value)} onKeyDown={(event) => {
                        if (event.key === "Enter") event.currentTarget.blur();
                        if (event.key === "Escape") setRenaming(false);
                      }} />
                    </Show>
                  )}</For>
                  <Show when={canEdit()}><button class="ss-add-sheet" aria-label="Add sheet" title="Add a worksheet" onClick={addSheet}><Icon name="plus" size={15} /></button></Show>
                </div>
                <div class="ss-footer-right"><span class="ss-sheet-count">{properties().length} {properties().length === 1 ? "sheet" : "sheets"}</span><span class="ss-footer-divider" /><span class="ss-status">{status()}</span><Show when={dirty()}><span class="ss-unsaved" /></Show><a class="ss-license" href="/plugins/sheets/ui/THIRD-PARTY-NOTICES.md" target="_blank" rel="noreferrer">Licenses</a><Button icon="download" title="Export current sheet as CSV" onClick={exportCsv}><span class="ss-csv-label">CSV</span></Button></div>
              </footer>
            </>
          )}
        </Show>
      </Show>
    </section>
  );
}
