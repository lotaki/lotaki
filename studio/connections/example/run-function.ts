import type { Checked, Fn, Node, Outcome, Step } from '@lotaki/studio/plugins/functions/share';
import { BUILT_IN, LATER_ON } from '@lotaki/studio/plugins/functions/share';

/*
 * Runs a function in DTL, so you can try one and test it. It does what docs/spec/dtl.md says, for the
 * functions in RUNS. The specification's own cases check it.
 */

type Moment = {
  /** Since 1970, in billionths of a second. */
  at: bigint;
  /** How far it is from UTC, in minutes. */
  off: number;
};
type Lambda = { takes: string[]; gives: Node; scope: Scope; name?: string };
export type Value = null | boolean | bigint | number | string | Value[] | Map<string, Value> | { moment: Moment } | { lambda: Lambda };
/** A name without a value is there, and can't be read. */
type Scope = Map<string, Value | undefined>;

/** It stopped. `kind` is what Lotaki calls that. */
export class Stopped extends Error {
  readonly kind: string;
  constructor(kind: string, message: string) {
    super(message);
    this.kind = kind;
  }
}
/** It's in DTL, and this example can't do it. The message is its name. */
export class Later extends Error {}
const stop = (kind: string, message: string): never => {
  // it can have a value in it, and that can be long
  throw new Stopped(kind, message.length > 400 ? `${message.slice(0, 200)}...${message.slice(-100)}` : message);
};
/** What the one that runs now has taken so far. One runs at a time. */
let steps = 0;
const spend = (n: number) => {
  steps += n;
  if (steps > MOST_STEPS) stop('limit_steps', 'This takes more than a million steps, so it was stopped.');
};
/** Lotaki doesn't count these. Here a long one would hold up the page. */
const spendText = (text: string) => spend(text.length >> 4);
const LARGEST = 2n ** 63n - 1n;
/** 16 MiB for one text. */
const LONGEST = 2 ** 24;
const LONGEST_LIST = 10_000_000;
const MOST_STEPS = 1_000_000;
/** Lotaki goes to 1,000. A browser has room for less. */
const DEEPEST = 500;

/* ---------- what kind of value it is ---------- */

const isMoment = (v: Value): v is { moment: Moment } => v !== null && typeof v === 'object' && 'moment' in v;
const isLambda = (v: Value): v is { lambda: Lambda } => v !== null && typeof v === 'object' && 'lambda' in v;
const typeOf = (v: Value) => {
  if (v === null) return 'null';
  if (Array.isArray(v)) return 'array';
  if (v instanceof Map) return 'object';
  if (isMoment(v)) return 'datetime';
  return { boolean: 'bool', bigint: 'int', number: 'float', string: 'string' }[typeof v as string] ?? 'unknown';
};
const isTrue = (v: Value) => !(v === null || v === false || v === 0n || v === 0 || v === '' || (Array.isArray(v) && !v.length));
/** Two whole numbers stay whole. Anything else counts as a number with a fraction, and as 0 if it isn't one. */
const numberOf = (v: Value) => (typeof v === 'bigint' || typeof v === 'number' || typeof v === 'boolean' ? Number(v) : 0);
/** The whole part, where a whole number is needed. */
const wholeOf = (v: Value) => Math.trunc(numberOf(v)) || 0;
const whole = (n: bigint) => (n > LARGEST || n < -LARGEST - 1n ? stop('overflow', "That's larger than a whole number can be.") : n);

/** By code point, the way the bytes of a text sort. */
function inOrder(a: string, b: string) {
  spendText(a);
  spendText(b);
  const [x, y] = [[...a], [...b]];
  const i = x.findIndex((c, n) => c !== y[n]);
  if (i < 0) return x.length - y.length;
  return i < y.length ? x[i].codePointAt(0)! - y[i].codePointAt(0)! : 1;
}
const keysOf = (v: Map<string, Value>) => [...v.keys()].sort(inOrder);
/** 8 and 8.0 are equal, unless it has to be `exactly` the same. */
function same(a: Value, b: Value, exactly = false): boolean {
  spend(1);
  if (typeof a === 'bigint' && typeof b === 'number') return same(b, a, exactly);
  if (typeof a === 'number' && typeof b === 'bigint') return !exactly && Number.isInteger(a) && BigInt(a) === b;
  if (Array.isArray(a)) return Array.isArray(b) && a.length === b.length && a.every((v, i) => same(v, b[i], exactly));
  if (a instanceof Map) return b instanceof Map && a.size === b.size && [...a].every(([k, v]) => b.has(k) && same(v, b.get(k)!, exactly));
  if (isMoment(a)) return isMoment(b) && a.moment.at === b.moment.at && !(exactly && a.moment.off !== b.moment.off);
  if (exactly) return Object.is(a, b);
  return a === b && !isLambda(a);
}

/** Two values that are the same have the same key, so a long list takes no longer for each of its entries. */
function keyOf(v: Value): string | Lambda {
  spend(1);
  if (isLambda(v)) return v.lambda;
  if (typeof v === 'number') return `n ${Number.isInteger(v) ? BigInt(v) : v}`;
  if (typeof v === 'bigint') return `n ${v}`;
  if (typeof v === 'string') return `t ${v}`;
  if (Array.isArray(v)) return `l ${JSON.stringify(v.map(keyOf))}`;
  if (v instanceof Map) return `o ${JSON.stringify(keysOf(v).map((k) => [k, keyOf(v.get(k)!)]))}`;
  return isMoment(v) ? `m ${v.moment.at}` : String(v);
}

