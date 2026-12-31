/* Moments, and what a clock on the wall shows then in a time zone. Plain numbers, so nothing depends on where you are. */

type Day = [year: number, month: number, day: number];
type Wall = [...Day, hour: number, minute: number];

const MINUTE = 60_000;
const DAY = 1440 * MINUTE;

const formats = new Map<string, Intl.DateTimeFormat>();
const formatFor = (zone: string) => {
  if (!formats.has(zone))
    formats.set(
      zone,
      new Intl.DateTimeFormat('en-GB', {
        timeZone: zone,
        hourCycle: 'h23',
        ...{ year: 'numeric', month: 'numeric', day: 'numeric', hour: 'numeric', minute: 'numeric', second: 'numeric' },
      }),
    );
  return formats.get(zone)!;
};

/** What the clock shows at a moment. */
export function clockAt(at: number, zone: string) {
  const parts = Object.fromEntries(formatFor(zone).formatToParts(at).map((p) => [p.type, Number(p.value)]));
  const { year, month, day, hour, minute, second } = parts;
  return { year, month, day, hour, minute, second };
}
const asIfUtc = ([y, m, d, h, min]: Wall) => Date.UTC(y, m - 1, d, h, min);
/** How far the clock is ahead of UTC at a moment. */
const ahead = (at: number, zone: string) => {
  const { year, month, day, hour, minute, second } = clockAt(at, zone);
  return Date.UTC(year, month - 1, day, hour, minute, second) - Math.floor(at / 1000) * 1000;
};
/** How far it was ahead a day before, and will be a day after. They're only different around a change. */
const around = (wall: Wall, zone: string) => [-DAY, DAY].map((by) => ahead(asIfUtc(wall) + by, zone));

/** The moments when the clock shows this: usually one, two when it goes back, and none when it skips it. */
export function instants(wall: Wall, zone: string): number[] {
  const at = asIfUtc(wall);
  return [...new Set(around(wall, zone))].map((by) => at - by).filter((t) => t + ahead(t, zone) === at).sort((a, b) => a - b);
}
/** For a time the clock skips: as much later as it skipped. */
export const shifted = (wall: Wall, zone: string) => asIfUtc(wall) - around(wall, zone)[0];

export const dateAfter = ([y, m, d]: Day, days: number): Day => {
  const next = new Date(Date.UTC(y, m - 1, d + days));
  return [next.getUTCFullYear(), next.getUTCMonth() + 1, next.getUTCDate()];
};

/* ---------- in words ---------- */

const two = (n: number) => String(n).padStart(2, '0');
const dayNumber = (at: number, zone: string) => {
  const { year, month, day } = clockAt(at, zone);
  return Date.UTC(year, month - 1, day) / DAY;
};
/** "Today at 18:30", "Tomorrow at 06:00" or "Mon 4 January at 06:00". */
export function whenWords(at: number, zone: string, now: number) {
  const { year, hour, minute } = clockAt(at, zone);
  const days = dayNumber(at, zone) - dayNumber(now, zone);
  const near = { '-1': 'Yesterday', 0: 'Today', 1: 'Tomorrow' }[days];
  const far = () =>
    new Date(at).toLocaleDateString('en-GB', {
      timeZone: zone,
      weekday: 'short',
      day: 'numeric',
      month: 'long',
      ...(year !== clockAt(now, zone).year && Math.abs(days) > 180 && { year: 'numeric' }),
    });
  return `${near ?? far()} at ${two(hour)}:${two(minute)}`;
}

/** Each with how many of it make one of the next. */
const UNITS: [name: string, ms: number, most: number][] = [
  ['second', 1000, 60],
  ['minute', MINUTE, 60],
  ['hour', 60 * MINUTE, 24],
  ['day', DAY, Infinity],
];
/** How long something is, as its largest unit: "3 hours". */
export function span(ms: number) {
  const [name, size] = UNITS.find(([, size, most]) => Math.round(ms / size) < most)!;
  const n = Math.round(ms / size);
  return `${n} ${name}${n === 1 ? '' : 's'}`;
}
/** "In 12 minutes", or "3 hours ago". */
export const fromNow = (at: number, now: number) => {
  if (Math.abs(at - now) < 1000) return 'Now';
  return at > now ? `In ${span(at - now)}` : `${span(now - at)} ago`;
};
/** How long a run took: "0.4 s", "42 s" or "3 min 10 s". */
export function took(ms: number) {
  if (ms < 1000) return `${Math.round(ms)} ms`;
  if (ms < 10_000) return `${(ms / 1000).toFixed(1)} s`;
  const seconds = Math.round(ms / 1000);
  return seconds < 60 ? `${seconds} s` : `${Math.floor(seconds / 60)} min ${seconds % 60} s`;
}
/** What a field for a date and a time holds, and the moment that is. */
export const fieldAt = (at: number, zone: string) => {
  const { year, month, day, hour, minute } = clockAt(at, zone);
  return `${year}-${two(month)}-${two(day)}T${two(hour)}:${two(minute)}`;
};
export function momentOf(field: string, zone: string) {
  const [, ...parts] = /^(\d{4})-(\d\d)-(\d\d)T(\d\d):(\d\d)/.exec(field) ?? [];
  if (!parts.length) return;
  const wall = parts.map(Number) as Wall;
  return instants(wall, zone)[0] ?? shifted(wall, zone);
}
