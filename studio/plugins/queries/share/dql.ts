import { columnsIn } from '@lotaki/studio/plugins/schema/share';
import { inSchema, isNumber, type Column, type Table } from '@lotaki/studio/plugins/tables/share';
import { didYouMean } from './words';

/*
 * The text form of DQL, as far as this example runs it: source, where, match, sort, limit, groupBy and
 * aggregate, and update with set. The words are the ones in the docs. A mistake says where it is and what
 * to do about it.
 */

export type Mistake = { at: number; length: number; message: string; hint?: string };
class Wrong extends Error {
  readonly mistake: Mistake;
  constructor(mistake: Mistake) {
    super(mistake.message);
    this.mistake = mistake;
  }
}
type Token = { text: string; at: number; kind: 'word' | 'text' | 'number' | 'param' | 'sign' };

const SPLIT = /\s+|"[^"\n]*"|\$\w*|-?\d+(?:\.\d+)?(?![\w-])|[A-Za-z_][\w.]*|[=!<>]=|[|(),=<>*]|[^]/g;
function tokens(text: string): Token[] {
  return [...text.matchAll(SPLIT)].flatMap(({ 0: t, index: at }): Token[] => {
    if (!t.trim()) return [];
    if (t[0] === '`')
      throw new Wrong({ at, length: 1, message: 'This example doesn’t run expressions in backticks.', hint: 'Lotaki takes DTL there. Write a plain condition to try it here.' });
    if (t === '"') throw new Wrong({ at, length: text.length - at, message: 'This text has no quote at its end.' });
    const kind = t[0] === '"' ? 'text' : t[0] === '$' ? 'param' : /^-?\d/.test(t) ? 'number' : /^\w/.test(t) ? 'word' : 'sign';
    return [{ text: t, at, kind }];
  });
}

export type Literal = { kind: 'value'; value: string | number | boolean; at: Token } | { kind: 'param'; name: string; at: Token };
export type Test =
  | { kind: 'compare'; field: Column; op: string; values: Literal[] }
  | { kind: 'empty'; field: Column; not: boolean }
  | { kind: 'not'; test: Test }
  | { kind: 'both' | 'either'; tests: Test[] };
export type Total = { fn: string; field?: Column; name: string };
export type Step =
  | { kind: 'where'; test: Test }
  | { kind: 'match'; field: Column; words: Literal }
  | { kind: 'sort'; by: { id: string; desc: boolean }[] }
  | { kind: 'limit'; count: number }
  | { kind: 'groupBy'; fields: Column[] }
  | { kind: 'aggregate'; totals: Total[] };
export type Parsed = {
  table: string;
  steps: Step[];
  /** What an update sets. */
  set?: { field: Column; to: Literal }[];
  /** Each parameter, with the column it's compared to. */
  params: { name: string; field?: Column }[];
};

const STEPS = ['where', 'match', 'sort', 'limit', 'groupBy', 'aggregate'];
/** Steps Lotaki has, or will have, that this example can't run. */
const OTHERS = ['with', 'near', 'walk', 'asOf', 'lookup', 'window', 'pivot', 'filter', 'timeBucket', 'asofJoin', 'insert', 'delete', 'upsert'];
export const WORD_OPS = ['icontains', 'istarts_with', 'iends_with'];
/** What each of them gives you. */
const FUNCTIONS: Record<string, string> = {
  count: 'how many',
  sum: 'added up',
  avg: 'on average',
  min: 'the least',
  max: 'the most',
};

/** The one you probably meant. */
const meant = (word: string, from: string[]) => didYouMean(word, from, Math.max(2, word.length / 3));

export const nameIn = ({ id }: Pick<Column, 'id'>) => (id === 'key' ? 'id' : id);

function parser(text: string) {
  const all = tokens(text);
  let i = 0;
  const end: Token = { text: '', at: text.trimEnd().length, kind: 'sign' };
  const now = () => all[i] ?? end;
  const next = () => all[i++] ?? end;
  const fail = (message: string, hint?: string, at = now()): never => {
    throw new Wrong({ at: at.at, length: Math.max(1, at.text.length), message, hint });
  };
  const eat = (text: string) => now().text === text && !!next();
  const need = (text: string, message: string) => eat(text) || fail(message);
  return { now, next, fail, eat, need, end };
}

