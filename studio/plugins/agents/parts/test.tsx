'use client';

import {
  Answer,
  Go,
  IconButton,
  names,
  Note,
  num,
  Pane,
  plural,
  Scroll,
  Sign,
  TextField,
  Toggle,
  useAct,
  useAsk,
  useMotion,
  useService,
  useSize,
  useStudio,
} from '@lotaki/studio/ui';
import { useEffect, useRef, useState } from 'react';
import { useBuilding } from '../edit';
import { Choose, Row } from '../fields';
import type { PartProps } from '../points';
import { RunSteps, StepDetail, Totals } from '../run';
import {
  dollars,
  hasChanges,
  judge,
  overLimit,
  passed,
  price,
  settingsOf,
  shouldWords,
  spread,
  type Agent,
  type Answers,
  type Case,
  type Compared,
  type Side,
  type TestItem,
  type TestRun,
  type Verdict,
} from '../share';

const VIEWS = ['One case', 'Compare', "Last week's runs"];
const NOTES = [
  'In a private copy that goes away. Nothing is sent.',
  'Every case, in private copies. Nothing is sent.',
  'What the runs of the last seven days used.',
];

export default function Test({ agent }: PartProps) {
  const [view, setView] = useState(0);
  const cases = useAsk('agents', (s) => s.cases(agent.uid), [agent.uid]);
  const { tries, tried } = useBuilding();
  // Run again on top is about one case, whatever you're looking at
  useEffect(() => {
    if (tried.current !== tries) setView(0);
  }, [tries]);
  return (
    <Pane label="Test" className="whl" views={VIEWS} value={view} onPick={setView} note={NOTES[view]}>
      {view === 2 ? (
        <Week agent={agent} />
      ) : (
        <Answer of={cases}>
          {(all) => (view ? <Compare agent={agent} {...all} /> : <OneCase agent={agent} {...all} />)}
        </Answer>
      )}
    </Pane>
  );
}

const Mark = ({ of: { ok, words } }: { of: Verdict }) => (
  <span className={names('vrd', ok ? 'ok' : 'stop')}>
    <Sign of={ok ? 'yes' : 'close'} />
    <span>{words}</span>
  </span>
);

/* ---------- one case ---------- */

const NEW_CASE = 'new';
const CANT = "Can't be tried";
const canTry = (items: TestItem[]) => (c: Case) => items.some((i) => i.id === c.item);
/** How long a step takes to come in, so you can follow it. */
const PACE = 260;

