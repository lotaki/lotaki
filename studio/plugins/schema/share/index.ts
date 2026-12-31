import type { Column, Relation, Table } from '@lotaki/studio/plugins/tables/share';

/*
 * What a change to the schema is made of, and what Studio says about it. The syntax is the one in the
 * docs, which call it a sketch.
 */

/** One change to the schema. You try it in a branch, and it goes along when you merge that. */
export type SchemaEdit = { table: string } & (
  | { kind: 'add'; field: Column }
  | { kind: 'drop'; id: string; of?: Column }
  | { kind: 'seal'; id: string; of?: Column }
  | { kind: 'unique'; id: string; of?: Column }
  | { kind: 'limit'; id: string }
);
/*
 * `of` is the column a change was made for, when that one was added in a branch. The branch can take it back, and then
 * another one can get its name, that has nothing to do with this change. The server fills it in.
 */
export type PlanStep = {
  edit: SchemaEdit;
  title: string;
  /** What happens to the rows and to what uses them. */
  effect: string;
  /** `loses` waits for your yes, and `stuck` can't go in like this. */
  tone: 'fine' | 'loses' | 'stuck';
};

/** Limits you can put on a table. A branch can only hide more than its parent, so there's nothing to open. */
export const LIMITS: Record<string, { name: string; about: string; code: (table: Table) => string }> = {
  factor: {
    name: 'Ask for a second factor',
    about: 'You have to have confirmed it in the last 15 minutes',
    code: () => 'require login.second_factor within 15 minutes',
  },
  purpose: {
    name: 'Ask what it is for',
    about: 'Only a task that says it is for support may read it',
    code: () => 'require purpose == "support"',
  },
  quota: {
    name: 'At most 200 a day',
    about: 'So nobody walks off with the whole list',
    code: ({ name }) => `limit   200 ${name.toLowerCase()} per person per day`,
  },
};

export const editsOf = <K extends SchemaEdit['kind']>(edits: SchemaEdit[], table: string, kind: K) =>
  edits.filter((e): e is Extract<SchemaEdit, { kind: K }> => e.table === table && e.kind === kind);
export const hasEdit = (
  edits: SchemaEdit[],
  table: string,
  kind: Exclude<SchemaEdit['kind'], 'add'>,
  id: string,
) => edits.some((e) => e.table === table && e.kind === kind && e.id === id);
export const sameEdit = (a: SchemaEdit, b: SchemaEdit) => JSON.stringify(a) === JSON.stringify(b);
/** A column without what a change can do to it later, so you can still tell which one it is. */
export const bare = ({ sealed: _, ...column }: Column): Column => column;
/** Whether it's the same column. One of them can be personal by now, or in a branch where nothing can change. */
export const sameColumn = (a: Column, b: Column) => {
  const [one, other] = [a, b].map((c) => JSON.stringify({ ...bare(c), edit: undefined }));
  return one === other;
};
/** Whether something that was made for a column with this name was made for this one. */
export const isFor = ({ of }: { of?: Column }, column: Column) => !of || sameColumn(of, column);
/** The one of these changes that's on a column. */
export const editOn = (edits: SchemaEdit[], table: string, kind: 'drop' | 'seal' | 'unique', column: Column) =>
  editsOf(edits, table, kind).find((e) => e.id === column.id && isFor(e, column));
/** The changes without the ones to a column. A limit is on the whole table. */
export const withoutColumn = (edits: SchemaEdit[], table: string, column: Column) =>
  edits.filter((e) => {
    if (e.table !== table || e.kind === 'limit') return true;
    return e.kind === 'add' ? !sameColumn(e.field, column) : e.id !== column.id || !isFor(e, column);
  });
/**
 * The changes of a branch without one of them. What it did to a column it added goes along, unless `theirs`, the
 * other side, has that very column too. One that only has the same name is somebody else's.
 */
export const takenBack = (edits: SchemaEdit[], edit: SchemaEdit, theirs: Pick<Table, 'id' | 'columns'>[]) =>
  edit.kind === 'add' && !theirs.some((t) => t.id === edit.table && t.columns.some((c) => sameColumn(c, edit.field)))
    ? withoutColumn(edits, edit.table, edit.field)
    : edits.filter((e) => !sameEdit(e, edit));

