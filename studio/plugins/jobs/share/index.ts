import { span } from './clock';
import { cronWords, nextOf, readCron } from './cron';

export * from './clock';
export * from './cron';

/** Units for a plain interval. */
export const UNITS = { minute: 60_000, hour: 3_600_000, day: 86_400_000 } as const;
export type Unit = keyof typeof UNITS;
/** The most of them there can be between two runs. */
export const MOST = 9999;

/** What starts a job. Moments are milliseconds since 1970. */
export type Starts =
  /** Changes in a table, in the order they were made. With `quiet` only once a row has been left alone for that long. */
  | { kind: 'change'; table: string; words: string; quiet?: number }
  | { kind: 'cron'; cron: string; zone: string }
  /** Counted from the moment it was made, so it's as long after a change of the clock as before. */
  | { kind: 'every'; each: number; unit: Unit; from: number };
export type Schedule = Exclude<Starts, { kind: 'change' }>;

/** Code that Lotaki runs by itself, with an identity of its own. */
export type Job = {
  id: string;
  about: string;
  /** The function it calls. One transaction, or one that also calls something outside. */
  calls: string;
  outside: boolean;
  starts: Starts;
  /** Your code says when, a plugin does, or somebody did in here. */
  from: 'code' | 'plugin' | 'here';
  /** Once for each tenant, or once for the whole server. */
  per: 'tenant' | 'server';
  paused: boolean;
  /** What happens to a change that keeps failing: it stops there and keeps the order, or sets it aside and goes on. */
  fails: 'stop' | 'aside';
  /** Starts even while its last run isn't finished. Without it, that turn is skipped. */
  overlaps?: true;
  /** What it said it writes. The server refuses anything else. */
  writes: string[];
  actsAs: string;
  /** How far it is in the log, and how many changes it hasn't seen yet. Only for one that follows changes. */
  place?: { at: number; behind: number };
  /** The run it stopped at. Everything after it waits. */
  stuck?: string;
};

export type RunState = 'running' | 'again' | 'done' | 'failed' | 'aside' | 'cancelled' | 'skipped';
/** What started a run, and where you can look at it. */
export type Cause =
  | { kind: 'change'; words: string; table: string; key: string; by: string; lsn: number; run?: string }
  | { kind: 'schedule'; words: string }
  | { kind: 'once'; words: string; by: string }
  | { kind: 'person'; by: string };
export type Try = { at: number; ms?: number; why?: string };
export type Line = { at: number; level: 'info' | 'warn' | 'error'; words: string };
export type Changed = { table: string; key: string; name: string; field: string; before: string; after: string };
export type JobRun = {
  id: string;
  /** The name of the job, or of the function when somebody planned it. */
  job: string;
  /** No job made it that's still there, although one can have that name by now. */
  alone?: true;
  state: RunState;
  cause: Cause;
  /** The first one is when it started. A skipped turn has none. */
  tries: Try[];
  at: number;
  /** When it tries again, by itself. */
  again?: number;
  /** One line about how it went, such as why a turn was skipped. */
  result?: string;
  log: Line[];
  changed: Changed[];
};
export const isOpen = ({ state }: Pick<JobRun, 'state'>) => state === 'running' || state === 'again';
/** The runs of a job, and not the ones of another that only had its name. */
export const runsOf = (runs: JobRun[], id: string) => runs.filter((r) => r.job === id && !r.alone);
/** A schedule waits until its last run is finished, unless you said it may overlap. */
export const isBusy = ({ id, overlaps, starts }: Job, runs: JobRun[]) =>
  starts.kind !== 'change' && !overlaps && runsOf(runs, id).some(isOpen);
/** Something that runs once, at a moment you picked. */
export type Planned = { id: string; calls: string; input: string; at: number; zone: string; by: string; made: number };
/** A function you can start at a time you pick. `takes` is what it needs, such as "invoice". One with that can't be on a schedule. */
export type Work = { name: string; about: string; outside: boolean; takes?: string };

export type Jobs = {
  /** The time on the server. */
  now: number;
  /** The time zone of the tenant, for a new schedule. */
  zone: string;
  jobs: Job[];
  planned: Planned[];
  /** The newest first. */
  runs: JobRun[];
  works: Work[];
};
/** One you make in here, or change. */
export type Draft = { id: string; calls: string; starts: Schedule; overlaps: boolean };

export const NEW = 'new';

/** The next times it starts. One that follows changes has none. */
export function nextFor(starts: Starts, now: number, count: number): number[] {
  if (starts.kind === 'change') return [];
  if (starts.kind === 'cron') {
    const { cron } = readCron(starts.cron);
    return cron ? nextOf(cron, starts.zone, now, count) : [];
  }
  const each = starts.each * UNITS[starts.unit];
  const first = Math.floor((now - starts.from) / each) + 1;
  return Array.from({ length: count }, (_, i) => starts.from + (first + i) * each);
}
const every = ({ each, unit }: { each: number; unit: Unit }) => (each === 1 ? `Every ${unit}` : `Every ${each} ${unit}s`);
/** What starts it, in words. */
export function startWords(starts: Starts) {
  if (starts.kind === 'change') return starts.quiet ? `${starts.words}, once it's been quiet for ${span(starts.quiet)}` : starts.words;
  if (starts.kind === 'every') return every(starts);
  const { cron, why } = readCron(starts.cron);
  return cron ? cronWords(cron) : why;
}
/** How long a run took in all, once it's over. */
export const tookOf = ({ tries, state }: JobRun) => {
  const last = tries.at(-1);
  return last?.ms === undefined || state === 'again' ? undefined : last.at + last.ms - tries[0].at;
};