/* ---------- a value as text ---------- */

const two = (n: number, length = 2) => String(n).padStart(length, '0');
/** The parts of a moment where it was taken. */
function partsOf({ at, off }: Moment) {
  const here = at + BigInt(off) * 60_000_000_000n;
  const day = 86_400_000_000_000n;
  const rest = ((here % 1_000_000_000n) + 1_000_000_000n) % 1_000_000_000n;
  const date = new Date(Number((here - rest) / 1_000_000n));
  const days = (here - (((here % day) + day) % day)) / day;
  return {
    year: date.getUTCFullYear(),
    month: date.getUTCMonth() + 1,
    day: date.getUTCDate(),
    hour: date.getUTCHours(),
    minute: date.getUTCMinutes(),
    second: date.getUTCSeconds(),
    rest,
    weekday: Number((((days + 4n) % 7n) + 7n) % 7n),
  };
}
function written(m: Moment, between: string) {
  const p = partsOf(m);
  const rest = p.rest ? `.${two(Number(p.rest), 9).replace(/0+$/, '')}` : '';
  return `${two(p.year, 4)}-${two(p.month)}-${two(p.day)}${between}${two(p.hour)}:${two(p.minute)}:${two(p.second)}${rest}`;
}
const offsetOf = (off: number, between: string) =>
  `${off < 0 ? '-' : '+'}${two(Math.trunc(Math.abs(off) / 60))}${between}${two(Math.abs(off) % 60)}`;
/** A number with a fraction. In a list, a whole one loses its .0. */
function floatText(n: number, inside = false) {
  if (Number.isNaN(n)) return 'NaN';
  if (!Number.isFinite(n)) return n > 0 ? '+Inf' : '-Inf';
  if (Number.isInteger(n) && !inside) return `${Object.is(n, -0) ? '-0' : BigInt(n)}.0`;
  if (n === 0) return Object.is(n, -0) ? '-0' : '0';
  const [digits, power] = n.toExponential().split('e');
  const e = Number(power);
  return e < -4 || e >= 21 || (e >= 6 && !(Number.isInteger(n) && !inside)) ? `${digits}e${e < 0 ? '-' : '+'}${two(Math.abs(e))}` : String(n);
}
function textOf(v: Value, inside = false): string {
  if (inside) spend(1);
  if (v === null) return inside ? '<nil>' : '';
  if (typeof v === 'string') return v;
  if (typeof v === 'number') return floatText(v, inside);
  if (Array.isArray(v)) return `[${v.map((x) => textOf(x, true)).join(' ')}]`;
  if (v instanceof Map) return `map[${keysOf(v).map((k) => `${k}:${textOf(v.get(k)!, true)}`).join(' ')}]`;
  if (isLambda(v)) return stop('wrong_type', "A lambda can't be a text.");
  if (isMoment(v)) {
    const { off } = v.moment;
    return `${written(v.moment, ' ')} ${offsetOf(off, '')} ${off ? offsetOf(off, '') : 'UTC'}`;
  }
  return String(v);
}
const WRITTEN: Record<string, string> = { '\n': '\\n', '\t': '\\t', '\r': '\\r', '\\': '\\\\', '"': '\\"', '{': '\\{' };
/** With the few signs DTL has a way to write for. Any other goes in as it is. */
const quoted = (text: string) => `"${text.replace(/[\n\t\r\\"{]/g, (c) => WRITTEN[c])}"`;
const keyText = (key: string) => (/^[\p{L}_][\p{L}\p{N}_]*$/u.test(key) ? key : quoted(key));
/** A value the way you'd write it in DTL. */
export function shown(v: Value): string {
  spend(1);
  if (v === null) return 'null';
  if (typeof v === 'string') return quoted(v);
  if (typeof v === 'number' && !Number.isFinite(v)) return `as_float("${floatText(v)}")`;
  if (Array.isArray(v)) return `[${v.map(shown).join(', ')}]`;
  if (v instanceof Map)
    return `{${keysOf(v).map((k) => `${keyText(k)}: ${shown(v.get(k)!)}`).join(', ')}}`;
  if (isMoment(v)) return `as_datetime("${written(v.moment, 'T')}${v.moment.off ? offsetOf(v.moment.off, ':') : 'Z'}")`;
  if (isLambda(v)) return 'a lambda';
  return textOf(v);
}

/* ---------- moments ---------- */

