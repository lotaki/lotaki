/** What a table is made of, and how to read one. It runs in plain Node too, so there are no components here. */
import { num } from '@lotaki/studio';

export type Value = string | number | null;
/** Each row has its key, and a value for every column that isn't sealed. */
export type Row = { key: string } & Record<string, Value>;

/** One link in the schema. Many rows of `from` can point to the same row of `to`. */
export type Relation = { id: string; from: string; field: string; to: string };
/** How two edits of the same value become one. */
export type Merge = 'value' | 'count' | 'set' | 'text';
export type Column = {
  id: string;
  name: string;
  /**
   * Text, choice, money, date, link, set or count. `rows` is how many rows of another table link here. A
   * plugin can bring a kind of its own with a cell to draw it, and until then it's shown as text.
   */
  kind: string;
  /** In the grid, in pixels. */
  width: number;
  /** What it can be, each with its colour. */
  choices?: Record<string, string>;
  /** The table a link goes to. */
  to?: string;
  /** That table's grid starts with how many rows link to each of its own. */
  counted?: boolean;
  /** What an empty one says, such as "Unknown sender". */
  none?: string;
  /** The link that's counted, for `rows`. */
  of?: Relation;
  /** Edits of it never clash. This says how they become one value. */
  merge?: Merge;
  /** You can change it here. */
  edit?: boolean;
  /** The grid starts without it. */
  hidden?: boolean;
  /** Personal, so you can't see what's in it. The server leaves the values out. */
  sealed?: boolean;
  /** People outside the company can write it. */
  outside?: boolean;
};
/**
 * What a table is made for. A merging table is what's often called a CRDT table: two edits never clash.
 * An edge table links two others, and a shared one is the same for every tenant.
 */
export type TableKind = 'rows' | 'merge' | 'events' | 'edge' | 'shared';
export type Table = {
  id: string;
  name: string;
  /** What one row is called. */
  one: string;
  kind: TableKind;
  /** The columns the key is made of, when there's more than one. */
  keys?: string[];
  /** The column that names a row. */
  title?: string;
  /** That name is long, so a link to a row says "Ticket 1042". */
  long?: boolean;
  /** The first one is the key. */
  columns: Column[];
  /** Columns that were dropped. The history of a row can still have one. */
  gone?: Column[];
  /** How many rows it has. */
  count: number;
  /** The branch you're in wrote to it. */
  changed?: boolean;
  /** Nobody can write to it, because the branch waits for an answer. */
  locked?: boolean;
};

/** One record in the log that's about one row. `field` is null when the row was made. */
export type Change = {
  lsn: number;
  day: string;
  by: string;
  /** Whether that's you, an agent, or a person or service. */
  who: 'you' | 'agent' | 'other';
  run?: string;
  /** What came with it, such as who approved it. */
  note?: string;
  field: string | null;
  from: Value;
  to: Value;
};
/** A change to one of the tables you're looking at. One that adds a row has the row with it. */
export type NewChange = Change & { table: string; key: string; row?: Row };

/** Some tables at one moment. */
export type Moment = {
  /** Every table there is, whether its rows are here or not. */
  tables: Table[];
  rows: Record<string, Row[]>;
  /** How far the log is. */
  lsn: number;
  today: string;
  /** What was written since you came. */
  log: NewChange[];
  /** The cells the branch you're in changed, as "ticket 1042 status", with what they were before. */
  differs: Record<string, Value>;
};

const DAY = 86_400_000;
/** Dates are kept as 2026-12-29, so they sort by themselves. */
export const dayBefore = (day: string, days: number) =>
  new Date(Date.parse(day) - days * DAY).toISOString().slice(0, 10);
export const daysBetween = (day: string, later: string) =>
  Math.round((Date.parse(later) - Date.parse(day)) / DAY);

/** The row as it was after the first `count` records about it. */
export const rowAfter = (row: Row, history: Pick<Change, 'field' | 'from'>[], count: number): Row =>
  history.slice(count).reduceRight<Row>((r, c) => ({ ...r, [c.field!]: c.from }) as Row, row);

/** Whether you count with it. */
export const isNumber = ({ kind }: Pick<Column, 'kind'>) => ['money', 'count', 'rows'].includes(kind);
/** The kind of field you type a value in. */
export const inputOf = (column: Column) =>
  isNumber(column) ? 'number' : column.kind === 'date' ? 'date' : 'text';
const DAY_TYPED = /^\d{4}-\d\d-\d\d$/;
/** What you typed, as a value of this column, or what's wrong with it. */
export function typedAs({ kind }: Pick<Column, 'kind'>, typed: string): { value: Value } | { wrong: string } {
  const words = typed.trim();
  if (!words) return { value: null };
  if (kind === 'money')
    return /^\$? ?(\d{1,9}|\d{1,3}(,\d{3}){1,2})(\.\d{1,2})?$/.test(words)
      ? { value: Number(words.replace(/[$, ]/g, '')) }
      : { wrong: 'Type an amount, such as 120 or 99.50.' };
  if (kind === 'set')
    return { value: [...new Set(words.split(',').map((w) => w.trim()))].filter(Boolean).join(', ') || null };
  return { value: words };
}
/** Whether a column can have this value. `there` says whether the row a link goes to exists. */
export function fits({ kind, choices, to }: Column, value: Value, there: (table: string, key: string) => boolean) {
  if (value === null) return true;
  if (choices) return Object.hasOwn(choices, value);
  if (to) return there(to, String(value));
  if (kind === 'money') return typeof value === 'number' && value >= 0;
  return kind !== 'date' || (DAY_TYPED.test(String(value)) && !Number.isNaN(Date.parse(String(value))));
}