/** Changes with newer ones after them. Adding a column again is a no to an older change that dropped it. */
export const withMore = (edits: SchemaEdit[], more: SchemaEdit[]) => [
  ...edits.filter((e) => e.kind !== 'drop' || !more.some((m) => m.kind === 'add' && m.table === e.table && m.field.id === e.id && isFor(e, m.field))),
  ...more,
];
/** Whether a schema has a change. One to a column that's dropped as well doesn't count. */
export function isIn(edits: SchemaEdit[], edit: SchemaEdit) {
  if (!edits.some((e) => sameEdit(e, edit))) return false;
  if (edit.kind === 'limit' || edit.kind === 'drop') return true;
  const [id, of] = edit.kind === 'add' ? [edit.field.id, edit.field] : [edit.id, edit.of];
  return !editsOf(edits, edit.table, 'drop').some((e) => e.id === id && (!of || isFor(e, of)));
}
/** The changes that a schema doesn't have yet. One that drops a column goes along with the one that adds it, whatever was dropped before. */
export function newIn(there: SchemaEdit[], edits: SchemaEdit[]) {
  const news = edits.filter((e) => !isIn(there, e));
  return edits.filter((e) => news.includes(e) || !withMore([e], news).includes(e));
}

/**
 * A table with some changes to the schema. What was dropped is kept in `gone`, for the history of its rows. The new
 * columns come first, because one can come back after a change to it was made.
 */
export function withEdits<T extends Omit<Table, 'count'>>(table: T, edits: SchemaEdit[]): T {
  let { columns, gone = [] } = table;
  columns = [...columns, ...editsOf(edits, table.id, 'add').map((e) => e.field)];
  for (const e of edits) {
    if (e.table !== table.id) continue;
    const isIt = (c: Column) => e.kind !== 'add' && e.kind !== 'limit' && c.id === e.id && isFor(e, c);
    if (e.kind === 'seal') columns = columns.map((c) => (isIt(c) ? { ...c, sealed: true } : c));
    if (e.kind === 'drop') {
      gone = [...gone, ...columns.filter(isIt)];
      columns = columns.filter((c) => !isIt(c));
    }
  }
  return { ...table, columns, gone };
}

/** Why a new column can't have this name, if it can't. With the name of a dropped one it would get what's still in there. */
export const whyTaken = ({ columns, gone = [] }: Pick<Table, 'columns' | 'gone'>, id: string) =>
  id === 'id' || [...columns, ...gone].some((c) => c.id === id)
    ? `${id} is taken already, by a column that's here or one that was dropped.`
    : '';

/** Columns with an index: the key, the links, the choices and the date. */
export const isIndexed = ({ keys }: Pick<Table, 'keys'>, { id, kind }: Column) =>
  id === 'key' || kind === 'link' || kind === 'choice' || (kind === 'date' && !keys);
/** The columns that are part of the key. */
export const isKey = ({ keys }: Pick<Table, 'keys'>, id: string) => keys?.includes(id) ?? id === 'key';
/** What the schema calls a column: the key of a table is its id, unless it's made of several columns. */
export const columnsIn = ({ keys, columns }: Pick<Table, 'keys' | 'columns'>) =>
  columns.filter((c) => c.id !== 'key' || !keys);

/** Who may do one thing with a table. Without a rule nobody may. */
export type Rule = { verb: string; who: string; code: string };
export type SchemaAgent = { name: string; lines: { word: string; value: string }[]; reads: string[] };
export type SchemaView = {
  /** With every change to the schema that's in the branch you're in. */
  tables: Table[];
  today: string;
  /** Everything that's different from the schema in your code, and the part this branch did. */
  edits: SchemaEdit[];
  own: SchemaEdit[];
  /** In a branch: the tables where it came from, to show the difference. main is ''. */
  was?: { branch: string; tables: Table[] };
  plan: PlanStep[];
  /** You said yes to the change that loses data. */
  agreed: boolean;
  /** This branch waits for an answer, so nothing in it can change. */
  locked: boolean;
  /** Who may do what, by table. */
  rules: Record<string, Rule[]>;
  /** The version of each agent that's in use. */
  agents: SchemaAgent[];
  /** The agents that need a column, as "table.column". */
  users: Record<string, string[]>;
};

