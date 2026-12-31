import type { Panel } from '@lotaki/studio';
import type { Change, Column, Moment, Row, Table, Value } from './share';

export type * from './share/model';

/** One row: how it got the way it is, and who can read it. */
export type Story = {
  /** Every record in the log about it, the oldest first. */
  history: Change[];
  /** The row as it is now, also when you look at an earlier day. */
  row: Row;
  /** The agents that can read it, with the columns they can't see. */
  readers: { name: string; not: string[] }[];
  /** The runs that read it. */
  runs: { id: string; agent: string }[];
};
export type TablesService = {
  /** Every table, without its rows. */
  list: () => Promise<Table[]>;
  /** A table with its rows and the ones they link to or are linked from, now or at the end of a day. */
  read: (table: string, day?: string) => Promise<Moment>;
  story: (table: string, key: string) => Promise<Story>;
  /** Changes one cell. `from` is what you saw in it, so nobody's edit goes missing. */
  write: (edit: { table: string; key: string; field: string; from: Value; to: Value }) => Promise<void>;
  /** Takes back the last thing you did to a row. */
  undo: (table: string, key: string) => Promise<void>;
  /** You're looking at a table and want to see it change. Gives back what stops that. */
  watch: (table: string) => () => void;
};
export type CellProps = {
  column: Column;
  value: Exclude<Value, null>;
  /** The value the way Studio writes it. */
  words: string;
};

declare module '@lotaki/studio' {
  interface Services {
    tables: TablesService;
  }
  interface Points {
    /** A part of what you read when you press the kind of a table, such as Rows. */
    'tables/panel': Panel<{ table: Table }>;
    /** How a kind of value looks. The id is the kind, and a kind without one is shown as text. */
    'tables/cell': Panel<CellProps>;
  }
}
