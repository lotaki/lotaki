import { Db, type Column, type Row, type Table, type Value } from '@lotaki/studio/plugins/tables/share';
import { chosen, type Cell, type QueryDifference, type RowDifference, type Side } from '@lotaki/studio/plugins/branches/share';
import type { Saved } from '@lotaki/studio/plugins/queries/share';
import { bare, editOn, isFor, isIn, newIn, sameColumn, withEdits, withMore, type SchemaEdit } from '@lotaki/studio/plugins/schema/share';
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
  /** The saved queries: what it started with, and what they are in it now. */
  queries: { start: Saved[]; now: Saved[] };
  /** What you chose, and between what. */
  picks: Record<string, { side: Side; of: string }>;
  agreed?: boolean;
  gone?: 'Merged' | 'Thrown away';
};
/** Everything that was written since you came, on main and in every branch. */
export type Space = { base: Base; main: Written[]; schema: SchemaEdit[]; queries: Saved[]; branches: Kept[] };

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
  const schema = joinedSchema(parent.schema, branch.schema);
  const start = startOf(parent, branch);
  return { ...start, changes: inColumns(space.base, schema, [...start.changes, ...branch.own]), schema };
}
/** Every column a table has and had. */
const everyColumn = ({ tables }: Pick<Base, 'tables'>, schema: SchemaEdit[], table: string) => {
  const { columns, gone } = withEdits(tables.find((t) => t.id === table)!, schema);
  return [...columns, ...gone!];
};
/** The records without what was written in a column that this schema doesn't have. It can have another one with that name. */
const inColumns = (base: Pick<Base, 'tables'>, schema: SchemaEdit[], changes: Written[]) =>
  changes.filter(({ of, table }) => !of || everyColumn(base, schema, table).some((c) => sameColumn(c, of)));
/** The column that something is for, if it came with a change to the schema. The first ones never get another in their place. */
export const columnFor = (base: Pick<Base, 'tables'>, schema: SchemaEdit[], table: string, id: string | null) => {
  const [first, now] = [[], schema].map((edits) => everyColumn(base, edits, table).find((c) => c.id === id));
  return first || !now ? undefined : bare(now);
};
const isAddOf = (e: SchemaEdit, table: string, id: string | null) => e.kind === 'add' && e.table === table && e.field.id === id;
/** The changes of a branch after the ones of its parent. A column both added is there once, the way the branch has it. */
export function joinedSchema(parent: SchemaEdit[], own: SchemaEdit[]) {
  const news = newIn(parent, own);
  return withMore(parent.filter((p) => p.kind !== 'add' || !news.some((e) => isAddOf(e, p.table, p.field.id))), news);
}
/** What a branch started with. */
const startOf = ({ changes, until }: View, { from }: Kept): Seen => ({
  changes: changes.filter((c) => c.lsn <= from),
  until: Math.min(until, from),
});

/** The saved queries of main or a branch. */
export const queriesOf = (space: Space, name: string | null) => branchOf(space, name)?.queries.now ?? space.queries;
export function setQueries(space: Space, name: string | null, now: Saved[]): Space {
  const branch = branchOf(space, name);
  return branch ? withBranch(space, branch.name, { queries: { ...branch.queries, now } }) : { ...space, queries: now };
}

const withBranch = (space: Space, name: string, parts: Partial<Kept>): Space => ({
  ...space,
  branches: space.branches.map((b) => (b.name === name ? { ...b, ...parts } : b)),
});
/** A column you take out again goes with what you wrote in it, unless the other side has the same one. */
export function editBranch(space: Space, name: string, parts: Partial<Kept>): Space {
  const { schema, own, parent } = branchOf(space, name)!;
  const left = parts.schema ?? schema;
  const others = viewOf(space, parent).schema;
  const stays = (e: SchemaEdit, field: Column) => left.some((l) => l.kind === 'add' && l.table === e.table && sameColumn(l.field, field));
  const isOut = (c: Written) => (e: SchemaEdit) =>
    e.kind === 'add' && isAddOf(e, c.table, c.field) && isFor(c, e.field) && !stays(e, e.field) && !isIn(others, e);
  return withBranch(space, name, { ...parts, own: own.filter((c) => !schema.some(isOut(c))) });
}

