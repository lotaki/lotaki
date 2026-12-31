import { inSchema, isNumber, type Column, type Db, type Row, type Value } from './share';

/*
 * What you filter a table by. It means the same as a `where` step in DQL, so a comparison with an empty
 * cell is never true: "Topic isn't billing" leaves out the rows without a topic.
 */

/**
 * `path` is a column, the column of a row it links to (customer>plan), or how many rows of another table
 * link to it (ticket.customer). A condition without a value doesn't count yet.
 */
export type Rule = { id: number; path: string; op: string; values: string[] };
/** Conditions that all have to be true, or any of them. */
export type Group = {
  id: number;
  any: boolean;
  rules: (Rule | Group)[];
  /** The choices you ticked in each column. Only the whole filter has them, and they always count. */
  picks?: Record<string, string[]>;
};
export const isGroup = (r: Rule | Group): r is Group => 'rules' in r;
export const EVERYTHING: Group = { id: 0, any: false, rules: [] };

/** The filter as one group, with a condition for each column you ticked choices in. Those have an ID below 0. */
export function joined({ picks = {}, ...group }: Group): Group {
  const ticked = Object.entries(picks)
    .filter(([, values]) => values.length)
    .map(([path, values], i): Rule => ({ id: -1 - i, path, op: 'in', values }));
  if (!ticked.length) return group;
  return { id: 0, any: false, rules: [...ticked, ...(group.any ? [group] : group.rules)] };
}
export const lastId = (r: Rule | Group): number =>
  Math.max(r.id, ...(isGroup(r) ? r.rules.map(lastId) : []));
/** The filter without one part of what `joined` gives. */
export function without(filter: Group, r: Rule | Group): Group {
  if (!isGroup(r) && r.id < 0) return { ...filter, picks: { ...filter.picks, [r.path]: [] } };
  return { ...filter, rules: r.id ? filter.rules.filter((o) => o.id !== r.id) : [] };
}
/** These can be true more than once: it isn't this, and it isn't that. */
const ADDS = ['not', 'out', 'has'];
/** The filter with one more condition that has to be true, in place of the same one with another value. */
export function withRule(filter: Group, rule: Omit<Rule, 'id'>): Group {
  const { picks, ...group } = filter;
  const id = lastId(filter) + 1;
  const rules = group.any && group.rules.length ? [{ ...group, id }] : group.rules;
  const others = rules.filter(
    (r) =>
      isGroup(r) ||
      r.path !== rule.path ||
      r.op !== rule.op ||
      (ADDS.includes(r.op) && r.values.join() !== rule.values.join()),
  );
  return { id: 0, any: false, picks, rules: [...others, { ...rule, id: id + 1 }] };
}

type Op = {
  name: string;
  /** What goes next to it. `list` can be more than one, and `none` is nothing. */
  takes: 'one' | 'two' | 'list' | 'days' | 'none';
  test: (value: Value, values: string[], db: Db) => boolean;
  dql: (path: string, values: string[], db: Db) => string;
};
const same = (value: Value, [v]: string[]) => String(value) === v;
const words = (value: Value) => String(value).toLowerCase();
const compare =
  (test: (difference: number) => boolean) =>
  (value: Value, [v]: string[]) =>
    // dates are written as 2026-12-29, so their order is that of the words
    test(typeof value === 'number' ? value - Number(v) : String(value).localeCompare(v));
const written = (sign: string) => (path: string, [v]: string[]) => `${path} ${sign} ${v}`;

