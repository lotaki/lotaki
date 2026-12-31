import { didYouMean } from '@lotaki/studio/plugins/queries/share';
import { KEYWORDS, LATER_ON, reader, tokensOf, Wrong, type Fn, type Mistake, type Node } from './dtl';
import { BUILT_IN } from './library';

/*
 * What a function may call, and whether everything in its text is there. It also says what comes next while
 * you type.
 */

export type Mark = 'clock' | 'random';
/** A function you can call. */
export type Known = {
  name: string;
  signature: string;
  about: string;
  /** How many values it takes. */
  least: number;
  most: number;
  mark?: Mark;
  /** For one of yours: the ones it calls. */
  calls?: string[];
};
export type Knowns = Map<string, Known>;
/** One of yours. */
export type Text = { name: string; text: string };

/** How many values a call takes, from the way it's written down: `range(end) or range(start, end)`. */
function countOf(signature: string) {
  const ways = [...signature.matchAll(/\(([^)]*)\)/g)].map(([, inside]) => inside.split(', ').filter(Boolean));
  const least = Math.min(...ways.map((way) => way.filter((p) => !/\?$|^\.\.\.$/.test(p)).length));
  const most = Math.max(...ways.map((way) => (way.includes('...') ? Infinity : way.length)));
  return { least, most };
}
const BUILT: Knowns = new Map(
  [...BUILT_IN.values()].flatMap(({ name, signature, about, mark, also = [] }) => {
    const known = { name, signature, about, mark, ...countOf(signature) };
    // these two write down what they get, and that can be nothing
    if (name === 'DEBUG' || name === 'PRINT') known.least = 0;
    return [name, ...also].map((n): [string, Known] => [n, known]);
  }),
);

/** The words over a function that say what it's for. */
export const aboutOf = (text: string) =>
  (/^(?:--[^\n]*\n)+/.exec(text)?.[0] ?? '')
    .split('\n')
    .map((l) => l.replace(/^-+\s*/, '').trim())
    .join(' ')
    .trim();
export const signatureOf = ({ name, params, gives }: Fn, text: string) =>
  `${name}(${params
    .map((p) => `${p.name}: ${p.type}${p.start ? ` = ${text.slice(p.start.at, p.start.at + p.start.length)}` : ''}`)
    .join(', ')}) -> ${gives}`;

/** Everything there is to call: what comes with DTL, and yours. One that can't be read isn't in it. */
export function knownWith(yours: Text[]): Knowns {
  const known: Knowns = new Map(BUILT);
  const mine: Known[] = [];
  for (const { text } of yours) {
    const found = tried(() => {
      const fn = reader(text).fn();
      return { fn, calls: [...new Set(callsIn(fn))] };
    }).value;
    if (!found) continue;
    const { fn, calls } = found;
    const { name, params } = fn;
    const least = params.findLastIndex((p) => !p.start) + 1;
    const one = { name, signature: signatureOf(fn, text), about: aboutOf(text), least, most: params.length, calls };
    known.set(name, one);
    mine.push(one);
  }
  for (const one of mine) one.mark = markOf(one.calls!, known);
  return known;
}

/** All it calls, and all that those call. */
function reached(calls: string[], known: Knowns, seen = new Set<string>()) {
  for (const name of calls) {
    if (seen.has(name)) continue;
    seen.add(name);
    reached(known.get(name)?.calls ?? [], known, seen);
  }
  return seen;
}
/** What that makes of it. A random number is worse than a clock, because it's never the same twice. */
function markOf(calls: string[], known: Knowns): Mark | undefined {
  const marks = [...reached(calls, known)].map((name) => known.get(name)?.mark);
  return marks.includes('random') ? 'random' : marks.includes('clock') ? 'clock' : undefined;
}

/** Whether a call goes by the clock or by luck. */
export const markOfCall = (node: Node, known: Knowns) => markOf(callsOf(node), known);

