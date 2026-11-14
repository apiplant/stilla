// Mirrors crates/plugins/kanban/src/model.rs.

export interface Column {
  id: string;
  name: string;
  wip?: number | null;
  done?: boolean;
}
export interface Label {
  id: string;
  color: string;
  name?: string | null;
}
export interface Check {
  text: string;
  done: boolean;
}
export interface Link {
  kind: string;
  ref: string;
}
export interface Card {
  id: string;
  column: string;
  rank: string;
  title: string;
  description?: string;
  assignees?: string[];
  labels?: string[];
  priority?: string | null;
  due?: string | null;
  checklist?: Check[];
  links?: Link[];
  comments?: { by?: string | null; at: string; body: string }[];
  history?: { by?: string | null; at: string; what: string }[];
  created?: string;
  updated?: string;
}
export interface Board {
  stilla: string;
  id: string;
  title: string;
  key: string;
  next_number: number;
  columns: Column[];
  labels?: Label[];
  cards: Card[];
  archive?: Card[];
  templates?: { name: string; title?: string; labels?: string[]; priority?: string | null }[];
}

export const PRIORITIES = ["urgent", "high", "medium", "low"] as const;
export const COLORS = ["gray", "red", "orange", "yellow", "green", "teal", "blue", "purple", "pink"] as const;
