import { Refused, type Services } from '@lotaki/studio';
import { isBusy, isOpen, MOST, NEW, readCron, runsOf, UNITS, type Job, type JobRun, type Schedule } from '@lotaki/studio/plugins/jobs/share';
import { OPERATOR } from '@lotaki/studio/plugins/settings/share';
import type { Host } from './index';
import { CLOCK, HELD, WAITS, WORKS } from './job-data';
import { NOW } from './rows';

const isZone = (zone: string) => {
  if (!zone) return false;
  try {
    new Intl.DateTimeFormat('en-GB', { timeZone: zone });
    return true;
  } catch {
    return false;
  }
};
const numberOf = (id: string) => Number(id.split('-')[1]);
/** Later than this isn't a date anybody means. */
const LAST = Date.UTC(10_000, 0);

export const jobs = ({ world, tenant, changed, need }: Host): Services['jobs'] => {
  const jobOf = (id: string) => {
    const job = world.jobs.find((j) => j.id === id);
    if (!job) throw new Refused(`There's no job called ${id} in ${tenant}.`);
    return job;
  };
  /** One you may change: a job for the whole server belongs to whoever runs it. */
  const mine = (id: string) => {
    const job = jobOf(id);
    if (job.per === 'server') need(OPERATOR);
    return job;
  };
  const setJob = (id: string, to: Partial<Job>) => {
    world.jobs = world.jobs.map((j) => (j.id === id ? { ...j, ...to } : j));
  };
  /** The job that made a run, if it's still there. */
  const madeBy = (run: JobRun) => world.jobs.find((j) => runsOf([run], j.id).length);
  const checkFree = (job: Job) => {
    if (isBusy(job, world.jobRuns)) throw new Refused(`${job.id} is still running. Its next run can start once that one is finished.`);
  };
  const runOf = (id: string) => {
    const run = world.jobRuns.find((r) => r.id === id);
    if (!run) throw new Refused(`There's no run called ${id} in ${tenant}.`);
    // the job can be gone by now, and what it did stays
    if (madeBy(run)) mine(run.job);
    return run;
  };
  const setRun = (id: string, to: Partial<JobRun>) => {
    world.jobRuns = world.jobRuns.map((r) => (r.id === id ? { ...r, again: undefined, ...to } : r));
  };
  const addRun = (run: Omit<JobRun, 'id' | 'at' | 'state' | 'tries'>) => {
    const id = `j-${Math.max(0, ...world.jobRuns.map((r) => numberOf(r.id))) + 1}`;
    world.jobRuns = [{ ...run, id, at: CLOCK, state: 'done', tries: [{ at: CLOCK, ms: 210 }] }, ...world.jobRuns];
    return id;
  };
  /** What waited behind the change where a job stopped. A paused one leaves it until you let it carry on. */
  const catchUp = () => {
    const { paused, stuck, place } = jobOf(WAITS);
    if (paused || stuck || !place!.behind) return;
    setJob(WAITS, { place: { at: NOW, behind: 0 } });
    for (const [i, [key, words, by]] of HELD.entries())
      addRun({
        job: WAITS,
        cause: { kind: 'change', table: 'customer', key, words, by, lsn: NOW - 30 + i * 9 },
        result: 'The CRM took it.',
        log: [{ at: CLOCK, level: 'info', words: `Sending ${words} to the CRM` }],
        changed: [],
      });
  };
  /** A job that stopped at a run has that one behind it. */
  const goOn = ({ id, job, cause }: JobRun) => {
    if (cause.kind !== 'change' || !world.jobs.some((j) => j.stuck === id)) return;
    setJob(job, { stuck: undefined, place: { at: cause.lsn, behind: HELD.length } });
    catchUp();
  };
  const workOf = (name: string) => {
    const work = WORKS.find((w) => w.name === name);
    if (!work || !world.works) throw new Refused(`There's no function called ${name} that can run by itself.`);
    return work;
  };
  const checkZone = (zone: string) => {
    if (!isZone(zone)) throw new Refused(`There's no time zone called ${zone}.`);
  };
  const checkMoment = (at: number) => {
    if (!(at > CLOCK)) throw new Refused("That's over already. Pick a moment that's still to come.");
    if (at >= LAST) throw new Refused('Pick a moment before the year 10000.');
  };
  const checkTimes = (starts: Schedule): Schedule => {
    if (starts.kind === 'cron') {
      const { why } = readCron(starts.cron);
      if (why) throw new Refused(why);
      checkZone(starts.zone);
      return { ...starts, cron: starts.cron.trim() };
    }
    if (!Number.isInteger(starts.each) || starts.each < 1 || starts.each > MOST || !Object.hasOwn(UNITS, starts.unit))
      throw new Refused(`Every how many? It takes a whole number from 1 to ${MOST}.`);
    return { ...starts, from: CLOCK };
  };
  const plannedOf = (id: string) => {
    const one = world.planned.find((p) => p.id === id);
    if (!one) throw new Refused(`Nothing called ${id} is planned in ${tenant}. It may have started.`);
    return one;
  };

  return {
    look: async () => ({
      now: CLOCK,
      zone: tenant === 'Acme' ? 'Europe/Berlin' : 'UTC',
      jobs: world.jobs,
      planned: world.planned.toSorted((a, b) => a.at - b.at),
      runs: world.jobRuns.toSorted((a, b) => b.at - a.at || numberOf(b.id) - numberOf(a.id)),
      works: world.works ? WORKS : [],
    }),
    async setPaused(id, paused) {
      mine(id);
      setJob(id, { paused });
      if (id === WAITS) catchUp();
      changed();
    },
    async runNow(id) {
      const job = mine(id);
      if (job.starts.kind === 'change') throw new Refused(`${id} follows changes, so there's nothing to run without one.`);
      checkFree(job);
      const run = addRun({
        job: id,
        cause: { kind: 'person', by: 'You' },
        result: 'It worked.',
        log: [{ at: CLOCK, level: 'info', words: `Calling ${job.calls}` }],
        changed: [],
      });
      changed();
      return run;
    },
    async retry(id) {
      const run = runOf(id);
      if (!['failed', 'aside', 'cancelled'].includes(run.state)) throw new Refused(`${id} didn't fail, so there's nothing to try again.`);
      const job = madeBy(run);
      if (job) checkFree(job);
      setRun(id, {
        state: 'done',
        tries: [...run.tries, { at: CLOCK, ms: 340 }],
        result: 'It worked this time.',
        log: [...run.log, { at: CLOCK, level: 'info', words: `Try ${run.tries.length + 1}: it worked` }],
      });
      goOn(run);
      changed();
    },
    async cancel(id) {
      const run = runOf(id);
      if (!isOpen(run)) throw new Refused(`${id} is over already.`);
      const last = run.tries.at(-1)!;
      setRun(id, {
        // the change it was for isn't lost: it's with the others that didn't work
        state: run.cause.kind === 'change' ? 'aside' : 'cancelled',
        tries: [...run.tries.slice(0, -1), { ...last, ms: last.ms ?? CLOCK - last.at }],
        result: 'You stopped it.',
        log: [...run.log, { at: CLOCK, level: 'warn', words: 'You stopped it' }],
      });
      changed();
    },
    async setAside(id) {
      const run = runOf(id);
      if (!world.jobs.some((j) => j.stuck === id)) throw new Refused(`No job waits at ${id}.`);
      setRun(id, { state: 'aside' });
      goOn(run);
      changed();
    },

    async save({ id, calls, starts, overlaps }, was) {
      const before = was === undefined ? undefined : jobOf(was);
      if (before && before.from !== 'here') throw new Refused(`${was} comes with your ${before.from}, and that says when it runs.`);
      if (!/^[a-z][a-z0-9_]{0,39}$/.test(id) || id === NEW)
        throw new Refused('A name starts with a letter, and has only small letters, digits and _ in it.');
      if (id !== was && world.jobs.some((j) => j.id === id)) throw new Refused(`There's a job called ${id} already.`);
      const work = workOf(calls);
      if (work.takes) throw new Refused(`${calls} needs to know which ${work.takes}, so it can't be on a schedule.`);
      const made: Job = {
        id,
        about: work.about,
        calls,
        outside: work.outside,
        starts: checkTimes(starts),
        from: 'here',
        per: 'tenant',
        paused: before?.paused ?? false,
        fails: 'stop',
        writes: { find_late_invoices: ['invoice.status'], forget_old_drafts: ['ticket.draft'] }[calls] ?? [],
        actsAs: `job/${id}`,
        ...(overlaps && { overlaps }),
      };
      world.jobs = before ? world.jobs.map((j) => (j === before ? made : j)) : [...world.jobs, made];
      world.jobRuns = world.jobRuns.map((r) => (r.job === was && !r.alone ? { ...r, job: id } : r));
      changed();
    },
    async remove(id) {
      const { from } = jobOf(id);
      if (from !== 'here') throw new Refused(`${id} comes with your ${from}. Pause it, or take it out there.`);
      world.jobs = world.jobs.filter((j) => j.id !== id);
      // another job can get this name, and these aren't its runs
      world.jobRuns = world.jobRuns.map((r) => (r.job === id ? { ...r, alone: true } : r));
      changed();
    },

    async plan({ calls, input, at, zone }) {
      const { takes } = workOf(calls);
      if (takes && !input.trim()) throw new Refused(`${calls} needs to know which ${takes}.`);
      checkMoment(at);
      checkZone(zone);
      const id = `p-${++world.lastPlan}`;
      world.planned = [...world.planned, { id, calls, input: takes ? input.trim() : '', at, zone, by: 'You', made: CLOCK }];
      changed();
      return id;
    },
    async move(id, at) {
      plannedOf(id);
      checkMoment(at);
      world.planned = world.planned.map((p) => (p.id === id ? { ...p, at } : p));
      changed();
    },
    async unplan(id) {
      plannedOf(id);
      world.planned = world.planned.filter((p) => p.id !== id);
      changed();
    },
  };
};