export function parse(text: string, tables: Table[]): Parsed {
  const { now, next, fail, eat, need, end } = parser(text);
  const params = new Map<string, Column | undefined>();
  const verb = now();
  if (verb === end) fail('A query starts with source and the name of a table.', 'Such as: source ticket');
  if (!eat('source') && !eat('update'))
    fail(
      OTHERS.includes(verb.text) ? `This example doesn’t run ${verb.text}.` : 'A query starts with source, or with update.',
      OTHERS.includes(verb.text) ? undefined : meant(verb.text, ['source', 'update']),
    );
  const writes = verb.text === 'update';
  const from = now();
  const source = tables.find((t) => t.id === from.text)!;
  if (!source)
    fail(from === end ? 'Which table?' : `There’s no table called "${from.text}".`, from === end ? undefined : meant(from.text, tables.map((t) => t.id)));
  next();

  const table = source.id;
  const fields = columnsIn(source);
  const column = (): Column => {
    const word = now();
    const field = fields.find((f) => nameIn(f) === word.text)!;
    if (!field)
      fail(
        word.kind === 'word' ? `${table} has no column "${word.text}".` : 'This has to be a column.',
        word.kind === 'word' ? meant(word.text, fields.map(nameIn)) : undefined,
      );
    if (field.sealed)
      fail(`${word.text} is sealed, so a query can’t look at it.`, 'It counts as hidden for filters, sorts and totals.');
    next();
    return field;
  };
  const literal = (field?: Column, strict = false): Literal => {
    const t = now();
    if (t.kind === 'param') {
      const name = t.text.slice(1);
      if (!name) fail('A parameter needs a name, such as $since.');
      params.set(name, params.get(name) ?? field);
      next();
      return { kind: 'param', name, at: t };
    }
    if (t.kind === 'sign') fail('A value goes here.', 'Text goes in quotes. Numbers don’t need them.');
    // a bare word is text when you compare, and a mistake when you store it
    if (strict && t.kind === 'word' && !['true', 'false', 'null'].includes(t.text))
      fail(`Text goes in quotes: "${t.text}".`, 'A bare word could be a column, so set doesn’t guess.');
    next();
    const value = t.kind === 'text' ? t.text.slice(1, -1) : t.kind === 'number' ? Number(t.text) : t.text;
    return { kind: 'value', value, at: t };
  };
  const comparison = (): Test => {
    if (eat('not')) return { kind: 'not', test: comparison() };
    if (eat('(')) {
      const test = either();
      need(')', 'There’s a bracket missing here.');
      return test;
    }
    const field = column();
    if (eat('is')) {
      const not = eat('not');
      need('null', 'After is comes null, or not null.');
      return { kind: 'empty', field, not };
    }
    const op = now();
    if (op.text === 'in' || op.text === 'not_in') {
      next();
      need('(', 'The values go in brackets: ("open", "waiting").');
      const values = [literal(field)];
      while (eat(',')) values.push(literal(field));
      need(')', 'There’s a bracket missing here.');
      return { kind: 'compare', field, op: op.text, values };
    }
    if (op.text === '=') fail('To compare you write two of them: ==.');
    if (!['==', '!=', '<', '>', '<=', '>=', ...WORD_OPS].includes(op.text))
      fail(`How do you compare ${nameIn(field)}?`, 'Such as ==, !=, <, >, in, icontains or is null.');
    next();
    return { kind: 'compare', field, op: op.text, values: [literal(field)] };
  };
  const both = (): Test => {
    const tests = [comparison()];
    while (eat('and')) tests.push(comparison());
    return tests.length > 1 ? { kind: 'both', tests } : tests[0];
  };
  const either = (): Test => {
    const tests = [both()];
    while (eat('or')) tests.push(both());
    return tests.length > 1 ? { kind: 'either', tests } : tests[0];
  };
  const steps: Step[] = [];
  let set: Parsed['set'];
  /** After an aggregate the columns are the ones it made. */
  let made: string[] | null = null;
  const total = (): Total => {
    const fn = next();
    if (!Object.hasOwn(FUNCTIONS, fn.text)) fail('This has to be count, sum, avg, min or max.', meant(fn.text, Object.keys(FUNCTIONS)), fn);
    need('(', `Write it as ${fn.text}(${fn.text === 'count' ? '*' : 'amount'}).`);
    const star = eat('*');
    const field = star ? undefined : column();
    if (fn.text !== 'count' && (!field || !isNumber(field)))
      fail(`${fn.text} needs a column with numbers.`, undefined, fn);
    need(')', 'There’s a bracket missing here.');
    const name = eat('as') ? next() : null;
    if (name && name.kind !== 'word') fail('Give it a name after as.', undefined, name);
    return { fn: fn.text, field, name: name?.text ?? fn.text };
  };

  while (now() !== end) {
    need('|', 'The next step starts with |.');
    const step = now();
    if (step.text === 'set' && writes) {
      next();
      set = [];
      do {
        const field = column();
        if (!field.edit)
          fail(
            source.locked
              ? 'This branch waits for your answer, so nothing in it changes.'
              : `Studio’s example doesn’t change ${nameIn(field)}.`,
          );
        need('=', 'A column gets its value with one =.');
        const at = now();
        const to = literal(field, true);
        if (field.choices && to.kind === 'value' && to.value !== 'null' && !Object.keys(field.choices).some((c) => inSchema(c) === to.value))
          fail(`${nameIn(field)} can’t be ${at.text}.`, `It can be ${Object.keys(field.choices).map(inSchema).join(', ')}.`, at);
        set.push({ field, to });
      } while (eat(','));
      if (now() !== end) fail('Nothing comes after set.');
      break;
    }
    if (steps.at(-1)?.kind === 'groupBy' && step.text !== 'aggregate')
      fail('After groupBy comes an aggregate.', 'Such as: | aggregate count(*) as n');
    if (!STEPS.includes(step.text))
      fail(
        OTHERS.includes(step.text) ? `Lotaki has ${step.text}, but this example can’t run it.` : step === end ? 'Which step?' : `There’s no step called "${step.text}".`,
        OTHERS.includes(step.text) ? undefined : meant(step.text, [...STEPS, ...(writes ? ['set'] : [])]),
      );
    if (writes && !['where', 'match'].includes(step.text))
      fail('Only where and match can come before set.', 'It has to know which rows it’s changing.');
    next();
    if (made && ['where', 'match', 'groupBy', 'aggregate'].includes(step.text))
      fail(`${step.text} goes before aggregate.`, undefined, step);
    switch (step.text) {
      case 'where':
        steps.push({ kind: 'where', test: either() });
        break;
      case 'match': {
        const field = column();
        need('for', 'Write what to look for after for: match text for "refund".');
        steps.push({ kind: 'match', field, words: literal() });
        break;
      }
      case 'sort': {
        const by = [];
        do {
          const word = now();
          let id = word.text;
          if (made) {
            if (!made.includes(id)) fail(`There’s no "${id}" after the aggregate.`, meant(id, made));
            next();
          } else id = column().id;
          const desc = eat('desc');
          if (!desc) eat('asc');
          by.push({ id, desc });
        } while (eat(','));
        steps.push({ kind: 'sort', by });
        break;
      }
      case 'limit': {
        const count = next();
        if (count.kind !== 'number' || Number(count.text) < 1) fail('limit needs a number, such as 20.', undefined, count);
        steps.push({ kind: 'limit', count: Math.floor(Number(count.text)) });
        break;
      }
      case 'groupBy': {
        const fields = [column()];
        while (eat(',')) fields.push(column());
        steps.push({ kind: 'groupBy', fields });
        break;
      }
      default: {
        const totals = [total()];
        while (eat(',')) totals.push(total());
        const group = steps.at(-1);
        made = [...(group?.kind === 'groupBy' ? group.fields.map(nameIn) : []), ...totals.map((t) => t.name)];
        steps.push({ kind: 'aggregate', totals });
      }
    }
  }
  if (steps.at(-1)?.kind === 'groupBy') fail('After groupBy comes an aggregate.', 'Such as: | aggregate count(*) as n');
  if (writes && !set) fail('An update needs a set.', 'Such as: | set status = "solved"');
  if (writes && !steps.length)
    fail('An update with no filter is refused.', 'Say which rows with where.', { text: 'update', at: verb.at, kind: 'word' });
  return { table, steps, set, params: [...params].map(([name, field]) => ({ name, field })) };
}