const SHORT = 'jan feb mar apr may jun jul aug sep oct nov dec'.split(' ');
const LONG = 'january february march april may june july august september october november december'.split(' ');
const CLOCK = String.raw`T(\d\d):(\d\d)(?::(\d\d)(?:\.(\d{1,9})\d*)?)?`;
const ZONE = String.raw`(Z|[+-]\d\d:\d\d)`;
/** The ways to write a moment, in the order they're tried. Each says which part is the year, the month and the day. */
const WAYS: [RegExp, [number, number, number]][] = [
  [new RegExp(`^(\\d{4})-(\\d\\d)-(\\d\\d)${CLOCK}${ZONE}?$`), [1, 2, 3]],
  [/^(\d{4})-(\d\d)-(\d\d)$/, [1, 2, 3]],
  [/^(\d{4})-(\d\d)-(\d\d) (\d\d):(\d\d):(\d\d)$/, [1, 2, 3]],
  [/^(\d\d)\/(\d\d)\/(\d{4})$/, [3, 1, 2]],
  [/^(\d\d)\/(\d\d)\/(\d{4})$/, [3, 2, 1]],
  [/^(\d\d)-([a-z]{3})-(\d{4})$/i, [3, 2, 1]],
  [/^([a-z]+) (\d\d?), (\d{4})$/i, [3, 1, 2]],
];
const SECOND = 1_000_000_000n;
const MINUTE = 60n * SECOND;
const UNITS = new Map([
  ['second', SECOND],
  ['minute', MINUTE],
  ['hour', 60n * MINUTE],
  ['day', 24n * 60n * MINUTE],
]);
/** `days`, `Day` and `day` are the same unit. */
const unitOf = (unit: Value) => textOf(unit).toLowerCase().replace(/s$/, '');
const noUnit = (unit: Value): never => stop('bad_value', `There's no unit called ${shown(unit)}.`);
/** A date can be past the end of its month, and goes on into the next one. */
function momentAt(year: number, month: number, day: number, off = 0, rest = 0n): { moment: Moment } {
  const at = new Date(0);
  at.setUTCFullYear(year, month - 1, day);
  // what's too far for Date itself is no number any more
  const found = { at: BigInt(at.getTime() || 0) * 1_000_000n + rest - BigInt(off) * MINUTE, off };
  const { year: is } = partsOf(found);
  if (Number.isNaN(at.getTime()) || is < 1 || is > 9999) stop('bad_value', 'A moment is somewhere in the years 1 to 9999.');
  return { moment: found };
}
function readMoment(text: string, ways = WAYS): { moment: Moment } | undefined {
  for (const [way, order] of ways) {
    const found = way.exec(text);
    if (!found) continue;
    const [year, month, day] = order.map((n) => {
      const name = [SHORT, LONG].map((names) => names.indexOf(found[n].toLowerCase()) + 1).find(Boolean);
      return name ?? Number(found[n]);
    });
    const [hour, minute, second] = found.slice(4, 7).map((n) => Number(n ?? 0));
    const last = new Date(0);
    last.setUTCFullYear(year, month, 0);
    if (!(month >= 1 && month <= 12 && day >= 1 && day <= last.getUTCDate())) continue;
    if (hour > 23 || minute > 59 || second > 59) continue;
    const [, sign, h, m] = /([+-])(\d\d):(\d\d)/.exec(found[8] ?? '') ?? [];
    if (Number(h) > 23 || Number(m) > 59) continue;
    const off = sign ? Number(`${sign}1`) * (Number(h) * 60 + Number(m)) : 0;
    const rest = BigInt((hour || 0) * 3600 + (minute || 0) * 60 + (second || 0)) * SECOND + BigInt((found[7] ?? '').padEnd(9, '0'));
    return momentAt(year, month, day, off, rest);
  }
}
function momentOf(v: Value, ways = WAYS): Moment {
  if (isMoment(v)) return v.moment;
  if (typeof v !== 'string') return stop('wrong_type', `${shown(v)} isn't a moment.`);
  return (readMoment(v, ways) ?? stop('bad_value', `${shown(v)} isn't a moment. Write it like "2026-12-29" or "2026-12-29T18:00:00Z".`)).moment;
}
/** The part of a moment below its day. */
const inDay = ({ at, off }: Moment) => {
  const p = partsOf({ at, off });
  return BigInt(p.hour * 3600 + p.minute * 60 + p.second) * SECOND + p.rest;
};
function moved(m: Moment, amount: number, unit: Value) {
  const name = unitOf(unit);
  const p = partsOf(m);
  const months = name === 'month' ? 1 : name === 'year' ? 12 : 0;
  // Date can't go further than this
  if (Math.abs(amount) > 1e8 * 86_400) return stop('bad_value', "That's too far away.");
  if (name === 'day' || name === 'week') return momentAt(p.year, p.month, p.day + amount * (name === 'week' ? 7 : 1), m.off, inDay(m));
  if (months) return momentAt(p.year, p.month + amount * months, p.day, m.off, inDay(m));
  const length = UNITS.get(name) ?? noUnit(unit);
  return momentAt(p.year, p.month, p.day, m.off, inDay(m) + BigInt(amount) * length);
}
function startOf(m: Moment, unit: Value) {
  const name = unitOf(unit);
  const p = partsOf(m);
  if (name === 'year') return momentAt(p.year, 1, 1, m.off);
  if (name === 'month') return momentAt(p.year, p.month, 1, m.off);
  if (name === 'week') return momentAt(p.year, p.month, p.day - p.weekday, m.off);
  const length = (name !== 'second' && UNITS.get(name)) || noUnit(unit);
  const rest = inDay(m);
  return momentAt(p.year, p.month, p.day, m.off, rest - (rest % length));
}

/* ---------- its functions ---------- */

const SPACE = String.raw`[\t-\r \x85\xa0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]`;
const SPACES = new RegExp(`${SPACE}+`, 'g');
const IS_SPACE = new RegExp(SPACE);
/** From both ends, so a long row of spaces in the middle costs nothing. */
const trim = (text: string) => {
  let [from, to] = [0, text.length];
  while (from < to && IS_SPACE.test(text[from])) from++;
  while (to > from && IS_SPACE.test(text[to - 1])) to--;
  return text.slice(from, to);
};
/** One character becomes one other, or stays. These Greek ones have a large one, and the browser takes two for it. */
const upper = (text: string) =>
  [...text]
    .map((c) => {
      if (/[\u1f80-\u1f87\u1f90-\u1f97\u1fa0-\u1fa7]/.test(c)) return String.fromCharCode(c.charCodeAt(0) + 8);
      if (/[\u1fb3\u1fc3\u1ff3]/.test(c)) return String.fromCharCode(c.charCodeAt(0) + 9);
      return [...c.toUpperCase()].length > 1 ? c : c.toUpperCase();
    })
    .join('');
