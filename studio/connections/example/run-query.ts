import {
  nameIn,
  WORD_OPS,
  type AnswerColumn,
  type Literal,
  type Parsed,
  type QueryAnswer,
  type Step,
  type Test,
} from '@lotaki/studio/plugins/queries/share';
import { columnsIn, isIndexed } from '@lotaki/studio/plugins/schema/share';
import {
  inSchema,
  isNumber,
  type Column,
  type Row,
  type Table,
  type Value,
} from '@lotaki/studio/plugins/tables/share';

/* Runs the queries that the example can read, the plain way: it looks at every row. */

type Params = Record<string, string>;

const valueOf = (l: Literal, params: Params, column?: Column) => {
  const raw = l.kind === 'param' ? params[l.name] : l.value;
  return column && isNumber(column) ? Number(raw) : String(raw);
};
/** What a query sees in a cell: a choice the way the schema writes it, and the rest as it is. */
const cell = ({ id, choices }: Column, row: Row) => {
  const value = row[id] ?? null;
  return choices && value !== null ? inSchema(String(value)) : value;
};
/** How two values are ordered. Text with numbers in it goes by the numbers. */
const order = (a: Value, b: Value) =>
  typeof a === 'number' && typeof b === 'number'
    ? a - b
    : String(a).localeCompare(String(b), 'en', { numeric: true });

/** The items in order of some columns, the first one first. */
function sorted<T>(items: T[], by: { id: string; desc: boolean }[], read: (item: T, id: string) => Value) {
  return items.toSorted((a, b) => {
    for (const { id, desc } of by) {
      const [x, y] = [read(a, id), read(b, id)];
      if (x === y) continue;
      // an empty one always comes last
      if (x === null || y === null) return x === null ? 1 : -1;
      return desc ? order(y, x) : order(x, y);
    }
    return 0;
  });
}

const same = (a: string | number, b: string | number) => String(a) === String(b);
const words = (test: (value: string, to: string) => boolean) => (value: string | number, [to]: (string | number)[]) =>
  test(String(value).toLowerCase(), String(to).toLowerCase());
const COMPARE: Record<string, (value: string | number, to: (string | number)[]) => boolean> = {
  '==': (value, [to]) => same(value, to),
  '!=': (value, [to]) => !same(value, to),
  '<': (value, [to]) => order(value, to) < 0,
  '<=': (value, [to]) => order(value, to) <= 0,
  '>': (value, [to]) => order(value, to) > 0,
  '>=': (value, [to]) => order(value, to) >= 0,
  in: (value, to) => to.some((t) => same(value, t)),
  not_in: (value, to) => !to.some((t) => same(value, t)),
  icontains: words((value, to) => value.includes(to)),
  istarts_with: words((value, to) => value.startsWith(to)),
  iends_with: words((value, to) => value.endsWith(to)),
};
/** Null is "can't tell", which never lets a row in, and not even with a not in front. */
function check(test: Test, row: Row, params: Params): boolean | null {
  switch (test.kind) {
    case 'empty':
      return (cell(test.field, row) === null) !== test.not;
    case 'not': {
      const inside = check(test.test, row, params);
      return inside === null ? null : !inside;
    }
    case 'both': {
      const all = test.tests.map((t) => check(t, row, params));
      return all.includes(false) ? false : all.includes(null) ? null : true;
    }
    case 'either': {
      const all = test.tests.map((t) => check(t, row, params));
      return all.includes(true) ? true : all.includes(null) ? null : false;
    }
    default: {
      const value = cell(test.field, row);
      if (value === null) return null;
      return COMPARE[test.op](value, test.values.map((v) => valueOf(v, params, test.field)));
    }
  }
}
/** The comparisons that all have to be true and that an index can answer. */
const lookups = (steps: Step[]) =>
  steps
    .flatMap((s) => (s.kind === 'where' ? (s.test.kind === 'both' ? s.test.tests : [s.test]) : []))
    .flatMap((t) => (t.kind === 'compare' && !['!=', 'not_in', ...WORD_OPS].includes(t.op) ? [t] : []));

const TOTALS: Record<string, (numbers: number[]) => number> = {
  sum: (all) => all.reduce((a, b) => a + b, 0),
  avg: (all) => TOTALS.sum(all) / all.length,
  min: (all) => Math.min(...all),
  max: (all) => Math.max(...all),
};

