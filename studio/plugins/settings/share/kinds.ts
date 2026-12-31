import { num } from '@lotaki/studio';

/*
 * What a setting can be, and how a value is read, written out and checked. A value is always words, the way
 * the config file has it: "on", "90 days", "20 GB". The screens and the example data both use this.
 */

/** For a number, a time or a size without a limit. */
export const NONE = 'none';

type Range = {
  least?: string;
  most?: string;
  /** It may be left empty, and what that means. */
  none?: string;
};
export type Kind =
  | { type: 'switch' }
  | { type: 'choice'; options: { value: string; name: string }[] }
  /** A whole number, with what stands before and after it, such as a dollar sign. */
  | ({ type: 'number'; before?: string; after?: string } & Range)
  | ({ type: 'time' } & Range)
  | ({ type: 'size' } & Range)
  | { type: 'words'; letters: number };

/** How long an access log can be kept. */
export const KEEP = { type: 'time', least: '1 day', most: '10 years' } as const;

/** What the server says about a setting. */
export type Value = {
  is: string;
  default: string;
  /** Who changed it, and when. Without this it's the default. */
  by?: string;
  when?: string;
  /** What the server allows in every tenant. */
  least?: string;
  most?: string;
  /** Why nobody can change it in here, such as a config file that has it. */
  locked?: string;
  /** How much is used now, for something with a limit. */
  used?: string;
  /** For one that's set in lotaki.toml: the line that gives it this value. */
  line?: string;
};

const DAYS: Record<string, number> = {
  second: 1 / 86400,
  minute: 1 / 1440,
  hour: 1 / 24,
  day: 1,
  week: 7,
  month: 30,
  year: 365,
};
const BYTES: Record<string, number> = { KB: 1e3, MB: 1e6, GB: 1e9, TB: 1e12 };

/** Where a value stands among the others, so two can be compared. */
export function rank(kind: Kind, value: string): number {
  if (value === NONE) return Infinity;
  if (kind.type === 'switch') return Number(value === 'on');
  if (kind.type === 'choice') return kind.options.findIndex((o) => o.value === value);
  const [n, unit = ''] = value.split(' ');
  return Number(n) * (DAYS[unit.replace(/s$/, '')] ?? BYTES[unit] ?? 1);
}

/** A value the way a person reads it. */
export function phrase(kind: Kind, value: string): string {
  if (kind.type === 'switch') return value === 'on' ? 'On' : 'Off';
  if (kind.type === 'choice') return kind.options.find((o) => o.value === value)?.name ?? value;
  if (kind.type === 'words') return value;
  if (value === NONE) return kind.none ?? value;
  if (kind.type !== 'number') return value;
  return `${kind.before ?? ''}${num(Number(value))}${kind.after ? ` ${kind.after}` : ''}`;
}

type Read = { value: string } | { wrong: string };
/** What you type, and don't pick. */
export type Typed = Exclude<Kind, { type: 'switch' | 'choice' }>;

const readers: { [K in Typed['type']]: (typed: string, kind: Typed & { type: K }) => Read } = {
  words: (typed, { letters }) =>
    typed.length > letters ? { wrong: `At most ${letters} letters.` } : { value: typed },
  number(typed, { before = '', after = '' }) {
    const bare = typed.replace(before, '').replace(after, '').trim();
    // a comma is only for thousands, so 1,5 isn't taken for 15
    const digits = /^\d{1,3}(,\d{3})+$/.test(bare) ? bare.replaceAll(',', '') : bare;
    return /^\d{1,12}$/.test(digits)
      ? { value: String(Number(digits)) }
      : { wrong: 'Write a whole number, such as 250.' };
  },
  time(typed) {
    const [, n, unit] = typed.match(/^(\d{1,6})\s*(second|minute|hour|day|week|month|year)s?$/i) ?? [];
    if (!unit) return { wrong: 'Write it as 90 days, 6 months or 1 year.' };
    return { value: `${Number(n)} ${unit.toLowerCase()}${Number(n) === 1 ? '' : 's'}` };
  },
  size(typed) {
    const [, n, unit] = typed.match(/^(\d{1,6}(?:\.\d{1,3})?)\s*(KB|MB|GB|TB)$/i) ?? [];
    if (!unit) return { wrong: 'Write it as 500 MB, 20 GB or 1.5 TB.' };
    return { value: `${Number(n)} ${unit.toUpperCase()}` };
  },
};

/** Turns what you typed into a value, or says how to write it. */
export function read(kind: Typed, typed: string): Read {
  const words = typed.trim();
  if (words) return readers[kind.type](words, kind as never);
  return kind.type !== 'words' && kind.none ? { value: NONE } : { wrong: "This can't be empty." };
}

/** What you can pick from, when it's not something you type. */
export const choicesOf = (kind: Kind) =>
  kind.type === 'switch' ? ['off', 'on'] : kind.type === 'choice' ? kind.options.map((o) => o.value) : [];
export const isTyped = (kind: Kind): kind is Typed => !['switch', 'choice'].includes(kind.type);

const isValue = (kind: Kind, value: string) => {
  if (!isTyped(kind)) return choicesOf(kind).includes(value);
  const again = read(kind, value === NONE ? '' : value);
  return 'value' in again && again.value === value;
};

/** Why a setting can't have this value, or nothing. `server` is what the server allows. */
export function problem(kind: Kind, value: string, server: Pick<Value, 'least' | 'most'> = {}) {
  if (!isValue(kind, value)) return "That isn't a value it can have.";
  const at = rank(kind, value);
  const past = ({ least, most }: Range) =>
    least !== undefined && at < rank(kind, least)
      ? `At least ${phrase(kind, least)}`
      : most !== undefined && at > rank(kind, most) && `At most ${phrase(kind, most)}`;
  const here = past(server);
  if (here)
    return kind.type === 'switch' ? `It's ${phrase(kind, value === 'on' ? 'off' : 'on').toLowerCase()} for every tenant on this server.` : `${here} on this server.`;
  // without a limit there's nothing to compare
  const own = value !== NONE && 'least' in kind && past(kind);
  return own ? `${own}.` : undefined;
}
