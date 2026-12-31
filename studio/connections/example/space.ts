import { Db, type Column, type Row, type Table, type Value } from '@lotaki/studio/plugins/tables/share';
import type { Cell, RowDifference, Side } from '@lotaki/studio/plugins/branches/share';
import { sameEdit, withEdits, type SchemaEdit } from '@lotaki/studio/plugins/schema/share';
import { change, dayAt, historyOf, rowsNow, type Seen, type View, type Written } from './log';
import { NOW, TODAY, type Base, type Entry } from './rows';

/*
 * A branch is a copy of a tenant that costs almost nothing: it's the place in the log it started from, and
 * what was written in it since. It reads its own rows first and then its parent's. In here main is null.
 */

export type Kept = {
  name: string;
  /** A person, or the number of an agent. */
  by: string | number;
  parent: string | null;
  from: number;
  days: number | null;
  /** The approval it waits for. It goes when that's answered. */
  approval?: string;
  own: Written[];
  schema: SchemaEdit[];
  picks: Record<string, Side>;
  agreed?: boolean;
  gone?: 'Merged' | 'Thrown away';
};
/** Everything that was written since you came, on main and in every branch. */
export type Space = { base: Base; main: Written[]; schema: SchemaEdit[]; branches: Kept[] };

export const lastOf = ({ main, branches }: Space) =>
  Math.max(
    NOW,
    main.at(-1)?.lsn ?? 0,
    ...branches.map((b) => Math.max(b.from, b.own.at(-1)?.lsn ?? 0)),
  );
export const branchOf = (space: Space, name: string | null) =>
  space.branches.find((b) => b.name === name);

export function viewOf(space: Space, name: string | null): View {
  const branch = branchOf(space, name);
  if (!branch) return { changes: space.main, until: NOW, schema: space.schema };
  const parent = viewOf(space, branch.parent);
  return {
    ...startOf(parent, branch),
    changes: [...startOf(parent, branch).changes, ...branch.own],
    schema: [...parent.schema, ...branch.schema],
  };
}
/** What a branch started with. */
const startOf = ({ changes, until }: View, { from }: Kept): Seen => ({
  changes: changes.filter((c) => c.lsn <= from),
  until: Math.min(until, from),
});

const withBranch = (space: Space, name: string, parts: Partial<Kept>): Space => ({
  ...space,
  branches: space.branches.map((b) => (b.name === name ? { ...b, ...parts } : b)),
});
/** A column you take out again goes with what you wrote in it. */
export function editBranch(space: Space, name: string, parts: Partial<Kept>): Space {
  const { schema, own } = branchOf(space, name)!;
  const isAdd = (edits: SchemaEdit[], table: string, id: string | null) =>
    edits.some((e) => e.kind === 'add' && e.table === table && e.field.id === id);
  const left = parts.schema ?? schema;
  return withBranch(space, name, {
    ...parts,
    own: own.filter((c) => !isAdd(schema, c.table, c.field) || isAdd(left, c.table, c.field)),
  });
}

/** Writes to main or to a branch. The log is one line, so every record gets the next number in it. */
export function write(space: Space, name: string | null, made: Written[]): Space {
  const last = lastOf(space);
  const next = made.map((c, i) => ({ ...c, lsn: last + 1 + i }));
  const branch = branchOf(space, name);
  if (branch) return withBranch(space, branch.name, { own: [...branch.own, ...next] });
  return { ...space, main: [...space.main, ...next] };
}

export const makeBranch = (space: Space, made: Pick<Kept, 'name' | 'parent' | 'days'>): Space => ({
  ...space,
  branches: [
    ...space.branches,
    { ...made, by: 'You', from: lastOf(space), own: [], schema: [], picks: {} },
  ],
});

/* ---------- the difference ---------- */

/** What tables, columns and rows are called. Without rows, links are only the key they hold. */
export const namesOf = (tables: Table[], rows: Record<string, Row[]> = {}) =>
  new Db({ tables, rows, lsn: 0, today: TODAY, log: [], differs: {} });

