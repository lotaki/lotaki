'use client';

import {
  cleaned,
  Detail,
  Field,
  Foot,
  Part,
  Segmented,
  Select,
  TextField,
  Toggle,
  useGoTo,
  useOnce,
  useService,
  type Options,
} from '@lotaki/studio/ui';
import { useState, type FormEvent, type ReactNode } from 'react';
import { Times } from './job';
import {
  cronWords,
  fieldAt,
  momentOf,
  NEW,
  nextFor,
  readCron,
  startWords,
  UNITS,
  type Job,
  type Jobs,
  type Schedule,
  type Unit,
  type Work,
} from './share';
import { midWords, momentWords } from './words';

const MINUTE = 60_000;
const ZONES: Options = [
  { options: [...new Set(['UTC', ...Intl.supportedValuesOf('timeZone')])].map((value) => ({ value, name: value.replaceAll('_', ' ') })) },
];
/** Expressions to begin with. */
const USUAL = ['0 * * * *', '0 6 * * *', '0 9 * * 1-5', '0 7 * * 1', '0 3 1 * *'];
const FIELDS = ['minute', 'hour', 'day', 'month', 'weekday'];
const UNIT_OPTIONS: Options = [{ options: Object.keys(UNITS).map((u) => ({ value: u, name: `${u}s` })) }];

/** Which function starts. */
const WorkField = ({ works, value, onPick }: { works: Work[]; value: string; onPick: (name: string) => void }) => (
  <Field label="What to run">
    <Select
      label="What to run"
      value={value}
      groups={[{ options: works.map((w) => ({ value: w.name, name: w.name, note: w.about })) }]}
      onPick={onPick}
    />
    <small>{works.find((w) => w.name === value)!.about}</small>
  </Field>
);

/** What both forms are: fields, and what comes of them under those. */
const FormBox = ({
  name,
  about,
  says,
  action,
  onCancel,
  onSubmit,
  children,
}: {
  name: string;
  about: string;
  /** What will happen, or what's still missing. */
  says: string;
  /** Without it, it can't be saved yet. */
  action: { name: string; ready: boolean };
  onCancel: () => void;
  onSubmit: () => void;
  children: ReactNode;
}) => (
  <Detail
    name={name}
    about={about}
    end={
      <Foot
        actions={
          <>
            <button className="btn" type="button" onClick={onCancel}>
              Cancel
            </button>
            <button className="btn go" type="submit" form="job-form" disabled={!action.ready}>
              {action.name}
            </button>
          </>
        }
      >
        <p>{says}</p>
      </Foot>
    }
  >
    <form
      id="job-form"
      onSubmit={(e: FormEvent) => {
        e.preventDefault();
        onSubmit();
      }}
    >
      {children}
    </form>
  </Detail>
);

