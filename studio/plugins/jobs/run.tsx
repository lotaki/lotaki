'use client';

import {
  Detail,
  Facts,
  Foot,
  Go,
  IconButton,
  IconGo,
  Note,
  num,
  Part,
  Step,
  Steps,
  Table,
  useOnce,
  useService,
  useStudio,
} from '@lotaki/studio/ui';
import { OPERATOR } from '@lotaki/studio/plugins/settings/share';
import { durationOf } from './job';
import { clockAt, fromNow, isBusy, isOpen, runsOf, took, whenWords, type Cause, type JobRun, type Jobs, type Line } from './share';
import { causeWords, momentWords, STATES } from './words';

const two = (n: number) => String(n).padStart(2, '0');

export function OneRun({ run, all }: { run: JobRun; all: Jobs }) {
  const { id, job: name, state, cause, tries, at, again, result, log, changed } = run;
  const { now, jobs, runs } = all;
  const { may } = useStudio();
  const service = useService('jobs');
  const act = useOnce();
  const job = jobs.find((j) => runsOf([run], j.id).length);
  const busy = !!job && isBusy(job, runs);
  const after = job?.paused ? `The rest waits until you let ${name} carry on.` : `${name} goes on.`;
  const zone = job?.starts.kind === 'cron' ? job.starts.zone : all.zone;
  const blocks = job?.stuck === id;
  const allowed = job?.per !== 'server' || may(OPERATOR);
  const canRetry = ['failed', 'aside', 'cancelled'].includes(state);
  const follows = cause.kind === 'change';
  const words = () => {
    if (state === 'again') return `Try ${tries.length + 1} starts ${fromNow(again!, now).toLowerCase()}.`;
    if (state === 'running') return 'Stop it, and nothing this try wrote is kept.';
    if (blocks) return `${name} waits here. The changes after this one stay in order.`;
    if (state === 'aside') return "It's on the list of failed ones, and the job went on without it.";
    if (state === 'done') return "It's done.";
    return "It's over.";
  };
  return (
    <Detail
      name={name}
      about={
        <>
          <span className={STATES[state].tone}>{STATES[state].name}</span>, {id}
        </>
      }
      end={
        <Foot
          actions={
            <>
              {job && <IconGo of="jobs" className="btn" label={`Open ${name}`} page="jobs" rest={['jobs', name]} />}
              {allowed && blocks && (
                <button
                  className="btn"
                  type="button"
                  onClick={() => act(() => service.setAside(id), `That one is set aside. ${after}`)}
                >
                  Set it aside
                </button>
              )}
              {allowed && canRetry && (
                <IconButton
                  of="again"
                  className="btn go"
                  label="Try it again"
                  tip={busy ? 'Another run is still going' : 'Try it again'}
                  disabled={busy}
                  onClick={() => act(() => service.retry(id), `It worked this time.${blocks ? ` ${after}` : ''}`)}
                />
              )}
              {allowed && isOpen(run) && (
                <IconButton
                  of="kill"
                  className="btn"
                  label="Stop it"
                  onClick={() => act(() => service.cancel(id), follows ? 'Stopped, and set aside.' : `${name} is stopped.`)}
                />
              )}
            </>
          }
        >
          <p>{words()}</p>
        </Foot>
      }
    >
      {result && state !== 'done' && (
        <Note of={canRetry && state !== 'cancelled' ? 'warn' : 'about'}>
          {result}
        </Note>
      )}
      <Facts
        className="fcs"
        of={[
          ['Because', <Because key="b" cause={cause} />],
          [state === 'skipped' ? 'Would have started' : 'Started', momentWords(at, zone, now)],
          ...(state === 'skipped' ? [] : ([['Took', durationOf(run) || (state === 'running' ? `${took(now - at)} so far` : 'Not over yet')]] as [string, string][])),
          ...(state === 'done' && result ? ([['How it went', result]] as [string, string][]) : []),
          ...(follows ? ([['Place in the log', num(cause.lsn)]] as [string, string][]) : []),
        ]}
      />
      {tries.length > 1 && (
        <section>
          <Part name="Tries" note={follows ? 'They all have the same ID, so another service can spot a repeat' : undefined} />
          <Steps>
            {tries.map((t, i) => (
              <Step key={i} color={t.why ? 'var(--clay)' : 'var(--water)'} note={i ? `${took(t.at - tries[0].at)} later` : whenWords(t.at, zone, now)}>
                {t.why ?? 'It worked'}
              </Step>
            ))}
          </Steps>
        </section>
      )}
      {!!changed.length && (
        <section>
          <Part name="What it changed" />
          <div className="fg">
            <Table
              head={['Row', 'Field', 'Before', 'After']}
              rows={changed.map((c) => ({
                key: `${c.table}/${c.key}/${c.field}`,
                cells: [
                  <Go key="r" className="lk" page="tables" rest={[c.table, c.key]}>
                    {c.name}
                  </Go>,
                  c.field,
                  c.before,
                  c.after,
                ],
              }))}
            />
          </div>
        </section>
      )}
      {!!log.length && (
        <section>
          <Part name="Log" />
          <Log lines={log} zone={zone} />
        </section>
      )}
    </Detail>
  );
}

/** What started it, with a way there. */
function Because({ cause }: { cause: Cause }) {
  if (cause.kind !== 'change') return <>{cause.kind === 'once' ? `${cause.words} by ${cause.by}` : causeWords(cause)}</>;
  return (
    <span>
      A change to{' '}
      <Go className="lk tap" page="tables" rest={[cause.table, cause.key]}>
        {cause.words}
      </Go>
      <small>
        {cause.by} made it
        {cause.run && (
          <>
            {' in '}
            <Go className="lk tap" page="runs" rest={[cause.run]}>
              {cause.run}
            </Go>
          </>
        )}
      </small>
    </span>
  );
}

const Log = ({ lines, zone }: { lines: Line[]; zone: string }) => (
  <ol className="lgs">
    {lines.map(({ at, level, words }, i) => {
      const { hour, minute, second } = clockAt(at, zone);
      return (
        <li key={i} className={level}>
          <time>{[hour, minute, second].map(two).join(':')}</time>
          <span>{words}</span>
        </li>
      );
    })}
  </ol>
);
