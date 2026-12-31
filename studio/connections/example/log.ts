import { rowAfter, type Column, type Row, type Value } from '@lotaki/studio/plugins/tables/share';
import type { SchemaEdit } from '@lotaki/studio/plugins/schema/share';
import { BY_RUN, dayAgo, firstHistory, lsnOf, NOW, TODAY, type Base, type Entry } from './rows';

/* The rows are what the log says they are: the first ones, and every change that was written since. */

/** A record from after you came. One that adds a row has the row with it, and one in a column that came in a branch has that. */
export type Written = Entry & { table: string; key: string; row?: Row; of?: Column };
/** What you read with: the changes on top of the first rows, and up to where those count. */
export type View = { changes: Written[]; until: number; schema: SchemaEdit[] };
export type Seen = Pick<View, 'changes' | 'until'>;

const tableIn = (base: Base, table: string) => base.tables.find((t) => t.id === table)!;
/** The first rows of a table as they were at a place in the log. */
const rowsAt = (base: Base, table: string, until: number): Row[] =>
  base.rows(table).flatMap((row) => {
    const history = firstHistory(tableIn(base, table), row);
    const count = history.filter((c) => c.lsn <= until).length;
    return count ? [rowAfter(row, history, count)] : [];
  });

/** The rows with these changes. A branch reads its parent as it was at `until`, and then what changed. */
export function rowsNow(base: Base, table: string, { changes, until }: Seen): Row[] {
  const first = until < NOW ? rowsAt(base, table, until) : base.rows(table);
  const mine = changes.filter((c) => c.table === table);
  if (!mine.length) return first;
  const now = new Map(first.map((r) => [r.key, r]));
  const added: string[] = [];
  for (const { key, row, field, to } of mine) {
    if (row) added.unshift(key);
    now.set(key, row ?? ({ ...now.get(key), [field!]: to } as Row));
  }
  // the newest on top, and the others where they were
  return [...added, ...first.map((r) => r.key)].map((key) => now.get(key)!);
}
/** The last thing in the log on a day. */
export const endOf = (day: string) => lsnOf(day) + 189;
/** What you'd have read at the end of a day. */
export const seenOn = ({ changes, until }: Seen, day: string): Seen => ({
  changes: changes.filter((c) => c.day <= day),
  until: Math.min(until, endOf(day)),
});
/** Studio never deletes a row, so main has as many as there were and the ones that came since. */
export const countNow = (base: Base, table: string, seen: Seen) =>
  seen.until < NOW
    ? rowsNow(base, table, seen).length
    : base.count(table) + seen.changes.filter((c) => c.table === table && c.row).length;

export const historyOf = (base: Base, table: string, key: string, { changes, until }: Seen): Entry[] => [
  ...base
    .rows(table)
    .filter((r) => r.key === key)
    .flatMap((r) => firstHistory(tableIn(base, table), r).filter((c) => c.lsn <= until)),
  ...changes.filter((c) => c.table === table && c.key === key),
];

const daysBack = (lsn: number) => Math.max(0, Math.ceil((lsnOf(TODAY) - lsn) / 190));
export const dayAt = (lsn: number) => dayAgo(daysBack(lsn));
/** The day and the time of a place in the log, in words. The example writes as much in every hour. */
export function whenWas(lsn: number) {
  if (lsn > NOW) return 'just now';
  const days = daysBack(lsn);
  const minutes = Math.round((lsn - lsnOf(dayAgo(days))) * 3) + 8 * 60;
  const time = [minutes / 60, minutes % 60].map((n) => String(Math.floor(n)).padStart(2, '0')).join(':');
  return `${['today', 'yesterday'][days] ?? `${days} days ago`} at ${time}`;
}

/* ---------- writing. The next number in the log is given when a record goes in ---------- */

type Edit = { table: string; row: Row; field: string; to: Value; by: Entry['by']; run?: string; note?: string };
export const change = ({ table, row, field, to, ...rest }: Edit): Written => ({
  lsn: 0,
  day: TODAY,
  table,
  key: row.key,
  field,
  from: row[field] ?? null,
  to,
  ...rest,
});
export const insert = (table: string, row: Row, by: string): Written => ({
  lsn: 0,
  day: TODAY,
  table,
  key: row.key,
  row,
  by,
  field: null,
  from: null,
  to: null,
});

/** What takes back everything a run wrote. A cell somebody changed since then stays as it is. */
export function takeBack(base: Base, run: string, seen: Seen): Written[] {
  const touched = [
    ...Object.keys(BY_RUN).filter((place) => BY_RUN[place] === run),
    ...seen.changes.filter((c) => c.run === run).map((c) => `${c.table} ${c.key}`),
  ];
  return [...new Set(touched)].flatMap((place) => {
    const [table, key] = place.split(' ');
    const row = rowsNow(base, table, seen).find((r) => r.key === key)!;
    return historyOf(base, table, key, seen)
      .filter((c) => c.run === run && c.field && row[c.field] === c.to)
      .map((c) =>
        change({ table, row, field: c.field!, to: c.from, by: 'You', note: `undoing ${run}` }),
      );
  });
}