/** Writes to main or to a branch. The log is one line, so every record gets the next number in it. */
export function write(space: Space, name: string | null, made: Written[]): Space {
  const last = lastOf(space);
  const { schema } = viewOf(space, name);
  const next = made.map((c, i) => {
    const of = c.of ?? columnFor(space.base, schema, c.table, c.field);
    return { ...c, lsn: last + 1 + i, ...(of && { of }) };
  });
  const branch = branchOf(space, name);
  if (branch) return withBranch(space, branch.name, { own: [...branch.own, ...next] });
  return { ...space, main: [...space.main, ...next] };
}

/** What a branch has when it starts. */
const fresh = (space: Space, parent: string | null) => {
  const queries = queriesOf(space, parent);
  return { from: lastOf(space), own: [], picks: {}, queries: { start: queries, now: queries } };
};
export const makeBranch = (space: Space, made: Pick<Kept, 'name' | 'parent' | 'days'>): Space => ({
  ...space,
  branches: [...space.branches, { ...made, by: 'You', schema: [], ...fresh(space, made.parent) }],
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
  // the other side can have another column with the name of one in here, and what's in there says nothing about this one
  const [start, now] = [startOf(parent, branch), parent].map((v) => ({ ...v, changes: inColumns(base, own.schema, v.changes) }));
  const views = [start, own, now];
  return [...new Set(branch.own.map((c) => c.table))].flatMap((id) => {
    const [before, mine, theirs] = views.map(
      (view) => new Map(rowsNow(base, id, view).map((r) => [r.key, r])),
    );
    // the branch it was made from can take a column out that this one wrote in
    const find = (field: string) => names.fieldOf(id, field);
    const written = branch.own.filter((c) => c.table === id);
    const there = withEdits(base.tables.find((t) => t.id === id)!, parent.schema).columns;
    /** It isn't on the other side, and this branch doesn't bring it there. */
    const isLost = (field: string) => !there.some((c) => c.id === field) && !branch.schema.some((e) => isAddOf(e, id, field));
    return [...new Set(written.map((c) => c.key))].flatMap((key): (RowDifference & { row: Row })[] => {
      const changed = written.filter((c) => c.key === key);
      const since = historyOf(base, id, key, parent).filter((c) => c.lsn > branch.from);
      const same = inColumns(base, own.schema, since.map((c) => ({ ...c, table: id, key })));
      const read = (rows: typeof before, field: string) => rows.get(key)![field] ?? null;
      const here = changed.filter((c) => own.changes.includes(c));
      const ours = [...new Set(here.map((c) => c.field!))].filter(
        (field) => read(mine, field) !== read(before, field),
      );
      // what it wrote in a column that was taken back. It's still shown, and never goes to another one with that name
      const past = Object.values(Object.groupBy(changed.filter((c) => !here.includes(c)), (c) => JSON.stringify(c.of)));
      const old = past.flatMap((all): Cell[] => {
        const [{ of, from }, { to }] = [all![0], all!.at(-1)!];
        const field = { ...of!, ...(editOn(own.schema, id, 'seal', of!) && { sealed: true }) };
        return from === to ? [] : [{ field, before: from, mine: to, theirs: null, lost: true }];
      });
      if (!ours.length && !old.length) return [];
      const asks = (field: string) => !find(field).merge && !isLost(field);
      const clash = ours.some(asks) && same.some((c) => asks(c.field!));
      const theirFields = clash ? same.map((c) => c.field!).filter(asks) : [];
      const both = [...new Set([...ours, ...theirFields])].map((name): Cell => {
        const field = find(name);
        const cell = { before: read(before, name), mine: read(mine, name), theirs: read(theirs, name) };
        const joined = field.merge && together(field, cell.before, cell.mine, cell.theirs);
        return { field, ...cell, ...(joined !== undefined && { both: joined }), ...(isLost(name) && { lost: true }) };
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
          cells: [...both, ...old],
          since: since.length,
          clash,
          by: { mine: nameOf(changed.at(-1)!.by), ...(theirLast && { theirs: nameOf(theirLast.by) }) },
        },
      ];
    });
  });
}

/** The same query, whatever you filled in last. */
const isSame = (a?: Saved, b?: Saved) =>
  a === b || (!!a && !!b && a.text === b.text && a.about === b.about && a.writes === b.writes);
/** The saved queries that aren't what they were when the branch started, nor what the other side has now. */
export function queryDifferenceOf(space: Space, { parent, queries: { start, now } }: Kept): Omit<QueryDifference, 'usedBy'>[] {
  const other = queriesOf(space, parent);
  return [...new Set([...start, ...now].map((q) => q.name))].flatMap((name) => {
    const [before, mine, theirs] = [start, now, other].map((all) => all.find((q) => q.name === name));
    if (isSame(before, mine) || isSame(mine, theirs)) return [];
    return [{ id: `query:${name}`, name, before, mine, theirs, clash: !isSame(before, theirs) }];
  });
}
/** What somebody sees when they choose. Once it isn't this any more, they have to look again. */
export const choiceOf = (d: RowDifference | Omit<QueryDifference, 'usedBy'>) => {
  const words = (q?: Saved) => q && [q.text, q.about, q.writes];
  return JSON.stringify('cells' in d ? d.cells.map((c) => [c.field.id, c.mine, c.theirs]) : [words(d.mine), words(d.theirs)]);
};
/** What was chosen for a row or a query, if that still counts. */
export const pickOf = ({ picks }: Pick<Kept, 'picks'>, d: Parameters<typeof choiceOf>[0]): Side | undefined =>
  picks[d.id]?.of === choiceOf(d) ? picks[d.id].side : undefined;

/** The queries of the other side with the ones of a branch in them. */
const joined = (space: Space, branch: Kept): Saved[] =>
  queryDifferenceOf(space, branch)
    .filter((d) => !d.clash || pickOf(branch, d) === 'mine')
    .reduce(
      (all, { name, mine }) => {
        if (!mine) return all.filter((q) => q.name !== name);
        return all.some((q) => q.name === name) ? all.map((q) => (q.name === name ? mine : q)) : [...all, mine];
      },
      queriesOf(space, branch.parent),
    );

/** The records that bring a branch's rows to the other side, or to a newer start of the same branch. */
const replay = (space: Space, branch: Kept, note: string): Written[] => {
  const { schema } = viewOf(space, branch.name);
  return differenceOf(space, branch, String)
    .flatMap((d) => {
      const side = d.clash ? pickOf(branch, d) : 'each';
      if (!side) return [];
      return d.cells
        .filter((c) => !c.lost)
        .map((cell) => {
          const { field, theirs } = cell;
          // every edit keeps the name of whoever made it. What only the other side changed goes back because you say so
          const { by, run } = branch.own.findLast(
            (o) => o.table === d.table && o.key === d.key && o.field === field.id && isFor(o, field),
          ) ?? { by: 'You' };
          const row = { ...d.row, [field.id]: theirs };
          // the other side can get the column with this, so it isn't there to look up yet
          const of = columnFor(space.base, schema, d.table, field.id);
          return { ...change({ table: d.table, row, field: field.id, to: chosen(cell, side), by, run, note }), of };
        });
    })
    .filter((c) => c.from !== c.to);
};

/** Dropping a column that isn't on the other side any more. There's nothing left to do. */
const isGone = ({ tables }: Pick<Base, 'tables'>, schema: SchemaEdit[], edit: SchemaEdit) =>
  edit.kind === 'drop' &&
  !withEdits(tables.find((t) => t.id === edit.table)!, schema).columns.some((c) => c.id === edit.id && isFor(edit, c));

export function merge(space: Space, name: string): Space {
  const branch = branchOf(space, name)!;
  const rows = write(space, branch.parent, replay(space, branch, `merged from ${name}`));
  const merged = setQueries(rows, branch.parent, joined(space, branch));
  const parent = branchOf(merged, branch.parent);
  const there = viewOf(merged, branch.parent).schema;
  // one after the other, because a branch can drop a column it added
  const brings = newIn(there, branch.schema).reduce<SchemaEdit[]>(
    (all, e) => (isGone(space.base, withMore(there, all), e) ? all : [...all, e]),
    [],
  );
  const withSchema = parent
    ? // a yes to what the parent had doesn't count for what comes in now
      withBranch(merged, parent.name, { schema: withMore(parent.schema, brings), agreed: !!parent.agreed && !brings.length })
    : { ...merged, schema: [...merged.schema, ...brings] };
  return withBranch(withSchema, name, { gone: 'Merged' });
}

/** A new start from now, with the branch's changes on top of it. */
export function bringUpToDate(space: Space, name: string): Space {
  const branch = branchOf(space, name)!;
  const started = withBranch(space, name, fresh(space, branch.parent));
  return write(setQueries(started, name, joined(space, branch)), name, replay(space, branch, `in ${name}`));
}

/* ---------- the branches Acme has when you come ---------- */

const PRICING = 47790;
const YEARLY = 47990;
const SHORTER = 47930;
const REFUNDS = 48150;
const SHORT = 'Thanks! Here is what to do next.';
const ENDS: Column = { id: 'ends', name: 'Ends', kind: 'date', width: 140, edit: true };

/** With this branch's prices only the large ones are worth a look. */
const LARGE = {
  about: 'Large invoices with a payment too many',
  text: 'source invoice\n| where status == "paid_twice"\n| where amount > 90\n| sort amount desc',
};
/** It reads a column that only this branch has. */
const ENDING: Saved = {
  name: 'discounts_that_end',
  about: 'Discounts with a last day',
  text: 'source discount\n| where ends is not null\n| sort ends asc',
  writes: false,
  params: {},
};

export type Asks = { id: string; by: number; run?: string; cells?: [string, string, string, Value][] };
/** `refunds` is the approval that has a branch of its own. */
export function firstBranches(base: Base, refunds: Asks, queries: Saved[]): Kept[] {
  const start = (name: string, from: number, by: Kept['by'], rest: Partial<Kept> = {}) => {
    const rows = (table: string) => rowsNow(base, table, { changes: [], until: from });
    const branch: Kept = { name, by, parent: null, from, days: null, own: [], schema: [], queries: { start: queries, now: queries }, picks: {}, ...rest };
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
    queries: { start: queries, now: [...queries.map((q) => (q.name === 'paid_twice' ? { ...q, ...LARGE } : q)), ENDING] },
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

  const theirs = pricing.branch.queries.now;
  const yearly = start('yearly-only', YEARLY, 'Mika', { parent: 'new-pricing', days: 6, queries: { start: theirs, now: theirs } });
  for (const key of ['2', '3']) yearly.set('discount', key, 'state', 'Ended');

  const shorter = start('try-shorter-replies', SHORTER, 0, { days: 1 });
  for (const { key } of shorter.rows('ticket').filter((r) => r.draft).slice(0, 38))
    shorter.set('ticket', key, 'draft', SHORT);

  const december = start('december-refunds', REFUNDS, refunds.by, { approval: refunds.id });
  for (const [table, key, field, to] of refunds.cells!) december.set(table, key, field, to, refunds.run);
  return [pricing, yearly, shorter, december].map((b) => b.branch);
}