const wordsIn = (value: Value) => (value ? String(value).split(', ') : []);
/** Where two texts differ: from, up to, and what's there now. */
function changeIn(before: string, after: string) {
  let start = 0;
  while (start < before.length && before[start] === after[start]) start++;
  let end = 0;
  while (
    end < Math.min(before.length, after.length) - start &&
    before.at(-1 - end) === after.at(-1 - end)
  )
    end++;
  return { start, end: before.length - end, text: after.slice(start, after.length - end) };
}
/**
 * Two edits of one value become one, the way the column says. The newest is the one in the branch. You
 * can't change a counter by hand, so none of them gets here.
 */
export function together({ merge }: Column, before: Value, mine: Value, theirs: Value): Value {
  if (theirs === before) return mine;
  if (merge === 'set') {
    const [was, now, other] = [before, mine, theirs].map(wordsIn);
    const kept = other.filter((w) => now.includes(w) || !was.includes(w));
    return [...new Set([...kept, ...now.filter((w) => !was.includes(w))])].join(', ');
  }
  if (merge === 'text') {
    const was = String(before ?? '');
    const edits = [mine, theirs].map((v) => changeIn(was, String(v ?? '')));
    const [last, first] = edits.toSorted((a, b) => b.start - a.start);
    if (first.end <= last.start)
      return (
        was.slice(0, first.start) +
        first.text +
        was.slice(first.end, last.start) +
        last.text +
        was.slice(last.end)
      );
  }
  return mine;
}

/** What's different in a branch, by row, with what happened to those rows on the other side. */
export function differenceOf(
  space: Space,
  branch: Kept,
  nameOf: (by: Entry['by']) => string,
): (RowDifference & { row: Row })[] {
  const { base } = space;
  const parent = viewOf(space, branch.parent);
  const own = viewOf(space, branch.name);
  const names = namesOf(base.tables.map((t) => withEdits({ ...t, count: 0 }, own.schema)));
  const views = [startOf(parent, branch), own, parent];
  return [...new Set(branch.own.map((c) => c.table))].flatMap((id) => {
    const [before, mine, theirs] = views.map(
      (view) => new Map(rowsNow(base, id, view).map((r) => [r.key, r])),
    );
    // the branch it was made from can take a column out that this one wrote in
    const find = (field: string) => names.fieldOf(id, field);
    const written = branch.own.filter((c) => c.table === id);
    return [...new Set(written.map((c) => c.key))].flatMap((key): (RowDifference & { row: Row })[] => {
      const changed = written.filter((c) => c.key === key);
      const since = historyOf(base, id, key, parent).filter((c) => c.lsn > branch.from);
      const read = (rows: typeof before, field: string) => rows.get(key)![field] ?? null;
      const ours = [...new Set(changed.map((c) => c.field!))].filter(
        (field) => read(mine, field) !== read(before, field),
      );
      if (!ours.length) return [];
      const asks = (field: string) => !find(field).merge;
      const clash = ours.some(asks) && since.some((c) => asks(c.field!));
      const theirFields = clash ? since.map((c) => c.field!).filter(asks) : [];
      const cells = [...new Set([...ours, ...theirFields])].map((name): Cell => {
        const field = find(name);
        const cell = { before: read(before, name), mine: read(mine, name), theirs: read(theirs, name) };
        const both = field.merge && together(field, cell.before, cell.mine, cell.theirs);
        return { field, ...cell, ...(both !== undefined && { both }) };
      });
      const theirLast = since.at(-1);
      return [
        {
          id: `${id} ${key}`,
          table: id,
          key,
          row: mine.get(key)!,
          title: names.titleOf(id, mine.get(key)!),
          name: names.keyName(id, key),
          cells,
          since: since.length,
          clash,
          by: { mine: nameOf(changed.at(-1)!.by), ...(theirLast && { theirs: nameOf(theirLast.by) }) },
        },
      ];
    });
  });
}