const lower = (text: string) => [...text].map((c) => [...c.toLowerCase()][0]).join('');
const long = (text: string) => {
  if (text.length > LONGEST) stop('limit_size', 'That text is longer than 16 MiB.');
  spendText(text);
  return text;
};
const isBlank = (v: Value) =>
  v === null || (typeof v === 'string' && !trim(v)) || (Array.isArray(v) && !v.length) || (v instanceof Map && !v.size);
const listOf = (v: Value) => (Array.isArray(v) ? v : stop('wrong_type', `${shown(v)} isn't a list.`));
const looseList = (v: Value) => (Array.isArray(v) ? v : []);
const slice = (text: string, from: number, to?: number) => [...text].slice(from, to).join('');
/** Numbers first, then texts, then moments, then the rest the way it was, and null at the end. */
const rank = (v: Value) => {
  if (v === null) return 4;
  return { bool: 0, int: 0, float: 0, string: 1, datetime: 2 }[typeOf(v)] ?? 3;
};
function sorted(a: Value, b: Value): number {
  const [x, y] = [rank(a), rank(b)];
  if (x !== y) return x - y;
  if (typeof a === 'string') return inOrder(a, b as string);
  if (isMoment(a)) return Number(a.moment.at - (b as typeof a).moment.at);
  if (x) return 0;
  // a whole number stays one, or two large ones would look the same
  const [m, n] = [a, b].map((v) => (typeof v === 'bigint' ? v : numberOf(v)));
  if (Number.isNaN(m) || Number.isNaN(n)) return Number(Number.isNaN(n)) - Number(Number.isNaN(m));
  return m < n ? -1 : Number(m > n);
}
/** With "desc" the other way round, and null still at the end. */
const sortedBy = (by: (v: Value) => Value, list: Value[], way: Value = null) => {
  const all = list.map((v) => ({ v, by: by(v) }));
  const turn = way === 'desc' ? -1 : 1;
  return all
    .sort((a, b) => sorted(a.by, b.by) * (rank(a.by) === 4 || rank(b.by) === 4 ? 1 : turn))
    .map(({ v }) => v);
};
const furthest = (values: Value[], turn: number): Value => {
  const [one] = values;
  if (values.length === 1 && !Array.isArray(one)) return one;
  const all = (values.length === 1 ? listOf(one) : values).filter((v) => v !== null);
  if (!all.length) return null;
  const [found] = all.reduce<Value[]>(([best], v) => [sorted(v, best) * turn > 0 ? v : best], [all[0]]);
  return typeof found === 'bigint' ? Number(found) : found;
};
const NUMBER = /^[+-]?(?:\d(?:_?\d)*(?:\.(?:\d(?:_?\d)*)?)?|\.\d(?:_?\d)*)(?:[eE][+-]?\d+)?$/;
function floatIn(text: string) {
  if (/^nan$/i.test(text)) return NaN;
  const endless = /^([+-]?)inf(?:inity)?$/i.exec(text);
  if (endless) return Number(`${endless[1]}Infinity`);
  const [, less, start, rest = '', power] = /^([+-]?)0x(?=\.?[\da-f])([\da-f]*)(?:\.([\da-f]*))?p([+-]?\d+)$/i.exec(text) ?? [];
  if (power) return Number(`${less}1`) * parseInt(start + rest, 16) * 2 ** (Number(power) - rest.length * 4);
  if (!NUMBER.test(text)) return stop('bad_value', `${shown(text)} isn't a number.`);
  const n = Number(text.replaceAll('_', ''));
  return Number.isFinite(n) ? n : stop('bad_value', `${text} is too large.`);
}
const cut = (n: number) => (Number.isFinite(n) ? whole(BigInt(Math.trunc(n))) : stop('overflow', `${floatText(n)} isn't a whole number.`));

type Call = (fn: Value, ...args: Value[]) => Value;
type Built = (this: { call: Call; now: Moment }, ...args: Value[]) => Value;
const date =
  (part: 'year' | 'month' | 'day' | 'hour' | 'weekday'): Built =>
  (m) =>
    BigInt(partsOf(momentOf(m))[part]);
