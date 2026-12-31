'use client';

import {
  Answer,
  Find,
  IconGo,
  names,
  Nothing,
  num,
  Segmented,
  Split,
  Title,
  useAsk,
  useFind,
  useGoTo,
  useRest,
  useStudio,
} from '@lotaki/studio/ui';
import { useState } from 'react';
import { Coming } from './coming';
import { PlanForm, ScheduleForm } from './forms';
import { OneJob } from './job';
import './jobs.css';
import { OnePlanned } from './planned';
import { OneRun } from './run';
import { fromNow, NEW, whenWords, type Jobs } from './share';
import { causeWords, noteOf, STATES, timesWords } from './words';

const KINDS = ['jobs', 'planned', 'runs'] as const;
type Kind = (typeof KINDS)[number];
const NAMES: Record<Kind, string> = { jobs: 'Jobs', planned: 'Planned', runs: 'Runs' };

/** The address goes on with "jobs", "planned" or "runs", and then with one of those, or with "new". */
export default function JobsPage() {
  const jobs = useAsk('jobs', (s) => s.look());
  const { branch } = useStudio();
  // the buttons don't wait for the answer, so the heading keeps its height
  const works = jobs.state === 'waiting' || (jobs.state === 'ready' && jobs.value.works.length > 0);
  return (
    <>
      <Title name="Jobs." lead={branch ? 'Changed rows start nothing yet.' : undefined}>
        {works && (
          <span className="row">
            <IconGo of="date" label="Plan one run" className="btn" page="jobs" rest={['planned', NEW]} />
            <IconGo of="add" label="New schedule" className="btn go" page="jobs" rest={['jobs', NEW]} />
          </span>
        )}
      </Title>
      <Answer of={jobs} shape="choice">{(all) => <Lists {...all} />}</Answer>
    </>
  );
}

function Lists(all: Jobs) {
  const { jobs, planned, runs, zone, now } = all;
  const [first, id] = useRest();
  const goTo = useGoTo();
  const at = KINDS.find((k) => k === first);
  // with nothing open the list stays the one you were in
  const [kind, setKind] = useState<Kind>(at ?? 'jobs');
  if (at && at !== kind) setKind(at);
  const { typed, field } = useFind('jobs-find', 'Find a job or a run', 'Find');

  const lines = {
    jobs: jobs
      .toSorted((a, b) => Number(!!b.stuck) - Number(!!a.stuck))
      .map((job) => ({ id: job.id, name: job.id, about: timesWords(job, zone), ...noteOf(job, all) })),
    planned: planned.map((p) => ({
      id: p.id,
      name: names(p.calls, p.input)!,
      about: whenWords(p.at, p.zone, now),
      note: fromNow(p.at, now),
      tone: 'mu' as const,
    })),
    runs: runs.map((r) => ({
      id: r.id,
      name: r.job,
      about: `${whenWords(r.at, zone, now)}. ${causeWords(r.cause)}`,
      note: STATES[r.state].name,
      tone: STATES[r.state].tone,
    })),
  };
  const found = lines[kind].filter((l) => `${l.id} ${l.name} ${l.about} ${l.note}`.toLowerCase().includes(typed));

  const right = () => {
    const key = `${kind}/${id}`;
    if (at === 'jobs') {
      const job = jobs.find((j) => j.id === id);
      if (job) return <OneJob key={key} job={job} all={all} />;
      if (id === NEW && all.works.length) return <ScheduleForm key={key} all={all} />;
    }
    if (at === 'planned') {
      const one = planned.find((p) => p.id === id);
      if (one) return <OnePlanned key={key} one={one} all={all} />;
      if (id === NEW && all.works.length) return <PlanForm key={key} all={all} />;
    }
    if (at === 'runs') {
      const run = runs.find((r) => r.id === id);
      if (run) return <OneRun key={key} run={run} all={all} />;
    }
    if (first) return <Nothing of="jobs" title={`There's no ${id ?? first} here`}>It may be gone. Pick another one from the list.</Nothing>;
    return <Coming all={all} />;
  };
  return (
    <Split
      label={NAMES[kind]}
      back={`Every ${{ jobs: 'job', planned: 'planned run', runs: 'run' }[kind]}`}
      top={
        <>
          <Find low {...field} />
          <Segmented
            label="What to look at"
            className="tri"
            options={KINDS.map((k) => (
              <span key={k}>
                {NAMES[k]} <small>{num(lines[k].length)}</small>
              </span>
            ))}
            value={KINDS.indexOf(kind)}
            onPick={(i) => {
              setKind(KINDS[i]);
              if (first) goTo('jobs', [], { replace: true });
            }}
          />
        </>
      }
      none={
        typed
          ? `Nothing here matches “${field.words}”.`
          : { jobs: 'Nothing runs by itself here yet.', planned: 'Nothing is planned.', runs: 'Nothing ran yet.' }[kind]
      }
      options={found}
      value={at ? found.findIndex((l) => l.id === id) : -1}
      onPick={(i) => goTo('jobs', [kind, found[i].id], { replace: !!first })}
    >
      {right()}
    </Split>
  );
}