/** What's in a node, one step down. */
const inside = (node: Node): Node[] => {
  switch (node.kind) {
    case 'text':
      return node.parts.filter((p) => typeof p !== 'string');
    case 'call':
      return node.args;
    case 'into':
      return [node.value, node.fn];
    case 'list':
      return node.items;
    case 'object':
      return node.entries.map(([, value]) => value);
    case 'if':
      return [node.test, node.yes, ...(node.no ? [node.no] : [])];
    case 'lambda':
      return [node.gives];
    case 'not':
    case 'minus':
    case 'field':
      return [node.of];
    case 'two':
      return [node.left, node.right];
    case 'index':
      return [node.of, node.index];
    case 'let':
      return [node.value, node.then];
    default:
      return [];
  }
};
const callsOf = (node: Node): string[] => [...(node.kind === 'call' ? [node.name] : []), ...inside(node).flatMap(callsOf)];
const callsIn = ({ params, lines }: Fn) =>
  [...params.flatMap((p) => (p.start ? [p.start] : [])), ...lines.map((l) => l.value)].flatMap(callsOf);

/* ---------- whether it holds together ---------- */

/** The one you probably meant. */
const meant = (word: string, from: Iterable<string>) => didYouMean(word, from, Math.min(2, word.length / 2));

/** What's known about a value before it runs. */
type Seen = 'number' | 'text' | 'lambda' | undefined;
const TYPES = new Map<string, Seen>([
  ['string', 'text'],
  ['int', 'number'],
  ['float', 'number'],
  ['number', 'number'],
]);
/** Names the type of every value, and throws a Wrong at the first name that isn't there. */
function checker(known: Knowns, self?: string) {
  const wrong = ({ at, length }: Node, message: string, hint?: string, later?: boolean): never => {
    throw new Wrong({ at, length, message, hint, later });
  };
  const visit = (node: Node, names: Map<string, Seen>): Seen => {
    switch (node.kind) {
      case 'value':
        return typeof node.value === 'bigint' || typeof node.value === 'number' ? 'number' : undefined;
      case 'name': {
        const { name } = node;
        if (names.has(name)) return names.get(name);
        if (name === 'global') wrong(node, "This example can't run global.", LATER_ON, true);
        if (known.has(name)) wrong(node, `${name} is a function, so it needs its brackets.`, `To hand it to another one, write x => ${name}(x).`);
        return wrong(node, `There's nothing called ${name} here.`, meant(name, names.keys()));
      }
      case 'call': {
        const { name, args } = node;
        const given = args.map((a) => visit(a, names));
        if (names.get(name) === 'lambda') return undefined;
        const fn = known.get(name) ?? (/^(debug|print)$/i.test(name) ? known.get(name.toUpperCase()) : undefined);
        if (name === self) wrong(node, "A function can't call itself.");
        if (name === 'dataset::query') wrong(node, "This example can't run dataset::query.", LATER_ON, true);
        if (!fn) return wrong(node, `There's no function called ${name}.`, meant(name, known.keys()));
        if (self && reached([name], known).has(self)) wrong(node, `${name} already calls ${self}, so they'd never stop.`);
        const { least, most } = fn;
        if (given.length < least || given.length > most) {
          const takes = most === Infinity ? `at least ${least}` : least === most ? `${most || 'nothing'}` : `${least} to ${most}`;
          wrong(node, `${name} takes ${takes}, and here it gets ${given.length}.`, fn.signature);
        }
        return undefined;
      }
      case 'lambda': {
        const own = new Map(names);
        for (const name of node.takes) own.set(name, undefined);
        visit(node.gives, own);
        return 'lambda';
      }
      case 'let': {
        if (node.name === 'global') wrong(node, "There's already something called global.");
        const seen = visit(node.value, names);
        return visit(node.then, new Map(names).set(node.name, seen));
      }
      case 'two': {
        const [left, right] = [visit(node.left, names), visit(node.right, names)];
        const { op } = node;
        if (op === '++') return 'text';
        if (!'+-*/%'.includes(op)) return undefined;
        const text = left === 'text' || right === 'text';
        if (op === '+' ? text && (left === 'number' || right === 'number') : text)
          wrong(
            node,
            op === '+' ? 'One of these is a text and the other a number.' : `You can't use ${op} on a text.`,
            op === '+' ? 'Join them with ++, or make a number of the text with as_float.' : 'Make a number of it with as_float.',
          );
        return text ? 'text' : op === '+' && !(left && right) ? undefined : 'number';
      }
      case 'minus':
        visit(node.of, names);
        return 'number';
      case 'text':
        inside(node).forEach((n) => visit(n, names));
        return 'text';
      default:
        inside(node).forEach((n) => visit(n, names));
        return undefined;
    }
  };
  return visit;
}