/** The way choices are written in the schema, so "Paid twice" is "paid_twice". */
export const inSchema = (choice: string) => choice.toLowerCase().replace(/ /g, '_');

/** Reads one moment of the data. Screens that need a name, a link or a value in words ask here. */
export class Db {
  readonly links: Relation[];
  private byId: Map<string, Table>;
  private byKey = new Map<string, Map<string, Row>>();

  readonly now: Moment;
  constructor(now: Moment) {
    this.now = now;
    this.byId = new Map(now.tables.map((t) => [t.id, t]));
    this.links = now.tables.flatMap(({ id: from, columns }) =>
      columns.flatMap(({ id: field, to }) => (to ? [{ id: `${from}.${field}`, from, field, to }] : [])),
    );
  }

  /** For a screen that has the tables, and only some rows or none. It's enough to write values down. */
  static of = (now: Pick<Moment, 'tables' | 'today'> & Partial<Moment>) =>
    new Db({ rows: {}, lsn: 0, log: [], differs: {}, ...now });

  tableOf = (table: string) => this.byId.get(table)!;
  rowsOf = (table: string): Row[] => this.now.rows[table] ?? [];
  rowOf(table: string, key: Value) {
    if (!this.byKey.has(table))
      this.byKey.set(table, new Map(this.rowsOf(table).map((r) => [r.key, r])));
    return this.byKey.get(table)!.get(String(key));
  }
  linksTo = (table: string) => this.links.filter((r) => r.to === table);

  /** The columns of a table. The key comes first. */
  fieldsOf = (table: string) => this.tableOf(table).columns;
  /** What the grid can show: the columns, and how many rows link here from each other table. */
  gridFields(table: string): Column[] {
    const counts = this.linksTo(table)
      .map((of): Column => {
        const { counted } = this.fieldsOf(of.from).find((f) => f.id === of.field)!;
        return { id: of.id, name: this.tableOf(of.from).name, kind: 'rows', width: 132, of, hidden: !counted };
      })
      .toSorted((a, b) => Number(a.hidden) - Number(b.hidden));
    // the numbers come before the columns that say less
    return this.fieldsOf(table).toSpliced(3, 0, ...counts);
  }
  /** A column by its name, also one that was dropped since. */
  fieldOf = (table: string, id: string): Column =>
    this.gridFields(table).find((f) => f.id === id) ??
    this.tableOf(table).gone?.find((f) => f.id === id) ?? { id, name: id, kind: 'text', width: 150 };

  /** How many rows link to each row of `table`, by the relation and then by the key. */
  countLinks(table: string) {
    const counts: Record<string, Map<string, number>> = {};
    for (const { id, from, field } of this.linksTo(table)) {
      const many = (counts[id] = new Map<string, number>());
      for (const row of this.rowsOf(from)) {
        const to = String(row[field]);
        many.set(to, (many.get(to) ?? 0) + 1);
      }
    }
    return counts;
  }

  dayBack = (days: number) => dayBefore(this.now.today, days);
  /** The year is only there when it isn't this one. */
  dayName = (day: string) =>
    new Date(day).toLocaleDateString('en-GB', {
      day: 'numeric',
      month: 'long',
      timeZone: 'UTC',
      ...(day.slice(0, 4) !== this.now.today.slice(0, 4) && { year: 'numeric' }),
    });

  /** A key made of two columns is written with a comma, such as 4, 87. */
  keyName = (table: string, key: string) =>
    this.tableOf(table).keys ? key.replace('-', ', ') : key;
  /** What a row is called. */
  titleOf(table: string, row: Row) {
    const { title, one } = this.tableOf(table);
    // you can leave the name of a row empty
    return String((title && row[title]) || `${one} ${this.keyName(table, row.key)}`);
  }
  /** What a link to a row says. */
  linkName(table: string, key: Value) {
    const { title, long, one } = this.tableOf(table);
    const row = title && !long && this.rowOf(table, key);
    if (row) return this.titleOf(table, row);
    return /^\d/.test(String(key)) ? `${one} ${key}` : String(key);
  }
  /** Every row of a table by what it's called, to pick one of. */
  toPick = (table: string) =>
    this.rowsOf(table)
      .map((r) => {
        const name = this.titleOf(table, r);
        return { value: r.key, name, note: name === r.key ? undefined : r.key };
      })
      .toSorted((a, b) => a.name.localeCompare(b.name, 'en', { numeric: true }));
  /** A value in words. An empty one has none. */
  shown(table: string, field: Column, value: Value | undefined): string {
    if (field.sealed) return 'Sealed';
    if (value === null || value === undefined || value === '') return field.none ?? '';
    if (field.kind === 'money')
      return Number(value).toLocaleString('en-US', { style: 'currency', currency: 'USD' });
    if (field.kind === 'date') return this.dayName(String(value));
    if (field.kind === 'count' || field.kind === 'rows') return num(Number(value));
    if (field.id === 'key') return this.keyName(table, String(value));
    return field.to ? this.linkName(field.to, value) : String(value);
  }
}