const total = (list: Value[]) => list.reduce((sum: number, v) => sum + numberOf(v), 0);
const rounded = (n: Value, digits: Value = 0n) => {
  const by = 10 ** wholeOf(digits);
  const up = numberOf(n) * by;
  // so large that it has nothing after the point, and dividing would only make it a bit off
  if (by > 1 && by < Infinity && Math.abs(up) >= 2 ** 52) return numberOf(n);
  return (Math.sign(up) * Math.round(Math.abs(up))) / by;
};
const BUILT: Record<string, Built> = {
  to_string: (v) => textOf(v),
  as_string: (v) => textOf(v),
  as_int: (v) => {
    if (typeof v === 'bigint') return v;
    if (typeof v !== 'string') return cut(numberOf(v));
    return /^[+-]?\d+$/.test(v) ? whole(BigInt(v.replace('+', ''))) : cut(floatIn(v));
  },
  as_float: (v) => (typeof v === 'string' ? floatIn(v) : numberOf(v)),
  as_bool: (v) => isTrue(v),
  as_datetime: (v, format) => {
    if (format !== undefined) throw new Later('as_datetime with a format');
    return { moment: momentOf(v, WAYS.slice(0, 2)) };
  },
  type_of: (v) => typeOf(v),
  is_null: (v) => v === null,
  is_blank: (v) => isBlank(v),
  is_number: (v) => typeof v === 'bigint' || (typeof v === 'number' && !Number.isNaN(v)),
  coalesce: (...all) => all.find((v) => v !== null) ?? null,
  default: (v, other) => (isBlank(v) ? other : v),
  len: (v) => {
    if (v === null) return 0n;
    if (typeof v === 'string') return BigInt([...v].length);
    if (Array.isArray(v)) return BigInt(v.length);
    return v instanceof Map ? BigInt(v.size) : stop('wrong_type', `${shown(v)} has no length.`);
  },
  abs: (v) => {
    if (typeof v !== 'bigint') return Math.abs(numberOf(v));
    return v < -LARGEST ? -Number(v) : v < 0n ? -v : v;
  },
  round: (v, digits) => rounded(v, digits),
  floor: (v) => Math.floor(numberOf(v)),
  ceil: (v) => Math.ceil(numberOf(v)),
  now() {
    return { moment: this.now };
  },
  today() {
    return startOf(this.now, 'day');
  },
  random: () => Math.random(),
  random_int: (from, to) => {
    const [low, high] = [wholeOf(from), wholeOf(to)];
    return BigInt(low + Math.floor(Math.random() * Math.max(1, high - low + 1)));
  },
  upper: (v) => upper(textOf(v)),
  lower: (v) => lower(textOf(v)),
  capitalize: (v) => upper(slice(textOf(v), 0, 1)) + slice(textOf(v), 1),
  trim: (v) => trim(textOf(v)),
  normalize_space: (v) => trim(textOf(v).replace(SPACES, ' ')),
  truncate: (v, length, end = '...') => {
    const [text, most, more] = [textOf(v), wholeOf(length), textOf(end)];
    const { length: all } = [...text];
    if (all <= most) return text;
    return most <= 0 ? '' : slice(text, 0, Math.max(0, most - [...more].length)) + more;
  },
  replace: (v, old, to) => {
    const parts = textOf(v).split(textOf(old));
    if (textOf(old)) return long(parts.join(textOf(to)));
    return textOf(to) + [...textOf(v)].map((c) => c + textOf(to)).join('');
  },
  split: (v, at) => (textOf(at) ? textOf(v).split(textOf(at)) : [...textOf(v)]),
  join: (v, between) => (Array.isArray(v) ? long(v.map((x) => textOf(x)).join(textOf(between))) : textOf(v)),
  contains: (v, part) => (Array.isArray(v) ? v.some((x) => same(x, part)) : textOf(v).includes(textOf(part))),
  starts_with: (v, start) => textOf(v).startsWith(textOf(start)),
  ends_with: (v, end) => textOf(v).endsWith(textOf(end)),
  left: (v, n) => slice(textOf(v), 0, Math.max(0, wholeOf(n))),
  right: (v, n) => (wholeOf(n) > 0 ? slice(textOf(v), -wholeOf(n)) : ''),
  count: (v) => {
    if (v === null) return 0n;
    return BigInt(Array.isArray(v) ? v.length : (v instanceof Map && v.size) || 1);
  },
  sum: (v) => (Array.isArray(v) ? total(v) : numberOf(v)),
  avg: (v) => total(looseList(v)) / (looseList(v).length || 1),
  min: (...all) => furthest(all, -1),
  max: (...all) => furthest(all, 1),
  range: (a, b) => {
    const [from, to] = b === undefined ? [0, wholeOf(a)] : [wholeOf(a), wholeOf(b)];
    const length = Math.max(0, to - from);
    if (length > LONGEST_LIST) stop('limit_size', 'That list is longer than 10 million entries.');
    spend(length);
    return Array.from({ length }, (_, i) => BigInt(from + i));
  },
  first: (v) => looseList(v)[0] ?? null,
  last: (v) => looseList(v).at(-1) ?? null,
  reverse: (v) => listOf(v).toReversed(),
  includes: (v, one) => looseList(v).some((x) => same(x, one)),
  unique: (v) => {
    const found = new Map<string | Lambda, Value>();
    for (const x of listOf(v)) {
      const key = keyOf(x);
      if (!found.has(key)) found.set(key, x);
    }
    return [...found.values()];
  },
  sort: (v, way) => sortedBy((x) => x, listOf(v), way),
  sort_by(v, by, way) {
    const from = (x: Value) => (typeof by !== 'string' ? this.call(by, x) : x instanceof Map ? (x.get(by) ?? null) : null);
    return sortedBy(from, listOf(v), way);
  },
  map(v, fn) {
    return listOf(v).map((x) => this.call(fn, x));
  },
  filter(v, fn) {
    return listOf(v).filter((x) => isTrue(this.call(fn, x)));
  },
  find(v, fn) {
    return looseList(v).find((x) => isTrue(this.call(fn, x))) ?? null;
  },
  some(v, fn) {
    return looseList(v).some((x) => isTrue(this.call(fn, x)));
  },
  every(v, fn) {
    return Array.isArray(v) && v.every((x) => isTrue(this.call(fn, x)));
  },
  count_where(v, fn) {
    return BigInt(looseList(v).filter((x) => isTrue(this.call(fn, x))).length);
  },
  sum_by(v, fn) {
    return total(listOf(v).map((x) => this.call(fn, x)));
  },
  keys: (v) => (v instanceof Map ? keysOf(v) : []),
  values: (v) => (v instanceof Map ? keysOf(v).map((k) => v.get(k)!) : []),
  has_key: (v, key) => v instanceof Map && v.has(textOf(key)),
  diff: (from, to, unit) => {
    const [a, b] = [momentOf(from), momentOf(to)];
    return (b.at - a.at) / (UNITS.get(unitOf(unit)) ?? noUnit(unit));
  },
  dt_add: (m, amount, unit) => moved(momentOf(m), wholeOf(amount), unit),
  dt_subtract: (m, amount, unit) => moved(momentOf(m), -wholeOf(amount), unit),
  start_of: (m, unit) => startOf(momentOf(m), unit),
  is_before: (a, b) => momentOf(a).at < momentOf(b).at,
  is_after: (a, b) => momentOf(a).at > momentOf(b).at,
  is_business_day: (m) => partsOf(momentOf(m)).weekday % 6 > 0,
  year: date('year'),
  month: date('month'),
  day: date('day'),
  hour: date('hour'),
  day_of_week: date('weekday'),
};
const NAMES = new Map(
  [...BUILT_IN.values()].flatMap(({ name, also = [] }) => [name, ...also].map((n): [string, string] => [n, name])),
);
/** The functions this example can run. The specification has more. */
export const RUNS = new Set([...NAMES].flatMap(([name, real]) => (real in BUILT ? [name] : [])));

