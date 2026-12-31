'use client';

import {
  Confirm,
  Detail,
  Facts,
  Foot,
  Go,
  IconButton,
  Note,
  Part,
  plural,
  Sign,
  Table,
  useGoTo,
  useOnce,
  useService,
  useStudio,
} from '@lotaki/studio/ui';
import { OPERATOR } from '@lotaki/studio/plugins/settings/share';
import { useState } from 'react';
import { ScheduleForm } from './forms';
import { fromNow, isBusy, nextFor, runsOf, startWords, took, tookOf, whenWords, type Job, type JobRun, type Jobs } from './share';
import { causeWords, FROM, momentWords, STATES } from './words';

/** How many of the next times you see. */
const NEXT = 5;

export function OneJob({ job, all }: { job: Job; all: Jobs }) {
  const { id, about, calls, outside, starts, from, per, paused, fails, overlaps, writes, actsAs, place, stuck } = job;
  const { now, zone, runs } = all;
  const { may } = useStudio();
  const service = useService('jobs');
  const act = useOnce();
  const goTo = useGoTo();
  const [editing, setEditing] = useState(false);
  if (editing) return <ScheduleForm all={all} job={job} onDone={() => setEditing(false)} />;

  const mine = runsOf(runs, id);
  const busy = isBusy(job, runs);
  const follows = starts.kind === 'change';
  const theirs = starts.kind === 'cron' ? starts.zone : zone;
  const next = nextFor(starts, now, NEXT);
  const allowed = per === 'tenant' || may(OPERATOR);
  const word = paused ? 'Carry on' : 'Pause';
  const run = async () => {
    let made = '';
    if (await act(async () => void (made = await service.runNow(id)), `${id} ran.`)) goTo('jobs', ['runs', made]);
  };
  const state = () => {
    if (!allowed) return `It runs for the whole server, so changing it takes the right called ${OPERATOR}.`;
    if (paused) return follows ? 'Paused. It keeps its place in the log.' : 'Paused. Its turns are skipped.';
    if (stuck) return 'It goes on once that change works, or once you set it aside.';
    if (follows) return place!.behind ? `${plural(place!.behind, 'change')} to go.` : 'It has seen every change.';
    return `Starts ${fromNow(next[0], now).toLowerCase()}.`;
  };
  return (
    <Detail
      name={id}
      about={about}
      end={
        <Foot
          actions={
            allowed && (
              <>
                {from === 'here' && (
                  <>
                    <Confirm
                      label={`Delete ${id}`}
                      tip="Delete it"
                      summary={<Sign of="remove" />}
                      title={`Delete ${id}`}
                      yes={{
                        name: 'Delete it',
                        do: async () => void ((await act(() => service.remove(id), `${id} is gone.`)) && goTo('jobs', [], { replace: true })),
                      }}
                    >
                      It never starts again. What it did stays, and so does {calls}.
                    </Confirm>
                    <IconButton of="change" className="btn" label={`Change ${id}`} tip="Change it" onClick={() => setEditing(true)} />
                  </>
                )}
                <IconButton
                  of={paused ? 'again' : 'pause'}
                  className="btn"
                  label={`${word} ${id}`}
                  tip={word}
                  onClick={() =>
                    act(
                      () => service.setPaused(id, !paused),
                      paused
                        ? follows
                          ? `${id} carries on from where it was.`
                          : `${id} runs again at its times.`
                        : `${id} is paused.`,
                    )
                  }
                />
                {!follows && (
                  <IconButton
                    of="run"
                    className="btn go"
                    label={`Run ${id} now`}
                    tip={busy ? "It's still running" : 'Run it now'}
                    disabled={busy}
                    onClick={run}
                  />
                )}
              </>
            )
          }
        >
          <p>{state()}</p>
        </Foot>
      }
    >
      {stuck && (
        <Note
          of="warn"
          asks
          action={
            <Go className="btn" page="jobs" rest={['runs', stuck]}>
              Look at it
            </Go>
          }
        >
          It stopped at a change that keeps failing, so the ones after it stay in order.{' '}
          {place!.behind > 1 && `Behind it: ${plural(place!.behind - 1, 'change')}.`}
        </Note>
      )}
      <Facts
        className="fcs"
        of={[
          [
            'Starts',
            <span key="s">
              {startWords(starts)}
              {starts.kind === 'cron' && (
                <small>
                  <code>{starts.cron}</code> in {starts.zone.replaceAll('_', ' ')}
                </small>
              )}
            </span>,
          ],
          [
            'Calls',
            <span key="c">
              <code>{calls}</code>
              <small>{outside ? 'It calls another service.' : 'One transaction. If it fails, nothing is written.'}</small>
            </span>,
          ],
          ['Writes', writes.length ? <code key="w">{writes.join(', ')}</code> : 'Nothing'],
          ['Acts as', <code key="a">{actsAs}</code>],
          ['Runs', per === 'server' ? 'Once for the whole server' : 'Once for each tenant'],
          ['Comes from', FROM[from]],
          follows
            ? ['When a change keeps failing', fails === 'stop' ? 'It stops there, and the others wait' : 'It sets that change aside and goes on']
            : ['If the last run is still going', overlaps ? 'It starts anyway' : 'It skips that turn'],
          ...(place ? ([['Place in the log', plural(place.behind, 'change') + ' behind']] as [string, string][]) : []),
        ]}
      />
      {!follows && (
        <section>
          <Part name="Next" note={paused ? 'Once it carries on' : undefined} />
          <Times at={next} zone={theirs} now={now} />
        </section>
      )}
      <section>
        <Part name="Lately" />
        {mine.length ? <Lately runs={mine} zone={theirs} now={now} /> : <p className="mu">It hasn&apos;t run yet.</p>}
      </section>
    </Detail>
  );
}

/** The next times something starts. */
export const Times = ({ at, zone, now }: { at: number[]; zone: string; now: number }) => (
  <ol className="nxt" aria-label="The next times">
    {at.map((t) => (
      <li key={t}>
        <span>{whenWords(t, zone, now)}</span>
        <small>{fromNow(t, now)}</small>
      </li>
    ))}
  </ol>
);

/** The runs of one job: how long each took as a bar, the oldest on the left, and then in a list. */
function Lately({ runs, zone, now }: { runs: JobRun[]; zone: string; now: number }) {
  const longest = Math.max(1, ...runs.map((r) => tookOf(r) ?? 0));
  const fine = runs.filter((r) => r.state === 'done').length;
  return (
    <>
      {runs.length > 2 && (
        <div className="brs" role="img" aria-label={`${fine} of the last ${runs.length} worked`}>
          {runs.toReversed().map((r) => (
            <i
              key={r.id}
              className={r.state}
              style={{ height: `${Math.max(8, ((tookOf(r) ?? 0) / longest) * 100)}%`, background: STATES[r.state].color }}
            />
          ))}
        </div>
      )}
      <div className="fg">
        <Table
          head={['Started', 'Because', 'Took', 'How it went']}
          rows={runs.map((r) => ({
            key: r.id,
            cells: [
              <Go key="r" className="lk" page="jobs" rest={['runs', r.id]} data-tip={momentWords(r.at, zone, now)}>
                {whenWords(r.at, zone, now)}
              </Go>,
              causeWords(r.cause),
              durationOf(r),
              <span key="s" className={STATES[r.state].tone}>
                {STATES[r.state].name}
              </span>,
            ],
          }))}
        />
      </div>
    </>
  );
}
export const durationOf = (run: JobRun) => {
  const ms = tookOf(run);
  return ms === undefined ? '' : took(ms);
};