const EMPTY: Record<string, Op> = {
  empty: { name: 'is empty', takes: 'none', test: () => false, dql: (p) => `${p} is null` },
  filled: { name: "isn't empty", takes: 'none', test: () => true, dql: (p) => `${p} is not null` },
};
const IS: Record<string, Op> = {
  is: { name: 'is', takes: 'one', test: same, dql: written('==') },
  not: { name: "isn't", takes: 'one', test: (v, w) => !same(v, w), dql: written('!=') },
};
const BETWEEN: Record<string, Op> = {
  between: {
    name: 'is between',
    takes: 'two',
    test: (value, [low, high]) =>
      compare((d) => d >= 0)(value, [low]) && compare((d) => d <= 0)(value, [high]),
    dql: (path, [low, high]) => `(${path} >= ${low} and ${path} <= ${high})`,
  },
};
const list = (values: string[]) => (values.length > 1 ? `(${values.join(', ')})` : values[0]);
const NUMBER: Record<string, Op> = {
  over: { name: 'is over', takes: 'one', test: compare((d) => d > 0), dql: written('>') },
  least: { name: 'is at least', takes: 'one', test: compare((d) => d >= 0), dql: written('>=') },
  under: { name: 'is under', takes: 'one', test: compare((d) => d < 0), dql: written('<') },
  most: { name: 'is at most', takes: 'one', test: compare((d) => d <= 0), dql: written('<=') },
  ...IS,
  ...BETWEEN,
};
const OPS: Record<string, Record<string, Op>> = {
  text: {
    has: {
      name: 'contains',
      takes: 'one',
      test: (value, [v]) => words(value).includes(v.toLowerCase()),
      dql: written('icontains'),
    },
    ...IS,
    starts: {
      name: 'starts with',
      takes: 'one',
      test: (value, [v]) => words(value).startsWith(v.toLowerCase()),
      dql: written('istarts_with'),
    },
    ends: {
      name: 'ends with',
      takes: 'one',
      test: (value, [v]) => words(value).endsWith(v.toLowerCase()),
      dql: written('iends_with'),
    },
    ...EMPTY,
  },
  choice: {
    in: {
      name: 'is any of',
      takes: 'list',
      test: (value, values) => values.includes(String(value)),
      dql: (path, values) => `${path} ${values.length > 1 ? 'in' : '=='} ${list(values)}`,
    },
    out: {
      name: 'is none of',
      takes: 'list',
      test: (value, values) => !values.includes(String(value)),
      dql: (path, values) => `${path} ${values.length > 1 ? 'not_in' : '!='} ${list(values)}`,
    },
    ...EMPTY,
  },
  money: NUMBER,
  count: NUMBER,
  rows: NUMBER,
  date: {
    last: {
      name: 'is in the last',
      takes: 'days',
      test: (value, [days], db) => String(value) > db.dayBack(Number(days)),
      dql: (path, [days], db) => `${path} > "${db.dayBack(Number(days))}"`,
    },
    after: { ...NUMBER.over, name: 'is after' },
    before: { ...NUMBER.under, name: 'is before' },
    ...IS,
    ...BETWEEN,
  },
  link: { ...IS, ...EMPTY },
  set: {
    has: {
      name: 'has',
      takes: 'one',
      test: (value, [v]) => String(value).split(', ').includes(v),
      // an expression in DTL, which is what backticks are for
      dql: (path, [v]) => `\`${v} in ${path}\``,
    },
    ...EMPTY,
  },
};

export type FilterField = { path: string; name: string; field: Column; table: string };
/** What you can filter a table by, in the groups you pick from. */
export function filterFields(db: Db, table: string): [group: string, fields: FilterField[]][] {
  const own = (t: string) =>
    db.fieldsOf(t).filter((f) => !f.sealed && !(f.id === 'key' && db.tableOf(t).keys));
  const { name } = db.tableOf(table);
  const groups: [string, FilterField[]][] = [
    [name, own(table).map((field) => ({ path: field.id, name: field.name, field, table }))],
  ];
  for (const { id, name, to } of db.fieldsOf(table))
    if (to)
      groups.push([
        `The ${name.toLowerCase()} it links to`,
        own(to)
          .filter((f) => f.id !== 'key' && !f.to)
          .map((field) => ({ path: `${id}>${field.id}`, name: `${name}'s ${field.name.toLowerCase()}`, field, table: to })),
      ]);
  const counts = db.gridFields(table).filter((f) => f.of);
  if (counts.length)
    groups.push([
      `Rows that link to it`,
      counts.map((field) => ({
        path: field.id,
        name: `Number of ${field.name.toLowerCase()}`,
        field,
        table,
      })),
    ]);
  return groups;
}
export const fieldAt = (db: Db, table: string, path: string) =>
  filterFields(db, table)
    .flatMap(([, fields]) => fields)
    .find((f) => f.path === path)!;
export const opsOf = (db: Db, table: string, path: string) =>
  OPS[fieldAt(db, table, path).field.kind] ?? OPS.text;

/** The conditions that make sense for one cell, like "Status is Paid" and "Amount is over $500". */
export function rulesFor(db: Db, table: string, column: string, value: Value): Omit<Rule, 'id'>[] {
  if (column === 'key' || !fieldAt(db, table, column)) return [];
  const ops = opsOf(db, table, column);
  const make = (names: string[], v: string[]) =>
    names.filter((op) => op in ops).map((op) => ({ path: column, op, values: v }));
  if (value === null || value === '') return make(['empty', 'filled'], []);
  if ('in' in ops) return make(['in', 'out'], [String(value)]);
  const { kind } = fieldAt(db, table, column).field;
  if (kind === 'set') return String(value).split(', ').flatMap((v) => make(['has'], [v]));
  if (kind === 'date') return make(['is', 'after', 'before'], [String(value)]);
  return make('over' in ops ? ['is', 'over', 'under'] : ['is', 'not'], [String(value)]);
}