/* ---------- running it ---------- */

const compared = (op: string, a: Value, b: Value) => {
  const kind = rank(a);
  const fits = kind === rank(b) && kind < 3 && typeof a !== 'boolean' && typeof b !== 'boolean';
  if (!fits) return stop('not_comparable', `${shown(a)} and ${shown(b)} have no order.`);
  // NaN is neither
  if (Number.isNaN(a) || Number.isNaN(b)) return false;
  const by = sorted(a, b);
  return { '<': by < 0, '<=': by <= 0, '>': by > 0 }[op] ?? by >= 0;
};
const counted = (op: string, a: Value, b: Value): Value => {
  if (op === '+' && (typeof a === 'string' || typeof b === 'string')) return long(textOf(a) + textOf(b));
  const divides = op === '/' || op === '%';
  if (divides && numberOf(b) === 0) return stop('divide_by_zero', "You can't divide by zero.");
  if (typeof a === 'bigint' && typeof b === 'bigint')
    return whole(op === '+' ? a + b : op === '-' ? a - b : op === '*' ? a * b : op === '/' ? a / b : a % b);
  const [x, y] = [numberOf(a), numberOf(b)];
  return op === '+' ? x + y : op === '-' ? x - y : op === '*' ? x * y : op === '/' ? x / y : x % y;
};
function inIt(a: Value, b: Value) {
  if (b instanceof Map) return !isLambda(a) && b.has(textOf(a));
  return looseList(b).some((v) => same(v, a));
}
function entryOf(of: Value, index: Value): Value {
  if (Array.isArray(of)) {
    if (typeof index !== 'bigint' && typeof index !== 'number') return stop('wrong_index', `${shown(index)} isn't a place in a list.`);
    if (!Number.isInteger(Number(index))) return stop('wrong_index', `${shown(index)} isn't a whole number.`);
    return of[Number(index)] ?? null;
  }
  if (!(of instanceof Map)) return stop('not_indexable', `${shown(of)} has no entries.`);
  return of.get(textOf(index)) ?? null;
}

/** The nodes of a line, one for each part of a row of pipes. */
function rowOf(node: Node): Node[] {
  const row = [node];
  while (row[0].pipe) row.unshift(row[0].pipe.after);
  return row;
}
/** A function whose values are kept while it runs. */
type Watch = { fn: Fn; text: string; nodes: Set<Node>; values: Map<Node, Value>; /** It's in one of the lines. */ isIn: boolean };

