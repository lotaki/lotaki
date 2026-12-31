import { clockAt, dateAfter, instants, shifted } from './clock';

/*
 * Cron with five fields: minute, hour, day of the month, month and day of the week. It takes what every
 * crontab takes: *, lists, ranges, steps, the names of months and days, and words such as @daily.
 */

const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
const WEEKDAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
const SHORT = (names: string[]) => names.map((n) => n.slice(0, 3).toLowerCase());

type Part = { name: string; from: number; to: number; names?: string[] };
const PARTS: Part[] = [
  { name: 'minute', from: 0, to: 59 },
  { name: 'hour', from: 0, to: 23 },
  { name: 'day of the month', from: 1, to: 31 },
  { name: 'month', from: 1, to: 12, names: SHORT(MONTHS) },
  // Sunday is 0, and 7 as well
  { name: 'day of the week', from: 0, to: 7, names: SHORT(WEEKDAYS) },
];
const WORDS = new Map(Object.entries({
  '@hourly': '0 * * * *',
  '@daily': '0 0 * * *',
  '@midnight': '0 0 * * *',
  '@weekly': '0 0 * * 0',
  '@monthly': '0 0 1 * *',
  '@yearly': '0 0 1 1 *',
  '@annually': '0 0 1 1 *',
}));

/** What a field allows. `any` when that's everything, `star` when it starts with one, and `step` for one like *\/15. */
type Allowed = { on: number[]; any: boolean; star: boolean; step?: number };
export type Cron = { minute: Allowed; hour: Allowed; day: Allowed; month: Allowed; weekday: Allowed };
export type Read = { cron: Cron; why?: undefined } | { cron?: undefined; why: string };

class Wrong extends Error {}

function numberIn(text: string, { name, from, to, names }: Part) {
  const at = names?.indexOf(text.toLowerCase()) ?? -1;
  if (at >= 0) return at + from;
  if (!/^\d+$/.test(text)) throw new Wrong(`“${text}” isn't a ${name}.`);
  const n = Number(text);
  if (n < from || n > to) throw new Wrong(`The ${name} goes from ${from} to ${to}, and ${n} isn't in there.`);
  return n;
}

function fieldOf(text: string, part: Part): Allowed {
  const on = new Set<number>();
  for (const piece of text.split(',')) {
    const [range, step, ...more] = piece.split('/');
    if (!range || step === '' || more.length) throw new Wrong(`“${text}” isn't a ${part.name}.`);
    const by = Number(step ?? 1);
    if (!/^\d+$/.test(step ?? '1') || by < 1) throw new Wrong(`The step after the / is a whole number from 1, and “${step}” isn't.`);
    const ends = range === '*' ? [part.from, part.to] : range.split('-').map((n) => numberIn(n, part));
    if (ends.length > 2) throw new Wrong(`“${range}” isn't a range. Write one like 1-5.`);
    // a step after one number goes on to the end
    const [first, last = step === undefined ? ends[0] : part.to] = ends;
    if (last < first) throw new Wrong(`“${range}” goes backwards. Write the lower one first.`);
    for (let n = first; n <= last; n += by) on.add(part.to === 7 ? n % 7 : n);
  }
  const step = Number(/^\*\/(\d+)$/.exec(text)?.[1] ?? 1);
  return { on: [...on].sort((a, b) => a - b), any: text === '*' || text === '*/1', star: text.startsWith('*'), ...(step > 1 && { step }) };
}

/** Reads an expression, or says in a sentence what's wrong with it. */
export function readCron(text: string): Read {
  const typed = text.trim();
  const fields = (WORDS.get(typed.toLowerCase()) ?? typed).split(/\s+/);
  if (typed.startsWith('@') && fields.length === 1)
    return { why: `“${typed}” isn't one of the words. They are ${[...WORDS.keys()].join(', ')}.` };
  if (fields.length !== 5)
    return {
      why: typed
        ? `It has ${fields.length} ${fields.length === 1 ? 'part' : 'parts'}, and it needs 5: minute, hour, day of the month, month, day of the week.`
        : 'Write 5 parts: minute, hour, day of the month, month, day of the week.',
    };
  try {
    const [minute, hour, day, month, weekday] = fields.map((f, i) => fieldOf(f, PARTS[i]));
    const cron = { minute, hour, day, month, weekday };
    // the longest February there is, so the 29th counts
    const comes = month.on.some((m) => day.on.some((d) => d <= new Date(Date.UTC(2028, m, 0)).getUTCDate()));
    if (!comes && weekday.star) return { why: 'That day never comes, so it would never run.' };
    return { cron };
  } catch (e) {
    return { why: (e as Wrong).message };
  }
}

/* ---------- when it's next ---------- */

/**
 * With a day of the month and a day of the week, either is enough. That's how cron has always done it, and
 * also that both have to fit once one of them starts with a star.
 */