export type Read = { fn: Fn; signature: string; about: string; mark?: Mark };
type Tried<T> = { value: T; mistake?: undefined } | { value?: undefined; mistake: Mistake };
function tried<T>(read: () => T): Tried<T> {
  try {
    return { value: read() };
  } catch (e) {
    if (e instanceof Wrong) return { mistake: e.mistake };
    // the browser has no room left for it
    if (e instanceof RangeError) return { mistake: { at: 0, length: 1, message: 'This is too deep in itself for this example.' } };
    // anything else that goes wrong isn't about what you typed
    throw e;
  }
}

/** What goes in, in a call to one of these names and nothing else, as you wrote it. */
export function givenIn(call: string, names: (string | undefined)[]): string[] | undefined {
  const tokens = tried(() => tokensOf(call)).value?.filter((t) => t.kind !== 'line' && t.kind !== 'in' && t.kind !== 'out');
  const first = tokens?.findIndex((t) => t.text === '(' && t.kind === 'sign') ?? -1;
  if (!tokens || first < 0 || !names.includes(call.slice(0, tokens[first].at).trim())) return undefined;
  const given: string[] = [];
  let open = 0;
  let from = 0;
  for (const [i, { kind, text, at }] of tokens.entries()) {
    if (i < first || kind !== 'sign') continue;
    const isEnd = /^[)\]}]$/.test(text) && !--open;
    if (isEnd || (text === ',' && open === 1)) given.push(call.slice(from, at).trim());
    if (isEnd) return tokens[i + 1].kind === 'end' ? given.filter((g, n) => g || n < given.length - 1) : undefined;
    if (/[([{]$/.test(text) && !open++) from = at + 1;
    else if (text === ',' && open === 1) from = at + 1;
  }
  return undefined;
}
/** Something that goes into a function. */
export type Takes = {
  name: string;
  type?: string;
  /** What it is when you leave it out. */
  start?: string;
  /** What it starts with needs something else that goes in, so it means nothing in a call. */
  leans?: boolean;
  canSkip?: boolean;
};
/** How many of them a call can't do without. */
export const leastOf = (takes: Takes[]) => takes.findLastIndex(({ start, canSkip }) => !(start || canSkip)) + 1;
/**
 * The other way round. An empty one at the end is left out if it can be. Before that it's what it starts
 * with, and without that it's null.
 */
export const callWith = (name: string, takes: Takes[], given: string[]) => {
  const last = Math.max(leastOf(takes), given.findLastIndex((g) => g.trim()) + 1);
  return `${name}(${takes
    .slice(0, last)
    .map(({ start = 'null' }, i) => given[i]?.trim() || start)
    .join(', ')})`;
};
const SAMPLES = new Map([
  ['string', '"some text"'],
  ['int', '1'],
  ['float', '1.5'],
  ['number', '1.5'],
  ['bool', 'true'],
  ['datetime', '"2026-12-21"'],
]);
/** What's in a field, without a comment behind it. That would take the rest of the call along. */
const valueIn = (text: string): Tried<string> =>
  tried(() => {
    const { at, length } = reader(text.trim()).argument();
    return text.trim().slice(at, at + length);
  });
/** The call for what's in the fields, or `wrong` when they don't make one. */
export function callOf(name: string, takes: Takes[], given: string[]): { call: string; wrong?: { at: number; why: string } } {
  const values = given.map((g) => (g.trim() ? valueIn(g) : { value: '' }));
  const call = callWith(name, takes, values.map(({ value }, i) => value ?? given[i]));
  const bad = values.findIndex((v) => v.mistake);
  if (bad >= 0) return { call, wrong: { at: bad, why: `${takes[bad].name}: ${values[bad].mistake!.message}` } };
  const filled = given.findLastIndex((g) => g.trim());
  const at = takes.findIndex(({ leans }, i) => leans && i < filled && !given[i].trim());
  if (at < 0) return { call };
  const { name: empty, start } = takes[at];
  return { call, wrong: { at, why: `Fill in ${empty} too. It starts with ${start}, and only the function itself can work that out.` } };
}

/** What a function looks like from outside. `from` is the text that says so. */
export type Shape = { name: string; takes?: Takes[]; /** A call to begin with. */ call: string; from?: string };
/** By the first of these texts that can be read. What's wrong with what it does makes no difference here. */
export function shapeOf(texts: string[], known: Knowns): Shape {
  for (const text of texts) {
    const fn = tried(() => reader(text).fn()).value;
    if (!fn) continue;
    const takes = fn.params.map(({ name, type, start: of }): Takes => {
      const start = of && text.slice(of.at, of.at + of.length);
      return { name, type, start, leans: !!start && !!readCall(start, known).mistake };
    });
    const { name } = fn;
    return { name, takes, call: callWith(name, takes, takes.map((t) => (t.start ? '' : (SAMPLES.get(t.type!) ?? 'null')))), from: text };
  }
  return { name: '', call: '' };
}
/** A value and the field it's in. `isBack` as long as it only came back because you typed its name. */
type Filled = { name: string; value: string; isBack?: boolean };
/** What's in the fields now, by their place, and what was in fields that went away. The last of those comes first. */
type Fields = { now: Filled[]; away: Filled[] };
/** What you filled in, and how that was when you last did. */
export type Given = Fields & { last: Fields };
/** With these values in the fields. */
export function filled(given: Given | undefined, takes: Takes[], values: string[]): Given {
  const now = takes.map(({ name }, i) => ({ name, value: values[i] ?? '' }));
  const last = { now, away: given?.away ?? [] };
  return { ...last, last };
}
/** Takes the first with this name out of a list. */
function pick(from: Filled[], name: string): Filled | undefined {
  const i = from.findIndex((one) => one.name === name);
  return i < 0 ? undefined : from.splice(i, 1)[0];
}
/**
 * What goes in has changed, and what you filled in stays with it. While you type, every letter is a change, and
 * a name can be the same as another one on the way. So a value stays in its field, whatever that's called.
 */
export function follow(given: Given, takes: Takes[]): Given {
  const { now: was, last } = given;
  const names = takes.map((t) => t.name);
  // only what's between the first and the last one that changed
  const most = Math.min(was.length, names.length);
  let before = 0;
  while (before < most && was[before].name === names[before]) before++;
  let behind = 0;
  while (behind < most - before && was.at(-1 - behind)!.name === names.at(-1 - behind)) behind++;
  const old = was.slice(before, was.length - behind);
  const next = names.slice(before, names.length - behind);

  // more than one at once, such as by undoing, and back to the names of when you filled them in
  const left = [...last.now];
  const same = names.map((name) => pick(left, name));
  if (Math.max(old.length, next.length) > 1 && !left.length && same.every((one) => !!one)) {
    const wasAway = ({ name }: Filled) => given.away.some((one) => one.name === name);
    return { now: same.map((one) => ({ ...one, isBack: wasAway(one) })), away: last.away, last };
  }

  const away = [...given.away];
  const hasMoved = old.length === next.length;
  const byName = next.map((name) => pick(old, name));
  const changed = next.map((name, i): Filled => {
    if (byName[i]) return byName[i];
    // a new one in front of another is written onto its name first, until there's something between them
    const from = hasMoved ? old.shift() : i > 0 ? pick(old, next[i - 1] + name) : undefined;
    // the name goes on, so it wasn't the one that came back
    if (from?.isBack && name.startsWith(from.name)) old.push(from);
    else if (from?.value) return { name, value: from.value };
    const back = pick(away, name);
    return { name, value: back?.value ?? '', isBack: !!back };
  });
  const stays = (list: Filled[]) => list.map(({ name, value }) => ({ name, value }));
  return {
    now: [...stays(was.slice(0, before)), ...changed, ...stays(was.slice(was.length - behind))],
    away: [...stays(old), ...away],
    last,
  };
}

/** The function in a text, or what's wrong with it. */
export const read = (text: string, known: Knowns): Tried<Read> =>
  tried(() => {
    const fn = reader(text).fn();
    const visit = checker(known, fn.name);
    const names = new Map<string, Seen>();
    const add = (name: string, seen: Seen, { at, length }: { at: number; length: number }) => {
      if (names.has(name) || name === 'global')
        throw new Wrong({ at, length, message: `There's already something called ${name}.`, hint: "A name can't get another value. Pick a new one." });
      names.set(name, seen);
    };
    for (const param of fn.params) {
      if (param.start) visit(param.start, names);
      add(param.name, TYPES.get(param.type), param);
    }
    for (const { name, value } of fn.lines) {
      const seen = visit(value, names);
      if (name) add(name.word, seen, name);
    }
    return { fn, signature: signatureOf(fn, text), about: aboutOf(text), mark: markOf(callsIn(fn), known) };
  });
/** A call to try, or any other value. `names` are there for it. */
export const readCall = (text: string, known: Knowns, names: string[] = []): Tried<Node> =>
  tried(() => {
    const node = reader(text).call();
    checker(known)(node, new Map(names.map((n) => [n, undefined])));
    return node;
  });

/* ---------- what could come next ---------- */

const KINDS = [
  { word: 'string', note: 'a text' },
  { word: 'int', note: 'a whole number' },
  { word: 'float', note: 'any number' },
  { word: 'bool', note: 'yes or no' },
  { word: 'datetime', note: 'a moment' },
  { word: 'object', note: 'names with values' },
  { word: 'any', note: 'whatever it gets' },
];
const IN_CODE = /--.*|\{-|["{}\n]/g;
const IN_TEXT = /\\.|["{\n]/g;
const IN_COMMENT = /\{-|-\}/g;
/** Whether what comes behind this is in a comment or a text. A text can have a value in it, and that can have a text again. */
function isQuiet(text: string) {
  /** What it's in: a text, a comment, or brackets. */
  let open: string[] = [];
  for (let at = 0; ; ) {
    const last = open.at(-1);
    const what = last === '"' ? IN_TEXT : last === '{-' ? IN_COMMENT : IN_CODE;
    what.lastIndex = at;
    const found = what.exec(text)?.[0];
    if (!found) return last === '"' || last === '{-';
    at = what.lastIndex;
    // a text ends with its line, whatever is still open in it
    if (found === '\n') open = open.slice(0, open.includes('"') ? open.indexOf('"') : undefined);
    else if (found === '-}' || found === '}' || (found === '"' && last === '"')) open.pop();
    else if (/^(?:"|\{-?)$/.test(found)) open.push(found);
    else if (found.startsWith('--') && at === text.length) return true;
  }
}
/** What you could write at a place in the text, and where the word you're in starts. */
export function suggest(text: string, at: number, known: Knowns): { from: number; words: { word: string; note: string }[] } {
  const line = text.slice(text.lastIndexOf('\n', at - 1) + 1, at);
  const typed = /[\p{L}_][\p{L}\p{N}_:]*$/u.exec(line)?.[0] ?? '';
  const from = at - typed.length;
  const before = line.slice(0, line.length - typed.length);
  const words = (() => {
    // in a comment or a text there's nothing to fill in
    if (isQuiet(text.slice(0, from))) return [];
    if (/^\s*fn\b.*(?::|->)\s*$/.test(before)) return KINDS;
    // the name of something new
    if (/(?:\bfn|\blet)\s+$/.test(before) || /^\s*fn\b[^)]*[(,]\s*$/.test(before)) return [];
    const piped = /\|\s*$/.test(before);
    if (!typed && !piped) return [];
    const own = [...text.slice(0, from).matchAll(/([\p{L}_][\p{L}\p{N}_]*)(?=\s*:(?!:))|\blet\s+([\p{L}_][\p{L}\p{N}_]*)/gu)];
    return [
      ...(piped ? [] : [...new Set(own.map(([, param, made]) => param ?? made))].map((word) => ({ word, note: 'in this function' }))),
      ...[...known].map(([word, { signature }]) => ({ word, note: signature.slice(signature.indexOf('(')) })),
    ];
  })();
  // a word that's complete stays, or Enter would make another one of it
  const isWhole = KEYWORDS.includes(typed) || words.some(({ word }) => word === typed);
  const fit = isWhole ? [] : words.filter(({ word }) => word.startsWith(typed));
  return { from, words: fit.slice(0, 8) };
}