/** Works out a value. `yours` are your own functions, and `now` is the same all the way through. */
export function valueOf(
  node: Node,
  yours: Map<string, Fn>,
  now: number,
  names: Scope = new Map(),
  watch?: Watch,
): Value {
  steps = 0;
  let deep = 0;
  const inside = <T>(run: () => T): T => {
    if (++deep > DEEPEST) stop('limit_depth', "These calls are more than 500 deep in each other, and that's where this example stops.");
    const found = run();
    deep--;
    return found;
  };
  const call: Call = (fn, ...args) => {
    if (!isLambda(fn)) return stop('not_a_function', `${shown(fn)} isn't a lambda.`);
    const { takes, gives, scope } = fn.lambda;
    return inside(() => visit(gives, new Map([...scope, ...takes.map((t, i): [string, Value | undefined] => [t, args[i]])])));
  };
  const self = { call, now: { at: BigInt(now) * 1_000_000n, off: 0 } };
  /** Gives a value its name. A lambda can then be called by it. */
  const named = (scope: Scope, name: string, value: Value) => {
    if (!isLambda(value)) return scope.set(name, value);
    const lambda: Lambda = { ...value.lambda, name };
    lambda.scope = new Map(lambda.scope).set(name, { lambda });
    return scope.set(name, { lambda });
  };
  const run = (fn: Fn, args: Value[]) => {
    const { params, lines } = fn;
    // the last time it's called counts, and nothing stays of the one before
    if (fn === watch?.fn) watch.values.clear();
    const scope: Scope = new Map(params.map((p) => [p.name, undefined]));
    params.forEach((p, i) => scope.set(p.name, i < args.length ? args[i] : p.start ? visit(p.start, scope) : null));
    if (fn === watch?.fn) watch.isIn = true;
    let last: Value = null;
    for (const { name, value, ends } of lines) {
      const found = visit(value, scope);
      if (name) named(scope, name.word, found);
      last = name ? null : found;
      if (ends) break;
    }
    if (fn === watch?.fn) watch.isIn = false;
    return last;
  };
  /** What to do with each kind of node. They're apart, so that calls deep in each other take less room. */
  const visits: { [K in Node['kind']]: (node: Extract<Node, { kind: K }>, scope: Scope) => Value } = {
    value: (n) => n.value,
    text: (n, scope) => long(n.parts.map((p) => (typeof p === 'string' ? p : textOf(visit(p, scope)))).join('')),
    name({ name }, scope) {
      const found = scope.get(name);
      return found === undefined ? stop('undefined_var', `${name} has no value here.`) : found;
    },
    call(n, scope) {
      const args = n.args.map((a) => visit(a, scope));
      const own = scope.get(n.name);
      if (own && isLambda(own) && own.lambda.name === n.name) return call(own, ...args);
      const mine = yours.get(n.name);
      return mine ? inside(() => run(mine, args)) : built(n.name, args);
    },
    into: (n, scope) => {
      const value = visit(n.value, scope);
      return call(visit(n.fn, scope), value);
    },
    list: (n, scope) => n.items.map((item) => visit(item, scope)),
    object: (n, scope) => new Map(n.entries.map(([key, value]) => [key, visit(value, scope)])),
    if: (n, scope) => (isTrue(visit(n.test, scope)) ? visit(n.yes, scope) : n.no ? visit(n.no, scope) : null),
    lambda: ({ takes, gives }, scope) => ({ lambda: { takes, gives, scope: new Map(scope) } }),
    let: (n, scope) => visit(n.then, named(new Map(scope), n.name, visit(n.value, scope))),
    not: (n, scope) => !isTrue(visit(n.of, scope)),
    minus(n, scope) {
      const value = visit(n.of, scope);
      return typeof value === 'bigint' ? whole(-value) : -numberOf(value);
    },
    field(n, scope) {
      const of = visit(n.of, scope);
      if (of === null && n.maybe) return null;
      if (of === null) return stop('no_field', `There's no ${n.name}, because what it's on is null. With ?. you get null then.`);
      if (!(of instanceof Map)) return stop('no_field', `${shown(of)} has no fields, so there's no ${n.name}.`);
      return of.get(n.name) ?? null;
    },
    index(n, scope) {
      const of = visit(n.of, scope);
      return of === null && n.maybe ? null : entryOf(of, visit(n.index, scope));
    },
    two({ op, left, right }, scope) {
      const a = visit(left, scope);
      if (op === 'and') return isTrue(a) && isTrue(visit(right, scope));
      if (op === 'or') return isTrue(a) || isTrue(visit(right, scope));
      if (op === '??') return a ?? visit(right, scope);
      const b = visit(right, scope);
      if (op === '++') return long(textOf(a) + textOf(b));
      if (op === '==' || op === '!=') return same(a, b) === (op === '==');
      if (op === 'in') return inIt(a, b);
      return /[<>]/.test(op) ? compared(op, a, b) : counted(op, a, b);
    },
  };
  const visit = (node: Node, scope: Scope): Value => {
    spend(1);
    const found = (visits[node.kind] as (node: Node, scope: Scope) => Value)(node, scope);
    if (watch?.nodes.has(node)) watch.values.set(node, found);
    return found;
  };
  const built = (name: string, args: Value[]) => {
    const found = BUILT[NAMES.get(name)!];
    if (!found) throw new Later(name);
    // a function that goes through a list takes a step for each of its entries
    for (const arg of args) {
      if (Array.isArray(arg)) spend(arg.length);
      if (typeof arg === 'string') spendText(arg);
    }
    return found.apply(self, args);
  };
  try {
    return visit(node, names);
  } catch (e) {
    // large functions fill the browser's room before that
    if (e instanceof RangeError) return stop('limit_depth', TOO_DEEP);
    throw e;
  }
}
const TOO_DEEP = 'This is too deep in itself for this example.';