/** A condition to start from. */
export function newRule(db: Db, table: string, id: number, path = db.fieldsOf(table)[1].id): Rule {
  const op = Object.keys(opsOf(db, table, path))[0];
  return { id, path, op, values: op === 'last' ? ['7'] : [] };
}
const isWhole = (db: Db, table: string, { path, op, values }: Rule) => {
  const { takes } = opsOf(db, table, path)[op];
  return takes === 'none' || (values.filter(Boolean).length >= (takes === 'two' ? 2 : 1));
};
/** Without the conditions that aren't finished, and the groups with nothing in them. */
export function whole(db: Db, table: string, group: Group): Group {
  const rules = group.rules.flatMap((r): (Rule | Group)[] => {
    if (!isGroup(r)) return isWhole(db, table, r) ? [r] : [];
    const inside = whole(db, table, r);
    return inside.rules.length ? [inside] : [];
  });
  return { ...group, rules };
}
export const countRules = (group: Group): number =>
  group.rules.reduce((sum, r) => sum + (isGroup(r) ? countRules(r) : 1), 0);

/** What says whether a row matches. `linked` finds the row a link goes to. */
export function matcher(db: Db, table: string, group: Group) {
  const read = (row: Row, path: string) => {
    const [link, field] = path.split('>');
    const value = field ? db.rowOf(db.fieldOf(table, link).to!, row[link])?.[field] : row[path];
    return value ?? null;
  };
  const make = (g: Group): ((row: Row) => boolean) => {
    const tests = g.rules.map((r) => {
      if (isGroup(r)) return make(r);
      const { test } = opsOf(db, table, r.path)[r.op];
      return (row: Row) => {
        const value = read(row, r.path);
        return value === null ? r.op === 'empty' : test(value, r.values, db);
      };
    });
    // with nothing to match, every row does
    return g.any && tests.length
      ? (row) => tests.some((t) => t(row))
      : (row) => tests.every((t) => t(row));
  };
  return make(whole(db, table, group));
}

/* ---------- in words, and as a query ---------- */

export function describe(db: Db, table: string, { path, op, values }: Rule): string {
  const { name, field, table: of } = fieldAt(db, table, path);
  const { name: does, takes } = opsOf(db, table, path)[op];
  const said = values.map((v) => (field.kind === 'date' && takes !== 'days' ? db.dayName(v) : field.to || field.kind === 'money' ? db.shown(of, field, v) : v));
  const rest = { none: '', one: said[0], two: said.join(' and '), list: said.join(' or '), days: `${said[0]} days` }[takes];
  const verb = { in: 'is', out: "isn't" }[op] ?? does;
  return `${name} ${verb} ${rest}`.trim();
}

const literal = (column: Column, value: string) => {
  const { kind, id } = column;
  if (isNumber(column)) return value;
  if ((kind === 'link' || id === 'key') && /^\d+$/.test(value)) return value;
  return JSON.stringify(kind === 'choice' ? inSchema(value) : value);
};
/** DQL has no agreed way yet to filter on a linked row's column or on how many rows link here. */
const inWords = (db: Db, table: string, { path }: Rule) => path.includes('>') || db.linksTo(table).some((l) => l.id === path);

/** The filter as a DQL query, and what it leaves out because there are no agreed words for it yet. */
export function asDql(db: Db, table: string, filter: Group, sort?: { id: string; desc: boolean }) {
  const left: string[] = [];
  const where = (g: Group): string[] => {
    const terms = g.rules.map((r): string => {
      if (isGroup(r)) {
        const inside = where(r);
        return inside.length > 1 ? `(${inside.join(r.any ? ' or ' : ' and ')})` : (inside[0] ?? '');
      }
      if (inWords(db, table, r)) {
        left.push(fieldAt(db, table, r.path).name);
        return '';
      }
      const { field } = fieldAt(db, table, r.path);
      const { dql, takes } = opsOf(db, table, r.path)[r.op];
      const values = takes === 'days' ? r.values : r.values.map((v) => literal(field, v));
      return dql(r.path === 'key' ? 'id' : r.path, values, db);
    });
    // without one of its parts, "any of these" would leave out rows that match
    return g.any && terms.includes('') ? [] : terms.filter(Boolean);
  };
  const terms = where(whole(db, table, filter));
  const lines = [`source ${table}`];
  if (terms.length) lines.push(`| where ${terms.join(`\n    ${filter.any ? 'or' : 'and'} `)}`);
  if (sort) lines.push(`| sort ${sort.id === 'key' ? 'id' : sort.id}${sort.desc ? ' desc' : ''}`);
  return { text: lines.join('\n'), left: [...new Set(left)] };
}
