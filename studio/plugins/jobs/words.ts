import type { Tone } from '@lotaki/studio/ui';
import { fromNow, nextFor, runsOf, startWords, whenWords, type Cause, type Job, type JobRun, type Jobs, type RunState } from './share';

export const STATES: Record<RunState, { name: string; tone: Tone; color: string }> = {
  running: { name: 'Running', tone: 'k', color: 'var(--water)' },
  again: { name: 'Tries again', tone: 'a', color: 'var(--sand)' },
  done: { name: 'Done', tone: 'mu', color: 'var(--water)' },
  failed: { name: 'Failed', tone: 'n', color: 'var(--clay)' },
  aside: { name: 'Set aside', tone: 'n', color: 'var(--clay)' },
  cancelled: { name: 'Stopped', tone: 'mu', color: 'var(--mute)' },
  skipped: { name: 'Skipped', tone: 'mu', color: 'var(--mute)' },
};
export const wentWrong = ({ state }: JobRun) => state === 'failed' || state === 'aside';

export const FROM: Record<Job['from'], string> = {
  code: 'Your code',
  plugin: 'A plugin',
  here: 'Made in Studio',
};

export const causeWords = (cause: Cause) => {
  if (cause.kind === 'person') return cause.by === 'You' ? 'You started it' : `${cause.by} started it`;
  if (cause.kind === 'change') return `A change to ${cause.words}`;
  return cause.words;
};
/** What to say about a job at a glance: what's wrong with it, or when it runs next. */
export function noteOf(job: Job, { now, runs }: Jobs): { note: string; tone: Tone } {
  if (job.stuck) return { note: 'Stopped', tone: 'n' };
  if (job.paused) return { note: 'Paused', tone: 'a' };
  if (runsOf(runs, job.id).some((r) => r.state === 'running')) return { note: 'Running', tone: 'k' };
  const [next] = nextFor(job.starts, now, 1);
  if (next) return { note: fromNow(next, now), tone: 'mu' };
  return { note: job.place?.behind ? `${job.place.behind} behind` : 'Up to date', tone: 'mu' };
}
/** What starts it, with the time zone if that isn't the one of the tenant. */
export const timesWords = ({ starts }: Job, home: string) =>
  startWords(starts) + (starts.kind === 'cron' && starts.zone !== home ? `, ${starts.zone.replaceAll('_', ' ')}` : '');
/** The day and the time, and how far away that is. In the middle of a sentence "today" is small, and a day of the week isn't. */
export const momentWords = (at: number, zone: string, now: number) => `${whenWords(at, zone, now)}, ${fromNow(at, now).toLowerCase()}`;
export const midWords = (words: string) => words.replace(/^(Today|Tomorrow|Yesterday)/, (w) => w.toLowerCase());