/** The beginning of a value, however large it is and whatever is in it. The page has no room for more. */
const FEW = 12;
const LETTERS = 200;
/** For all steps together, and for one of them. */
const ROOM = 100_000;
const MOST_ROOM = 1000;
const LEAST_ROOM = 60;
function glimpse(v: Value, lengths: Map<string, number>, most: number): Pick<Step, 'gives' | 'long'> {
  let room = most;
  /** Whether the last one it wrote is shorter than it was. The whole value comes last. */
  let isShort = false;
  const cut = (text: string) => {
    let start = '';
    let letters = Math.min(LETTERS, most);
    isShort = false;
    for (const letter of text) {
      // the way it's written, a new line takes two
      letters -= [...quoted(letter)].length - 2;
      isShort = letters < 0;
      if (isShort) break;
      start += letter;
    }
    return isShort ? `${quoted(start).slice(0, -1)}..."` : quoted(start);
  };
  const word = (key: string) => {
    const start = cut(key);
    return isShort ? start : keyText(key);
  };
  /** The first few of these, as long as there's room. */
  const few = <T>(all: Iterable<T>, size: number, read: (one: T) => string) => {
    const texts: string[] = [];
    for (const one of all) {
      if (texts.length === FEW || room <= 0) break;
      texts.push(read(one));
    }
    isShort = texts.length < size;
    return [...texts, ...(isShort ? ['...'] : [])].join(', ');
  };
  const start = (v: Value): string => {
    // the brackets count on the way in, so one that's deep in itself ends too
    room -= 2;
    if (Array.isArray(v)) return `[${few(v, v.length, start)}]`;
    // sorting a large one takes too long to do it for every step, and by code point takes steps
    if (v instanceof Map) return `{${few(v.size > 1000 ? v.keys() : [...v.keys()].sort(), v.size, (k) => entry(word(k), v.get(k)!))}}`;
    const text = typeof v === 'string' ? cut(v) : shown(v);
    room -= text.length;
    return text;
  };
  const entry = (key: string, v: Value) => {
    room -= key.length;
    return `${key}: ${start(v)}`;
  };
  steps = 0;
  const gives = start(v);
  if (!isShort) return { gives };
  if (typeof v !== 'string') return { gives, long: Array.isArray(v) ? v.length : (v as Map<string, Value>).size };
  // the same long text can come by in every step
  if (!lengths.has(v)) lengths.set(v, [...v].length);
  return { gives, long: lengths.get(v) };
}
/** Whether two values are the same, and nothing when they're too large or too deep to tell. */
function tell(a: Value, b: Value, exactly = false) {
  try {
    // 0.0 and -0.0 are equal, and written differently
    return Object.is(a, b) || same(a, b, exactly);
  } catch {
    return undefined;
  }
}
/** What each part of a function made of the value, as far as it got. */
function stepsOf({ fn, text, values, isIn }: Watch): Step[] {
  /** The lambdas it gives a name. */
  const own = new Set<string>();
  const lengths = new Map<string, number>();
  const rows = fn.lines.map(({ value }) => rowOf(value));
  const room = Math.max(LEAST_ROOM, Math.min(MOST_ROOM, ROOM / rows.flat().length));
  const all = fn.lines.flatMap(({ name, value, whole }, n) => {
    const row = rows[n].map((node, i, row) => {
      const { at, length } = node.pipe ?? row[1]?.pipe!.before ?? whole;
      const found = values.get(node);
      return {
        was: node.pipe && values.get(node.pipe.after),
        found,
        step: {
          text: text.slice(at, at + length).replace(/\n\s*/g, '\n'),
          ...(name && i === row.length - 1 && { name: name.word }),
          ...(node.pipe && node.kind === 'call' && !own.has(node.name) && { by: node.name }),
          ...(found !== undefined && glimpse(found, lengths, room)),
        } as Step,
      };
    });
    if (name && isLambda(values.get(value) ?? null)) own.add(name.word);
    return row;
  });
  const first = isIn ? all.findIndex(({ found }) => found === undefined) : -1;
  // comparing them counts for all steps together, or a long function would hold up the page
  return all.map(({ was, found, step }, i) => {
    const isSame = was !== undefined && found !== undefined ? tell(was, found, true) : undefined;
    const { gives, long } = all[i - 1]?.step ?? {};
    return {
      ...step,
      ...(isSame && { stays: true }),
      ...(isSame === false && gives === step.gives && long === step.long && { further: true }),
      ...(i === first && { stopped: true }),
    };
  });
}
/** What came of a call, with the value itself if there is one. */
type Result = { outcome: Outcome; is?: Value };
/** Works out a value and says what came of it. With `seen`, and when it calls that function, also how that got there. */
export function resultOf(node: Node, yours: Map<string, Fn>, now: number, seen?: { fn: Fn; text: string }): Result {
  const nodes = new Set(seen?.fn.lines.flatMap((l) => rowOf(l.value)));
  const watch: Watch | undefined = seen && { ...seen, nodes, values: new Map(), isIn: false };
  const result = found(node, yours, now, watch);
  return watch && (watch.isIn || watch.values.size) ? { ...result, outcome: { ...result.outcome, steps: stepsOf(watch) } } : result;
}
function found(node: Node, yours: Map<string, Fn>, now: number, watch?: Watch): Result {
  try {
    const is = valueOf(node, yours, now, undefined, watch);
    return { is, outcome: { value: shown(is), type: typeOf(is) } };
  } catch (e) {
    if (e instanceof Later) return { outcome: { why: `This example can't run ${e.message}. ${LATER_ON}`, kind: 'later' } };
    if (e instanceof Stopped) return { outcome: { why: e.message, kind: 'stopped' } };
    // it was made, and there's no way to write it down
    if (e instanceof RangeError) return { outcome: { why: TOO_DEEP, kind: 'stopped' } };
    throw e;
  }
}
/** as_float("nan") is only written the same. */
export function agree(a: Result, b: Result) {
  if (a.is === undefined || b.is === undefined) return false;
  steps = 0;
  return tell(a.is, b.is) || a.outcome.value === b.outcome.value;
}
/** Whether a call gives what it should, and what it gave. */
export function checkOf(call: Node, gives: Node, yours: Map<string, Fn>, now: number): Checked {
  const [gave, should] = [resultOf(call, yours, now), resultOf(gives, yours, now)];
  if (should.is === undefined) return { right: false, gave: should.outcome };
  return { right: agree(gave, should), gave: gave.outcome };
}
