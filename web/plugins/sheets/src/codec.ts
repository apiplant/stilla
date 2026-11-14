import initIronCalc, { Model } from "@ironcalc/wasm-xlsx";

let ready: Promise<void> | undefined;

export function init(): Promise<void> {
  ready ??= initIronCalc().then(() => undefined);
  return ready;
}

export const extensionOf = (path: string) => path.split("/").at(-1)?.split(".").at(-1)?.toLowerCase() ?? "";

export function newWorkbook(name: string): Model {
  return new Model(name, "en", "UTC", "en");
}

export function encodeWorkbook(model: Model): string {
  const bytes = model.toBytes();
  let binary = "";
  const step = 0x8000;
  for (let offset = 0; offset < bytes.length; offset += step) {
    binary += String.fromCharCode(...bytes.subarray(offset, Math.min(offset + step, bytes.length)));
  }
  return JSON.stringify({ stilla: "ssheet/1", workbook: btoa(binary) });
}

export function decodeWorkbook(source: string, fallbackName: string): Model {
  const envelope = JSON.parse(source) as { stilla?: unknown; workbook?: unknown };
  if (envelope.stilla !== "ssheet/1") throw new Error("This .ssheet file uses an unsupported format version.");
  if (envelope.workbook === null || envelope.workbook === undefined) return newWorkbook(fallbackName);
  if (typeof envelope.workbook !== "string") throw new Error("This spreadsheet file is damaged.");
  const binary = atob(envelope.workbook);
  const bytes = new Uint8Array(binary.length);
  for (let offset = 0; offset < binary.length; offset += 1) bytes[offset] = binary.charCodeAt(offset);
  return Model.fromBytes(bytes, "en");
}

export function parseDelimited(source: string, delimiter?: string): string[][] {
  const text = source.replace(/^\uFEFF/, "");
  const sep = delimiter ?? (text.split("\n", 1)[0]?.includes("\t") ? "\t" : ",");
  const rows: string[][] = [];
  let row: string[] = [];
  let field = "";
  let quoted = false;

  for (let i = 0; i < text.length; i += 1) {
    const ch = text[i]!;
    if (quoted) {
      if (ch === '"' && text[i + 1] === '"') {
        field += '"';
        i += 1;
      } else if (ch === '"') quoted = false;
      else field += ch;
    } else if (ch === '"' && field.length === 0) quoted = true;
    else if (ch === sep) {
      row.push(field);
      field = "";
    } else if (ch === "\n" || ch === "\r") {
      if (ch === "\r" && text[i + 1] === "\n") i += 1;
      row.push(field);
      rows.push(row);
      row = [];
      field = "";
    } else field += ch;
  }
  if (field.length > 0 || row.length > 0 || text.endsWith(sep)) {
    row.push(field);
    rows.push(row);
  }
  return rows;
}

export function toDelimited(rows: string[][], delimiter = ","): string {
  return rows.map((row) => row.map((value) => {
    if (value.includes('"') || value.includes("\n") || value.includes("\r") || value.includes(delimiter)) {
      return `"${value.replaceAll('"', '""')}"`;
    }
    return value;
  }).join(delimiter)).join("\r\n");
}

export function columnLabel(index: number): string {
  return index > 0 ? columnLabel(Math.floor((index - 1) / 26)) + String.fromCharCode(65 + ((index - 1) % 26)) : "";
}

export function cellAddress(row: number, column: number): string {
  return `${columnLabel(column)}${row}`;
}

export function downloadBytes(bytes: Uint8Array, filename: string, type: string): void {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  const url = URL.createObjectURL(new Blob([copy.buffer], { type }));
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  link.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}