function OneCase({ agent, cases, items }: { agent: Agent; cases: Case[]; items: TestItem[] }) {
  const { tries, tried, saved } = useBuilding();
  const service = useService('agents');
  const act = useAct();
  const { say } = useStudio();
  const phone = useSize() === 'phone';
  const motion = useMotion();
  // without a case there's still everything it could be tried on
  const all: Case[] = cases.length ? cases : items.map((i) => ({ id: i.id, item: i.id, name: `${i.id} ${i.subject}`, should: {} }));
  const [picked, setPicked] = useState(all[0]?.id ?? NEW_CASE);
  // one you just saved can come a moment later, and one you deleted is gone
  const one = all.find((c) => c.id === picked) ?? (picked === NEW_CASE ? undefined : all[0]);
  const [changing, setChanging] = useState(false);
  const [run, setRun] = useState<{ of: TestRun; answers: Answers; shown: number } | null>(null);
  /** The step you're looking at. Until you pick one it's the last. */
  const [at, setAt] = useState<string | null>(null);
  // a verdict is only worth something for what was tried, and with the settings it was tried with
  const [verdicts, setVerdicts] = useState<Record<string, Verdict>>({});
  const keyOf = (c: Case) => JSON.stringify([c.id, c.item, c.should, settingsOf(agent)]);
  const can = canTry(items);
  /** Goes up with everything you ask for, so a run that comes back after you went on to something else isn't shown. */
  const asked = useRef(0);

  const start = async (test: Case, answers: Answers = {}, shown = 0) => {
    const mine = ++asked.current;
    let of: TestRun | undefined;
    await act(async () => void (of = await saved(() => service.test(agent.uid, test.item, answers))), '');
    if (!of || mine !== asked.current) return;
    setAt(null);
    setRun({ of, answers, shown: motion ? shown : of.steps.length });
  };
  const steps = run ? run.of.steps.slice(0, run.shown) : [];
  const last = steps.at(-1);
  const going = !!run && run.shown < run.of.steps.length;
  const waits = !going && last?.state === 'waits';
  const ended = !!run && !going && !waits;
  const verdict = ended && one ? judge(one.should, run.of) : undefined;

  // each step that came in starts the wait for the next one
  useEffect(() => {
    if (!going) return;
    const timer = setTimeout(() => setRun({ ...run, shown: run.shown + 1 }), PACE);
    return () => clearTimeout(timer);
  }, [run, going]);
  useEffect(() => {
    if (waits) say(`It asks ${last!.ask!.who}.`, 'warning');
    if (!verdict) return;
    setVerdicts((now) => ({ ...now, [keyOf(one!)]: verdict }));
    say(run!.of.stopped ?? 'The run is over.');
  }, [waits || ended ? run : null]);
  // the button on top of the editor, which may have brought you here
  useEffect(() => {
    if (tried.current === tries) return;
    tried.current = tries;
    const it = one ?? all[0];
    if (!it) return;
    pick(it.id);
    if (can(it)) start(it);
  }, [tries]);

  const pick = (id: string) => {
    asked.current++;
    setPicked(id);
    setChanging(false);
    setRun(null);
  };
  const step = steps.find((s) => s.id === at) ?? last;
  const isForm = changing || picked === NEW_CASE;
  const form = isForm && items.length > 0 && (
    <CaseForm
      key={picked}
      agent={agent}
      items={items}
      of={cases.find((c) => c.id === picked)}
      onDone={(id) => pick(id ?? all[0].id)}
      ids={cases.map((c) => c.id)}
    />
  );
  if (!items.length) return <Empty />;
  const marked = all.map((c) => ({ ...c, words: can(c) ? shouldWords(c.should) : CANT, verdict: verdicts[keyOf(c)] }));
  return (
    <div className="t3">
      {phone ? (
        <div className="csp">
          <Choose
            label="Case"
            value={picked}
            options={[...marked.map((c) => ({ value: c.id, name: c.name, note: can(c) ? undefined : CANT })), { value: NEW_CASE, name: 'Add a case' }]}
            onPick={pick}
          />
        </div>
      ) : (
        <Scroll className="c1" role="group" aria-label="Cases">
          <ul className="css">
            {marked.map((c) => (
              <li key={c.id} className={names(c.id === picked && 'on')}>
                <button type="button" aria-pressed={c.id === picked} onClick={() => pick(c.id)}>
                  <span>
                    {c.name}
                    <small>{c.words}</small>
                  </span>
                  {c.verdict && (
                    <em className={c.verdict.ok ? 'ok' : 'stop'}>
                      <Sign of={c.verdict.ok ? 'yes' : 'close'} />
                      <span className="sr">{c.verdict.words}</span>
                    </em>
                  )}
                </button>
              </li>
            ))}
            <li className={names(picked === NEW_CASE && 'on')}>
              <button type="button" aria-pressed={picked === NEW_CASE} onClick={() => pick(NEW_CASE)}>
                <span>Add a case</span>
                <Sign of="add" />
              </button>
            </li>
          </ul>
        </Scroll>
      )}
      {form || (
        <>
          <Scroll className="c2" role="group" aria-label="Steps" data-near>
            <div className="thd">
              <div>
                <h3>{one!.name}</h3>
                {steps.length > 0 && <Totals steps={steps} />}
              </div>
              {cases.length > 0 && (
                <IconButton
                  of="change"
                  label="Change what should happen"
                  onClick={() => {
                    asked.current++;
                    setChanging(true);
                  }}
                />
              )}
            </div>
            {run ? (
              <>
                <RunSteps steps={steps} picked={step?.id} onPick={setAt} />
                {ended && (
                  <div className="end">
                    {run.of.stopped && <p>{run.of.stopped}</p>}
                    <Mark of={verdict!} />
                    {run.of.learned && <p className="mu">{run.of.learned}</p>}
                  </div>
                )}
              </>
            ) : !can(one!) ? (
              <div className="nth">
                <Sign of="warn" />
                <h2>{CANT}</h2>
                <p>
                  With these settings it never works on what this case is about. Try the case on something else, or
                  look at what it reads and what starts it.
                </p>
              </div>
            ) : (
              <div className="nth">
                <Sign of="test" />
                <h2>Not tried yet</h2>
                <p>What should happen: {shouldWords(one!.should)}.</p>
                <IconButton of="run" label="Run it" className="btn go" onClick={() => start(one!)} />
              </div>
            )}
          </Scroll>
          <Scroll className="c3" role="group" aria-label="The step you picked">
            {step ? (
              <StepDetail
                key={step.id}
                agent={agent.name}
                step={step}
                onAnswer={(answer) => start(one!, { ...run!.answers, [step.id]: answer }, steps.length)}
              />
            ) : (
              <p className="emp">Every step shows what went in, what came out and which setting decided it.</p>
            )}
          </Scroll>
        </>
      )}
    </div>
  );
}