/** The records that bring a branch's rows to the other side, or to a newer start of the same branch. */
const replay = (space: Space, branch: Kept, note: string): Written[] =>
  differenceOf(space, branch, String)
    .filter((d) => !d.clash || branch.picks[d.id] === 'mine')
    .flatMap((d) =>
      d.cells
        .filter((c) => c.mine !== c.before)
        .map(({ field, mine, theirs, both = mine }) => {
          // every edit keeps the name of whoever made it
          const { by, run } = branch.own.findLast(
            (o) => o.table === d.table && o.key === d.key && o.field === field.id,
          )!;
          const row = { ...d.row, [field.id]: theirs };
          return change({ table: d.table, row, field: field.id, to: both, by, run, note });
        }),
    )
    .filter((c) => c.from !== c.to);

export function merge(space: Space, name: string): Space {
  const branch = branchOf(space, name)!;
  const merged = write(space, branch.parent, replay(space, branch, `merged from ${name}`));
  const edits = (old: SchemaEdit[]) => [
    ...old,
    ...branch.schema.filter((e) => !old.some((o) => sameEdit(o, e))),
  ];
  const parent = branchOf(merged, branch.parent);
  const withSchema = parent
    ? withBranch(merged, parent.name, { schema: edits(parent.schema) })
    : { ...merged, schema: edits(merged.schema) };
  return withBranch(withSchema, name, { gone: 'Merged' });
}

/** A new start from now, with the branch's changes on top of it. */
export function bringUpToDate(space: Space, name: string): Space {
  const again = replay(space, branchOf(space, name)!, `in ${name}`);
  return write(withBranch(space, name, { from: lastOf(space), own: [], picks: {} }), name, again);
}

/* ---------- the branches Acme has when you come ---------- */

const PRICING = 47790;
const YEARLY = 47990;
const SHORTER = 47930;
const REFUNDS = 48150;
const SHORT = 'Thanks! Here is what to do next.';
const ENDS: Column = { id: 'ends', name: 'Ends', kind: 'date', width: 140, edit: true };

export type Asks = { id: string; by: number; run?: string; cells?: [string, string, string, Value][] };
/** `refunds` is the approval that has a branch of its own. */
export function firstBranches(base: Base, refunds: Asks): Kept[] {
  const start = (name: string, from: number, by: Kept['by'], rest: Partial<Kept> = {}) => {
    const rows = (table: string) => rowsNow(base, table, { changes: [], until: from });
    const branch: Kept = { name, by, parent: null, from, days: null, own: [], schema: [], picks: {}, ...rest };
    const set = (table: string, key: string, field: string, to: Value, run?: string) => {
      const row = rows(table).find((r) => r.key === key)!;
      branch.own.push({
        ...change({ table, row, field, to, by, run, note: `in ${name}` }),
        day: dayAt(from),
        lsn: from + 3 + branch.own.length * 4,
      });
    };
    return { branch, rows, set };
  };
  const pricing = start('new-pricing', PRICING, 'Jo', {
    days: 5,
    schema: [{ table: 'discount', kind: 'add', field: ENDS }],
  });
  const invoices = pricing.rows('invoice');
  for (let n = 2271; n > 2263; n--) {
    const { key, amount } = invoices.find((r) => r.key === `INV-${n}`)!;
    pricing.set('invoice', key, 'amount', Math.round(Number(amount) * 0.9));
  }
  for (const key of ['1', '3', '4']) pricing.set('discount', key, 'ends', '2026-12-31');
  pricing.set('customer', '13', 'plan', 'Business');
  pricing.set('customer', '17', 'plan', 'Business');
  pricing.set('customer', '29', 'plan', 'Team');

  const yearly = start('yearly-only', YEARLY, 'Mika', { parent: 'new-pricing', days: 6 });
  for (const key of ['2', '3']) yearly.set('discount', key, 'state', 'Ended');

  const shorter = start('try-shorter-replies', SHORTER, 0, { days: 1 });
  for (const { key } of shorter.rows('ticket').filter((r) => r.draft).slice(0, 38))
    shorter.set('ticket', key, 'draft', SHORT);

  const december = start('december-refunds', REFUNDS, refunds.by, { approval: refunds.id });
  for (const [table, key, field, to] of refunds.cells!) december.set(table, key, field, to, refunds.run);
  return [pricing, yearly, shorter, december].map((b) => b.branch);
}