/** The query, or what's wrong with it. */
export function read(text: string, tables: Table[]): { query: Parsed; mistake?: undefined } | { query?: undefined; mistake: Mistake } {
  try {
    return { query: parse(text, tables) };
  } catch (e) {
    // anything else that goes wrong isn't about what you typed
    if (!(e instanceof Wrong)) throw e;
    return { mistake: e.mistake };
  }
}

/* ---------- what could come next ---------- */

const COMPARED = [
  { word: '==', note: 'the same as' },
  { word: '!=', note: 'not the same as' },
  { word: 'in', note: 'one of' },
  { word: 'is', note: 'null, or not null' },
  { word: 'icontains', note: 'has the text' },
];
/** What you could write at a place in the text, and where the word you're in starts. */
export function suggest(text: string, at: number, tables: Table[]): { from: number; words: { word: string; note: string }[] } {
  const before = text.slice(0, at);
  const typed = /[\w"]*$/.exec(before)![0];
  const from = at - typed.length;
  const line = before.slice(before.lastIndexOf('|') + 1, from);
  const [step = ''] = line.trim().split(/\s+/);
  const first = !before.includes('|');
  const table = /^\s*(?:source|update)\s+(\w+)/.exec(text)?.[1];
  const known = tables.find((t) => t.id === table);
  const all = (() => {
    if (first && !line.trim()) return [{ word: 'source', note: 'read a table' }, { word: 'update', note: 'change rows' }];
    if (first && /^(source|update)$/.test(line.trim())) return tables.map((t) => ({ word: t.id, note: t.name }));
    if (first || !known) return [];
    const writes = /^\s*update/.test(text);
    if (!line.trim())
      return [
        { word: 'where', note: 'keep some rows' },
        { word: 'match', note: 'search in text' },
        ...(writes
          ? [{ word: 'set', note: 'what they become' }]
          : [
              { word: 'sort', note: 'put them in order' },
              { word: 'limit', note: 'only the first ones' },
              { word: 'groupBy', note: 'one row for each value' },
              { word: 'aggregate', note: 'count or add up' },
            ]),
      ];
    const compared = /(\w+)\s*(?:==|!=|=|in\s*\((?:[^)]*,)?)\s*$/.exec(line);
    const field = compared && columnsIn(known).find((f) => nameIn(f) === compared[1]);
    if (field) return Object.keys(field.choices ?? {}).map((c) => ({ word: `"${inSchema(c)}"`, note: c }));
    if (/(?:^\s*(?:where|match|set|sort|groupBy)|\b(?:and|or|not)|[,(])\s*$/.test(line))
      return columnsIn(known)
        .filter((f) => !f.sealed && (!/sum|avg|min|max/.test(line) || isNumber(f)))
        .map((f) => ({ word: nameIn(f), note: f.name }));
    if (step === 'aggregate') return Object.entries(FUNCTIONS).map(([word, note]) => ({ word, note }));
    if (step === 'where' && /\w\s+$/.test(line) && !/(?:"|\d|null|\))\s+$/.test(line))
      return COMPARED;
    return [];
  })();
  const words = all.filter(({ word }) => word.toLowerCase().startsWith(typed.toLowerCase()) && word !== typed);
  return { from, words: words.slice(0, 8) };
}