/** Makes a schedule, or changes one that was made in here. */
export function ScheduleForm({ all, job, onDone }: { all: Jobs; job?: Job; onDone?: () => void }) {
  const service = useService('jobs');
  const act = useOnce();
  const goTo = useGoTo();
  const works = all.works.filter((w) => !w.takes);
  const was = job?.starts;
  const [calls, setCalls] = useState(job?.calls ?? works[0].name);
  const [typed, setTyped] = useState(job?.id ?? '');
  const [isEvery, setIsEvery] = useState(was?.kind === 'every');
  const [cron, setCron] = useState(was?.kind === 'cron' ? was.cron : USUAL[1]);
  const [zone, setZone] = useState(was?.kind === 'cron' ? was.zone : all.zone);
  const [each, setEach] = useState(was?.kind === 'every' ? String(was.each) : '15');
  const [unit, setUnit] = useState<Unit>(was?.kind === 'every' ? was.unit : 'minute');
  const [overlaps, setOverlaps] = useState(!!job?.overlaps);

  const id = cleaned(typed, 40).replace(/_$/, '');
  const { why } = readCron(cron);
  const isWhole = /^[1-9]\d{0,3}$/.test(each);
  const starts: Schedule = isEvery ? { kind: 'every', each: Number(each), unit, from: all.now } : { kind: 'cron', cron, zone };
  const wrong = isEvery ? (isWhole ? undefined : 'Every how many? Type a whole number from 1.') : why;
  const next = wrong ? [] : nextFor(starts, all.now, 5);
  const cancel = () => (onDone ? onDone() : goTo('jobs', [], { replace: true }));
  const save = async () => {
    if (!(await act(() => service.save({ id, calls, starts, overlaps }, job?.id), job ? `${id} is changed.` : `${id} is on. It starts by itself from now on.`)))
      return;
    onDone?.();
    goTo('jobs', ['jobs', id], { replace: true });
  };
  const parts = cron.trim().split(/\s+/);
  return (
    <FormBox
      name={job ? job.id : 'New schedule'}
      about="Starts a function of yours by itself."
      says={wrong ?? `${startWords(starts)}.`}
      action={{ name: job ? 'Save' : 'Turn it on', ready: !wrong && !!id && id !== NEW }}
      onCancel={cancel}
      onSubmit={save}
    >
      <div className="frm">
        <WorkField works={works} value={calls} onPick={setCalls} />
        <TextField id="job-name" label="Name" value={typed} placeholder={calls} onChange={(e) => setTyped(e.target.value)}>
          {id && id !== typed && <small>It&apos;ll be called {id}.</small>}
        </TextField>
        <Field label="When">
          <Segmented label="When" options={['At set times', 'Every so often']} value={Number(isEvery)} onPick={(i) => setIsEvery(i === 1)} />
        </Field>
        {isEvery ? (
          <div className="evr">
            <TextField id="job-each" label="Every" inputMode="numeric" value={each} onChange={(e) => setEach(e.target.value.trim())} />
            <Field label="Unit">
              <Select label="Unit" value={unit} groups={UNIT_OPTIONS} onPick={(u) => setUnit(u as Unit)} />
            </Field>
          </div>
        ) : (
          <>
            <TextField
              id="job-cron"
              label="Times, as cron"
              className="crn"
              spellCheck={false}
              value={cron}
              aria-invalid={!!why}
              aria-describedby="job-cron-parts"
              onChange={(e) => setCron(e.target.value)}
            >
              <span id="job-cron-parts" className="cps">
                {FIELDS.map((name, i) => (
                  <span key={name}>
                    <code>{(parts.length === 5 && parts[i]) || '·'}</code>
                    {name}
                  </span>
                ))}
              </span>
            </TextField>
            <div className="usl" role="group" aria-label="Times to begin with">
              {USUAL.map((c) => (
                <button key={c} type="button" className="btn" aria-pressed={cron.trim() === c} onClick={() => setCron(c)}>
                  {cronWords(readCron(c).cron!)}
                </button>
              ))}
            </div>
            <Field label="Time zone">
              <Select label="Time zone" value={zone} groups={ZONES} onPick={setZone} />
            </Field>
          </>
        )}
        <Toggle
          name="Start even if the last run is still going"
          note="Without this, it skips that turn, and you see it in the list."
          checked={overlaps}
          onChange={setOverlaps}
        />
      </div>
      <section aria-live="polite">
        <Part name="Next" />
        {next.length ? <Times at={next} zone={isEvery ? all.zone : zone} now={all.now} /> : <p className="mu">{wrong}</p>}
      </section>
    </FormBox>
  );
}

/** One run of a function, at a moment that's still to come. */
export function PlanForm({ all: { works, now, zone: home } }: { all: Jobs }) {
  const service = useService('jobs');
  const act = useOnce();
  const goTo = useGoTo();
  const [calls, setCalls] = useState(works[0].name);
  const [input, setInput] = useState('');
  const [zone, setZone] = useState(home);
  const [field, setField] = useState(() => fieldAt(now + 60 * MINUTE, home));
  const work = works.find((w) => w.name === calls)!;
  const at = momentOf(field, zone);
  const wrong = missing(at, now) ?? (work.takes && !input.trim() ? `Type which ${work.takes} it's for.` : undefined);
  const save = async () => {
    let made = '';
    const plan = async () => void (made = await service.plan({ calls, input, at: at!, zone }));
    if (await act(plan, `${calls} is planned.`)) goTo('jobs', ['planned', made], { replace: true });
  };
  return (
    <FormBox
      name="Plan one run"
      about="It starts once, and then it's done."
      says={wrong ?? `Starts ${midWords(momentWords(at!, zone, now))}.`}
      action={{ name: 'Plan it', ready: !wrong }}
      onCancel={() => goTo('jobs', [], { replace: true })}
      onSubmit={save}
    >
      <div className="frm">
        <WorkField works={works} value={calls} onPick={setCalls} />
        {work.takes && (
          <TextField id="plan-input" label={`Which ${work.takes}`} value={input} onChange={(e) => setInput(e.target.value)} />
        )}
        <MomentField value={field} onChange={setField} />
        <Field label="Time zone">
          <Select label="Time zone" value={zone} groups={ZONES} onPick={setZone} />
        </Field>
      </div>
    </FormBox>
  );
}

/** What's wrong with a moment, if anything is. */
export const missing = (at: number | undefined, now: number) => {
  if (at === undefined) return 'Pick a day and a time.';
  return at > now ? undefined : "That's over already. Pick a moment that's still to come.";
};
export const MomentField = ({ value, onChange }: { value: string; onChange: (value: string) => void }) => (
  <TextField id="job-moment" label="Day and time" type="datetime-local" value={value} onChange={(e) => onChange(e.target.value)} />
);
