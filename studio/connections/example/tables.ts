import { Refused, type Services } from '@lotaki/studio';
import { Db, fits, type Change, type Moment, type NewChange, type Row, type Table } from '@lotaki/studio/plugins/tables/share';
import { columnsOf, isSealed } from '@lotaki/studio/plugins/agents/share';
import { kitFor } from './agent-data';
import { feed } from './feed';
import type { Host } from './index';
import { change, countNow, endOf, historyOf, seenOn, type Written } from './log';
import { TODAY, type Entry } from './rows';
import { rowOfName } from './run-data';
import { differenceOf } from './space';
import { inUse, nameOf, type Place } from './world';

/** The rows without what's sealed or dropped in them, because that never leaves the server. */
export function withoutSealed(tables: Table[], id: string, rows: Row[]): Row[] {
  const { columns, gone = [] } = tables.find((t) => t.id === id)!;
  const hidden = [...columns.filter((c) => c.sealed), ...gone].map((c) => c.id);
  if (!hidden.length) return rows;
  return rows.map(
    (r) => Object.fromEntries(Object.entries(r).filter(([c]) => !hidden.includes(c))) as Row,
  );
}

/** A table with everything that links to it and everything it links to, which is what a screen needs to draw it. */
function read(place: Place, id: string, day?: string): Moment {
  const { world, view, branch } = place;
  const seen = day ? seenOn(view, day) : view;
  const tables = place
    .tables()
    .map((t) => (day ? { ...t, count: countNow(world.space.base, t.id, seen) } : t));
  const table = place.table(id, tables);
  const about = [
    id,
    ...table.columns.flatMap((c) => c.to ?? []),
    ...tables.filter((t) => t.columns.some((c) => c.to === id)).map((t) => t.id),
  ];
  const differences = branch && !day ? differenceOf(world.space, branch, String) : [];
  return {
    tables,
    rows: Object.fromEntries([...new Set(about)].map((t) => [t, withoutSealed(tables, t, place.rows(t, seen))])),
    lsn: day ? endOf(day) : place.lsn,
    today: TODAY,
    log: view.changes
      .filter((c) => about.includes(c.table))
      .map((c): NewChange => ({ ...entry(place, c.table, c), table: c.table, key: c.key, ...(c.row && { row: withoutSealed(tables, c.table, [c.row])[0] }) })),
    differs: Object.fromEntries(
      differences.flatMap((d) =>
        d.cells
          .filter((c) => c.mine !== c.before && !c.field.sealed && !c.lost)
          .map((c) => [`${d.id} ${c.field.id}`, c.before]),
      ),
    ),
  };
}
/** Dropping a personal column doesn't open up what was in it. */
const isPersonal = ({ columns, gone = [] }: Table, field: string | null) =>
  [...columns, ...gone].some((c) => c.id === field && c.sealed);

const entry = (
  place: Place,
  table: string,
  { lsn, day, by, run, note, field, from, to }: Entry | Written,
): Change => ({
  lsn,
  day,
  by: nameOf(place.world, by),
  who: by === 'You' ? 'you' : typeof by === 'number' ? 'agent' : 'other',
  ...(run && { run }),
  ...(note && { note }),
  field,
  ...(isPersonal(place.table(table), field)
    ? { from: null, to: null }
    : { from, to }),
});

export const tables = (host: Host): Services['tables'] => {
  const rowOf = (place: Place, table: string, key: string) => {
    place.table(table);
    const row = place.rows(table).find((r) => r.key === key);
    if (!row) throw new Refused(`There's no ${table} ${key} in ${host.tenant}.`);
    return row;
  };
  const past = (place: Place, table: string, key: string) =>
    historyOf(place.world.space.base, table, key, place.view);
  return {
    list: async () => host.place.tables(),
    read: async (table, day) => read(host.place, table, day),
    async story(table, key) {
      const { place, world } = host;
      const tables = place.tables();
      const [row] = withoutSealed(tables, table, [rowOf(place, table, key)]);
      const kit = kitFor(tables);
      return {
        row,
        history: past(place, table, key).map((c) => entry(place, table, c)),
        readers: inUse(world)
          .filter((a) => a.reads.includes(table))
          .map((a) => ({
            name: a.name,
            not: columnsOf(place.table(table))
              .filter((c) => isSealed(kit, a, table, c.id))
              .map((c) => c.id),
          })),
        runs: world.runs
          .filter((r) => r.read.some((name) => rowOfName(name).join(' ') === `${table} ${key}`))
          .map((r) => ({ id: r.id, agent: nameOf(world, r.agent) })),
      };
    },
    async write({ table, key, field, from, to }) {
      const { place } = host;
      place.unlocked();
      const row = rowOf(place, table, key);
      const column = place.table(table).columns.find((c) => c.id === field);
      if (!column?.edit) throw new Refused(`You can't change ${field} of ${table} here.`);
      const now = row[field] ?? null;
      if (now !== from && !column.merge) {
        const words = new Db(read(place, table)).shown(table, column, now) || 'empty';
        throw new Refused(
          `Somebody made ${column.name} of ${key} ${words} while you were typing, so yours wasn't saved.`,
        );
      }
      if (!fits(column, to, (other, key) => place.rows(other).some((r) => r.key === key)))
        throw new Refused(`${column.name} can't be ${to}.`);
      place.write([change({ table, row, field, to, by: 'You' })]);
      host.changed();
    },
    async undo(table, key) {
      const { place } = host;
      const row = rowOf(place, table, key);
      const last = past(place, table, key).at(-1)!;
      if (last.by !== 'You')
        throw new Refused("Somebody changed it after you, so there's nothing of yours to undo.");
      place.write([
        change({ table, row, field: last.field!, to: last.from, by: 'You', note: 'undo' }),
      ]);
      host.changed();
    },
    watch: (table) => feed(host.place, table, host.changed),
  };
};