/* ---------- in your code ---------- */

const pascal = (name: string) =>
  name.replace(/(^|_)(\w)/g, (_, __, letter: string) => letter.toUpperCase());
const TYPES: Record<string, (column: Column) => string> = {
  choice: ({ id }) => pascal(id),
  money: () => 'Decimal',
  date: () => 'Date',
  link: ({ to }) => `Link<${pascal(to!)}>`,
  set: () => 'Set<String>',
  count: () => 'i64',
};
const typeOf = (table: Table, column: Column) =>
  column.id === 'key' ? `Id<${pascal(table.id)}>` : (TYPES[column.kind]?.(column) ?? 'String');

export type CodeLine = { text: string; id?: string; mark?: '+' | '-' };
/** The table the way you write it in Rust. A line knows its column, so pointing at one shows the other. */
export function asRust(table: Table): CodeLine[] {
  const lines: CodeLine[] = [{ text: '#[derive(Table)]' }, { text: `struct ${pascal(table.id)} {` }];
  for (const column of columnsIn(table)) {
    const { id, merge, sealed } = column;
    const add = (text: string) => lines.push({ text: `    ${text}`, id });
    if (isKey(table, id)) add('#[key]');
    if (merge) add(merge === 'count' ? '#[merge(count)]' : '#[merge]');
    if (sealed) add('#[personal]');
    const type = typeOf(table, column);
    add(`${id === 'key' ? 'id' : id}: ${sealed ? `Guarded<${type}>` : type},`);
  }
  return [...lines, { text: '}' }];
}

/** The new lines with a + where something was added, and the old ones that are gone with a -, in their place. Both end with the same line. */
export function difference(was: CodeLine[], now: CodeLine[]): CodeLine[] {
  // the most lines that can stay, from each place to the end
  const stay = Array.from({ length: was.length + 1 }, () => Array<number>(now.length + 1).fill(0));
  for (let i = was.length - 1; i >= 0; i--)
    for (let j = now.length - 1; j >= 0; j--)
      stay[i][j] =
        was[i].text === now[j].text ? stay[i + 1][j + 1] + 1 : Math.max(stay[i + 1][j], stay[i][j + 1]);
  const lines: CodeLine[] = [];
  let i = 0;
  for (const [j, line] of now.entries()) {
    while (was[i].text !== line.text && stay[i + 1][j] >= stay[i][j + 1]) lines.push({ ...was[i++], mark: '-' });
    const same = was[i].text === line.text;
    lines.push(same ? line : { ...line, mark: '+' });
    if (same) i++;
  }
  return lines;
}

/* ---------- the map ---------- */

/**
 * Where each table goes on the map. The one most others link to is in the middle, the ones that only link to
 * it are on its left, and the ones with tables of their own on its right.
 */
export function mapOf(tables: Table[], relations: Relation[]) {
  const ids = tables.map((t) => t.id);
  const into = (t: string) => relations.filter((r) => r.to === t);
  const out = (t: string) => relations.filter((r) => r.from === t);
  const middle = ids.reduce((most, t) => (into(t).length > into(most).length ? t : most));
  const near = ids.filter((t) => out(t).some((r) => r.to === middle));
  const hubs = near.filter((t) => into(t).length);
  const hubOf = (t: string) => hubs.findIndex((h) => out(t).some((r) => r.to === h));
  const far = ids
    .filter((t) => t !== middle && !near.includes(t) && out(t).length)
    .toSorted((a, b) => hubOf(a) - hubOf(b));
  return {
    middle,
    left: near.filter((t) => !into(t).length),
    hubs,
    far,
    alone: ids.filter((t) => !into(t).length && !out(t).length),
  };
}