const Empty = () => (
  <div className="nth">
    <Sign of="test" />
    <h2>Nothing to test yet</h2>
    <p>There is nothing in these tables to try it on.</p>
  </div>
);

/** What to try it on, and what should happen. */
function CaseForm({
  agent,
  items,
  of,
  ids,
  onDone,
}: {
  agent: Agent;
  items: TestItem[];
  /** Without one it's a new case. */
  of?: Case;
  ids: string[];
  /** With the case you made. */
  onDone: (id?: string) => void;
}) {
  const { kit } = useBuilding();
  const service = useService('agents');
  const act = useAct();
  // what it was tried on can be gone, once the agent reads something else
  const [item, setItem] = useState((items.find((i) => i.id === of?.item) ?? items[0]).id);
  const [should, setShould] = useState(of?.should ?? {});
  const [name, setName] = useState(of?.name ?? '');
  const change = (parts: Case['should']) => setShould({ ...should, ...parts });
  const subject = items.find((i) => i.id === item)!;
  const asks = agent.tools.flatMap((t) => (kit.tools[t].leaves ? { value: kit.tools[t].name, name: kit.tools[t].name } : []));
  // it may not have the tool any more
  const gone = should.asks && !asks.some((t) => t.value === should.asks) ? [{ value: should.asks, name: should.asks, note: "It doesn't have this one" }] : [];
  const save = async () => {
    // the same thing can be in two cases
    let id = of?.id ?? item;
    for (let n = 2; !of && ids.includes(id); n++) id = `${item} ${n}`;
    const made = { id, item, name: name.trim() || `${item} ${subject.subject}`, should };
    if (await act(() => service.saveCase(agent.uid, made), 'Saved.')) onDone(id);
  };
  return (
    <Scroll className="c4" role="group" aria-label={of ? 'Change a case' : 'A new case'} data-near>
      <form
        className="se"
        onSubmit={(e) => {
          e.preventDefault();
          save();
        }}
      >
        <h3>{of ? 'What should happen' : 'A new case'}</h3>
        <Row label="Try it on">
          <Choose
            label="Try it on"
            value={item}
            options={items.map((i) => ({ value: i.id, name: i.name, note: i.subject }))}
            onPick={setItem}
          />
        </Row>
        <Row id="case-name" label="Name">
          <TextField
            id="case-name"
            label="Name"
            quiet
            maxLength={60}
            placeholder={`${item} ${subject.subject}`}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </Row>
        <Row id="case-topic" label="The topic is">
          <TextField
            id="case-topic"
            label="The topic is"
            quiet
            placeholder="Any"
            value={should.topic ?? ''}
            onChange={(e) => change({ topic: e.target.value })}
          />
        </Row>
        <Row label="It asks before">
          <Choose
            label="It asks before"
            value={should.asks ?? ''}
            options={[
              { value: '', name: "Doesn't matter" }, ...asks, ...gone]}
            onPick={(tool) => change({ asks: tool })}
          />
        </Row>
        <Row id="case-never" label="It never says">
          <TextField
            id="case-never"
            label="It never says"
            quiet
            placeholder="Anything goes"
            value={should.never ?? ''}
            onChange={(e) => change({ never: e.target.value })}
          />
        </Row>
        <div className="lns">
          <Toggle name="It asks once at most" checked={!!should.once} onChange={(once) => change({ once })} />
          <Toggle name="It sends nothing" checked={!!should.quiet} onChange={(quiet) => change({ quiet })} />
        </div>
        <p className="row">
          <IconButton of="save" label="Save it" type="submit" className="btn go" />
          <IconButton of="close" label="Cancel" className="btn" onClick={() => onDone(of?.id)} />
          {of && (
            <IconButton
              of="remove"
              label="Delete it"
              className="btn"
              onClick={async () => {
                if (await act(() => service.dropCase(agent.uid, of.id), `${of.name} is gone.`)) onDone();
              }}
            />
          )}
        </p>
      </form>
    </Scroll>
  );
}

