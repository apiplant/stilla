export type FieldType = "text" | "long_text" | "number" | "date" | "checkbox" | "select" | "person" | "url";

export interface Field {
  id: string;
  name: string;
  type: FieldType;
  required: boolean;
  options: string[];
}

export interface RecordRow {
  id: string;
  created: string;
  updated: string;
  values: Record<string, unknown>;
}

export interface View {
  id: string;
  name: string;
  type: "table" | "kanban" | "calendar" | "form";
  group_by?: string | null;
  date_field?: string | null;
}

export interface Base {
  stilla: "base/1";
  id: string;
  title: string;
  description: string;
  fields: Field[];
  records: RecordRow[];
  views: View[];
}

export const FIELD_TYPES: { id: FieldType; name: string; detail: string }[] = [
  { id: "text", name: "Text", detail: "Short text" },
  { id: "long_text", name: "Long text", detail: "Notes and descriptions" },
  { id: "select", name: "Select", detail: "A single choice" },
  { id: "date", name: "Date", detail: "A calendar date" },
  { id: "number", name: "Number", detail: "A numeric value" },
  { id: "checkbox", name: "Checkbox", detail: "A yes or no value" },
  { id: "person", name: "Person", detail: "A workspace handle or email" },
  { id: "url", name: "URL", detail: "A web address" },
];

export const valueText = (value: unknown): string => {
  if (typeof value === "string") return value;
  if (typeof value === "number") return new Intl.NumberFormat().format(value);
  if (typeof value === "boolean") return value ? "Yes" : "No";
  return "";
};

export const today = () => new Date().toISOString().slice(0, 10);