const isDay = ({ day, month, weekday }: Cron, [y, m, d]: [number, number, number]) => {
  if (!month.on.includes(m)) return false;
  const onDay = day.on.includes(d);
  const onWeekday = weekday.on.includes(new Date(Date.UTC(y, m - 1, d)).getUTCDay());
  if (day.star || weekday.star) return onDay && onWeekday;
  return onDay || onWeekday;
};

/** A leap day on a certain weekday can be this far away. */
const FAR = 366 * 41;

/**
 * The next times after a moment. A clock that goes forward skips an hour: what was in it runs just as much
 * later. One that goes back has an hour twice: a set hour runs in the first one, and "every hour" in both.
 */
export function nextOf(cron: Cron, zone: string, after: number, count: number): number[] {
  const { year, month, day } = clockAt(after, zone);
  const found: number[] = [];
  for (let n = 0; n < FAR && found.length < count; n++) {
    const date = dateAfter([year, month, day], n);
    if (!isDay(cron, date)) continue;
    const walls = cron.hour.on.flatMap((hour) => cron.minute.on.map((minute): Parameters<typeof instants>[0] => [...date, hour, minute]));
    const all = walls.flatMap((wall) => {
      const there = instants(wall, zone);
      return cron.hour.any ? there : (there[0] ?? shifted(wall, zone));
    });
    // two that end up at the same moment are one run
    found.push(...[...new Set(all)].filter((t) => t > after).sort((a, b) => a - b));
  }
  return found.slice(0, count);
}

/* ---------- in words ---------- */

const two = (n: number) => String(n).padStart(2, '0');
const list = (all: string[]) => (all.length < 2 ? all.join('') : `${all.slice(0, -1).join(', ')} and ${all.at(-1)}`);
const nth = (n: number) => `${n}${n > 10 && n < 14 ? 'th' : (['th', 'st', 'nd', 'rd'][n % 10] ?? 'th')}`;
/** Three or more in a row, as the first and the last. */
const inRow = (on: number[]) => on.length > 2 && on.at(-1)! - on[0] === on.length - 1;

function timeWords({ minute, hour }: Cron) {
  const single = minute.on.length === 1;
  const past = single && !minute.on[0] ? 'on the hour' : `at ${list(minute.on.map(String))} ${single && minute.on[0] === 1 ? 'minute' : 'minutes'} past`;
  // one that doesn't fit into an hour starts again at every full one, so it isn't "every 45 minutes"
  const often = minute.any ? 'Every minute' : minute.step && 60 % minute.step === 0 ? `Every ${minute.step} minutes` : '';
  if (hour.any) return often || `Every hour ${past}`;
  if (hour.step && 24 % hour.step === 0)
    return often ? `${often} in every ${nth(hour.step)} hour from midnight` : `Every ${hour.step} hours from midnight, ${past}`;
  if (!often && minute.on.length * hour.on.length <= 6)
    return `At ${list(hour.on.flatMap((h) => minute.on.map((m) => `${two(h)}:${two(m)}`)))}`;
  const hours = inRow(hour.on) ? `from ${two(hour.on[0])}:${two(minute.on[0])} to ${two(hour.on.at(-1)!)}:${two(minute.on.at(-1)!)}` : `in the hours of ${list(hour.on.map(two))}`;
  return often ? `${often} ${hours}` : `Every hour ${past}, ${hours},`;
}

function dayWords({ day, weekday, month }: Cron) {
  const on = weekday.on.join();
  const weekdays =
    on === '1,2,3,4,5'
      ? 'on weekdays'
      : on === '0,6'
        ? 'at weekends'
        : inRow(weekday.on)
          ? `from ${WEEKDAYS[weekday.on[0]]} to ${WEEKDAYS[weekday.on.at(-1)!]}`
          : // the week starts on Monday
            `on ${list(weekday.on.toSorted((a, b) => ((a + 6) % 7) - ((b + 6) % 7)).map((d) => `${WEEKDAYS[d]}s`))}`;
  const days = day.step ? `on every ${nth(day.step)} day from the 1st` : `on the ${inRow(day.on) ? `${nth(day.on[0])} to the ${nth(day.on.at(-1)!)}` : list(day.on.map(nth))}`;
  const which = day.any ? (weekday.any ? '' : weekdays) : days;
  const months = month.any ? (day.any ? '' : 'of every month') : `${day.any && !weekday.any ? 'in' : day.any ? 'every day in' : 'of'} ${list(month.on.map((m) => MONTHS[m - 1]))}`;
  if (!day.any && !weekday.any)
    return `${days} ${months}, ${day.star || weekday.star ? 'but only' : 'and also'} ${weekdays}${month.any ? '' : ' then'}`;
  return [which, months].filter(Boolean).join(' ');
}

/** What it means: "At 06:00 on weekdays". */
export function cronWords(cron: Cron) {
  const time = timeWords(cron);
  const days = dayWords(cron);
  if (days) return `${time} ${days}`;
  return time.startsWith('At ') ? `${time} every day` : time.replace(/,$/, '');
}