/* ---------- every case ---------- */

function Compare({ agent, cases, items }: { agent: Agent; cases: Case[]; items: TestItem[] }) {
  const { kit, saved } = useBuilding();
  const service = useService('agents');
  const act = useAct();
  const [all, setAll] = useState<Compared>();
  const going = useRef(false);
  const run = async () => {
    if (going.current) return;
    going.current = true;
    await act(() => saved(async () => setAll(await service.compare(agent.uid))), '');
    going.current = false;
  };
  const button = (words: string) => (
    <IconButton of={all ? 'again' : 'run'} label={words} className="btn go" onClick={run} />
  );
  const many = cases.filter(canTry(items)).length;
  const without = (left: number) =>
    `${plural(left, 'case')} can't be tried, because with these settings it never works on what ${left === 1 ? "it's" : "they're"} about.`;
  if (!all)
    return (
      <div className="nth">
        <Sign of="test" />
        <h2>{many ? `Try ${many === 1 ? 'your case' : `all ${many} cases`}` : cases.length ? 'Nothing to compare' : 'No cases yet'}</h2>
        <p>
          {many
            ? hasChanges(kit, agent)
              ? 'With the version that runs, and with your draft. You see which one does what it should.'
              : 'You see which ones do what they should.'
            : !cases.length && 'A case is something to try it on, and what should happen. Add one under One case.'}
          {many < cases.length && ` ${without(cases.length - many)}`}
        </p>
        {many > 0 && button('Run all')}
      </div>
    );
  const { before, after } = all;
  const sides = before ? [before, after] : [after];
  const lost = before ? all.cases.filter((_, i) => before.verdicts[i]?.ok && !after.verdicts[i]!.ok) : [];
  const sums: [string, (side: Side) => string][] = [
    ['Pass', (s) => `${passed(s)} of ${s.verdicts.filter(Boolean).length}`],
    ['Cost', (s) => price(s.dollars)],
    ['Steps, on average', (s) => s.steps.toFixed(1)],
  ];
  return (
    <Scroll className="grow" role="group" aria-label="Every case" data-near>
      <table className="cmp">
        <thead>
          <tr>
            <th scope="col">Case</th>
            <th scope="col">What should happen</th>
            {sides.map((s) => (
              <th scope="col" key={s.name}>
                {s.name}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {all.cases.map((c, i) => (
            <tr key={c.id}>
              <th scope="row">{c.name}</th>
              <td className="mu">{shouldWords(c.should)}</td>
              {sides.map(({ name, verdicts }) => (
                <td key={name} data-head={name}>
                  {verdicts[i] ? <Mark of={verdicts[i]} /> : <span className="mu">{CANT}</span>}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
        <tfoot>
          {sums.map(([name, words]) => (
            <tr key={name}>
              <th scope="row">{name}</th>
              <td />
              {sides.map((s) => (
                <td key={s.name} data-head={s.name}>
                  {words(s)}
                </td>
              ))}
            </tr>
          ))}
        </tfoot>
      </table>
      <div className="end">
        {lost.length > 0 && (
          <Note of="warn" asks>
            {lost.map((c) => c.name).join(', ')} went well before, and doesn&apos;t with your draft.
          </Note>
        )}
        {all.left > 0 && <p className="mu">{without(all.left)}</p>}
        <p className="row">{button('Run all again')}</p>
      </div>
    </Scroll>
  );
}

/* ---------- last week ---------- */

function Week({ agent }: { agent: Agent }) {
  const { usual, kit } = useBuilding();
  return (
    <Answer of={usual}>
      {(week) => {
        if (!week)
          return (
            <div className="nth">
              <Sign of="runs" />
              <h2>No runs yet</h2>
              <p>Once it has run, you see here how many of those runs your limits would stop.</p>
            </div>
          );
        const over = overLimit(week, agent);
        const isDraft = hasChanges(kit, agent);
        const { steps, tokens, minutes, dollars: money } = agent.limits;
        const fits = week.runs.filter(
          (r) => r.steps <= steps && r.tokens <= tokens * 1000 && r.seconds <= minutes * 60 && r.dollars <= money,
        ).length;
        const added = agent.tools.filter((t) => !agent.inUse!.tools.includes(t));
        const rows: [string, 'steps' | 'tokens' | 'seconds' | 'dollars', (n: number) => string, string][] = [
          ['Steps', 'steps', num, num(steps)],
          ['Tokens', 'tokens', num, num(tokens * 1000)],
          ['Time', 'seconds', (n) => `${n} s`, plural(minutes, 'minute')],
          ['Money', 'dollars', dollars, dollars(money)],
        ];
        return (
          <Scroll className="grow">
            <ul className="lns wk">
              <li className="ln">
                <Sign of="runs" />
                <span>
                  {plural(week.runs.length, 'run')} since {week.since}
                  {week.started !== undefined && `. ${plural(week.started, 'change')} started them`}
                </span>
              </li>
              <li className="ln ok">
                <Sign of="yes" />
                <span>
                  {num(fits)} stay inside {isDraft ? 'the limits of your draft' : 'its limits'}
                </span>
              </li>
              {fits < week.runs.length && (
                <li className="ln look">
                  <Sign of="warn" />
                  <span>{num(week.runs.length - fits)} would have stopped</span>
                  <Go className="lk" page="agents" rest={[agent.name, 'limits']}>
                    Limits
                  </Go>
                </li>
              )}
              {added.map((t) => (
                <li className="ln look" key={t}>
                  <Sign of="warn" />
                  <span>
                    Your draft can use {kit.tools[t].name}. The version that ran never did, so these runs say nothing
                    about it
                  </span>
                </li>
              ))}
            </ul>
            <table className="cmp">
              <thead>
                <tr>
                  {['One run', 'Most of them', 'The biggest', 'Your limit', 'Would have stopped'].map((h) => (
                    <th scope="col" key={h}>
                      {h}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {rows.map(([name, of, words, limit]) => {
                  const { low, high, most } = spread(week.runs, of);
                  return (
                    <tr key={name}>
                      <th scope="row">{name}</th>
                      <td data-head="Most of them">{low === high ? words(low) : `${words(low)} to ${words(high)}`}</td>
                      <td data-head="The biggest">{words(most)}</td>
                      <td data-head="Your limit">{limit}</td>
                      <td data-head="Would have stopped">{over[of] || 'None'}</td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </Scroll>
        );
      }}
    </Answer>
  );
}
