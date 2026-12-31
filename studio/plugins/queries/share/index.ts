import type { Column, Row, Table, Value } from '@lotaki/studio/plugins/tables/share';

export * from './dql';
export { didYouMean } from './words';

/** A query you keep. Its name is the one a tool has. */
export type Saved = {
  name: string;
  about: string;
  text: string;
  /** It may change rows. Without this it can only read, whatever it says. */
  writes: boolean;
  /** What you last filled in. */
  params: Record<string, string>;
};
/** With the agents that have it as a tool. */
export type SavedQuery = Saved & { usedBy: string[] };

export type AnswerColumn = {
  id: string;
  name: string;
  /** The one it comes from. Only a count has none. */
  column?: Column;
};
/** What an update does to one row. */
export type QueryChange = { key: string; column: Column; from: Value; to: Value };
export type QueryAnswer = {
  columns: AnswerColumn[];
  /** A total has no key. */
  rows: { key?: string; values: Value[] }[];
  /** The tables, and the rows these ones link to, for what they're called. */
  tables: Table[];
  links: Record<string, Row[]>;
  today: string;
  /** Rows it had to look at, and how many the table has. */
  looked: number;
  total: number;
  /** The index it used. */
  index?: string;
  /** The one that would have helped, and how many rows it'd look at then. */
  wish?: { column: string; rows: number };
  /** Whether it runs again when something changes, or is kept up to date from each change. */
  again: boolean;
  hint?: string;
  /** For an update: what each row would get. */
  changes: QueryChange[];
};