/** `rowsOf` gives the rows you may see, without what's sealed in them. */
export function runQuery(
  { table, steps, set }: Parsed,
  params: Params,
  tables: Table[],
  rowsOf: (table: string) => Row[],
): Omit<QueryAnswer, 'today' | 'tables'> {
  const source = tables.find((t) => t.id === table)!;
  const all = rowsOf(table);
  const passes = (t: Test) => (r: Row) => check(t, r, params) === true;
  const helps = lookups(steps).map((t) => ({
    test: t,
    column: nameIn(t.field),
    rows: all.filter(passes(t)).length,
  }));
  const best = (indexed: boolean) =>
    helps
      .filter((h) => isIndexed(source, h.test.field) === indexed)
      .toSorted((a, b) => a.rows - b.rows)
      .map(({ column, rows }) => ({ column, rows }))[0];
  const used = best(true);
  const wish = best(false);
  const looked = used?.rows ?? all.length;

  let rows = all;
  let columns: AnswerColumn[] = columnsIn(source).map((column) => ({
    id: column.id,
    name: column.name,
    column,
  }));
  let totals: { values: Value[] }[] | undefined;
  let groups: Column[] = [];
  for (const step of steps) {
    switch (step.kind) {
      case 'where':
        rows = rows.filter(passes(step.test));
        break;
      case 'match': {
        const words = String(valueOf(step.words, params)).toLowerCase().split(/\s+/);
        const text = (r: Row) => String(r[step.field.id] ?? '').toLowerCase();
        rows = rows.filter((r) => words.every((w) => text(r).includes(w)));
        break;
      }
      case 'groupBy':
        groups = step.fields;
        break;
      case 'aggregate': {
        const by = Map.groupBy(rows, (r) => JSON.stringify(groups.map((f) => r[f.id] ?? null)));
        // without groups there's one total, also when no row is left
        if (!groups.length && !by.size) by.set('', []);
        totals = [...by.values()].map((some) => ({
          values: [
            ...groups.map((f) => some[0][f.id] ?? null),
            ...step.totals.map(({ fn, field }) => {
              const there = field ? some.filter((r) => (r[field.id] ?? null) !== null) : some;
              if (fn === 'count') return there.length;
              return there.length ? TOTALS[fn](there.map((r) => Number(r[field!.id]))) : null;
            }),
          ],
        }));
        columns = [
          ...groups.map((column) => ({ id: nameIn(column), name: column.name, column })),
          ...step.totals.map(({ fn, field, name }) => ({
            id: name,
            name,
            ...(fn !== 'count' && { column: field }),
          })),
        ];
        break;
      }
      case 'sort':
        if (totals)
          totals = sorted(totals, step.by, (r, id) => r.values[columns.findIndex((c) => c.id === id)]);
        else rows = sorted(rows, step.by, (r, id) => r[id] ?? null);
        break;
      default:
        rows = rows.slice(0, step.count);
        totals = totals?.slice(0, step.count);
    }
  }

  const answer = totals ?? rows.map((r) => ({ key: r.key, values: columns.map((c) => r[c.id] ?? null) }));
  // a choice nothing has is most often a typing mistake
  const nothing = helps.find(
    ({ test: { field, op, values }, rows }) => !rows && field.choices && op === '==' && values[0].kind === 'value',
  );
  const inUse = (column: Column) => [...new Set(all.map((r) => cell(column, r)).filter((v) => v !== null))];
  return {
    columns,
    rows: answer,
    links: Object.fromEntries(
      columns.flatMap(({ column }, i) => {
        if (!column?.to) return [];
        const linked = new Set(answer.map((r) => r.values[i]));
        return [[column.to, rowsOf(column.to).filter((r) => linked.has(r.key))]];
      }),
    ),
    looked,
    total: all.length,
    ...(used && { index: used.column }),
    ...(wish && Math.max(1, wish.rows) < looked / 2 && { wish }),
    again: steps.some((s) => s.kind === 'match'),
    ...(!rows.length &&
      nothing && {
        hint: `No ${table} has ${nothing.column} "${valueOf(nothing.test.values[0], params)}". Values in use: ${inUse(nothing.test.field).join(', ')}.`,
      }),
    changes: rows.flatMap((row) =>
      (set ?? []).flatMap(({ field: column, to }) => {
        const raw = to.kind === 'value' && to.value === 'null' ? null : valueOf(to, params, column);
        const value = column.choices
          ? (Object.keys(column.choices).find((c) => inSchema(c) === raw) ?? null)
          : raw;
        const from = row[column.id] ?? null;
        return value === from ? [] : [{ key: row.key, column, from, to: value }];
      }),
    ),
  };
}
