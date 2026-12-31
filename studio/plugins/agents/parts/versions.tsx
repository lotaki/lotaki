'use client';

import {
  Answer,
  Confirm,
  names,
  Pane,
  plural,
  Scroll,
  Sign,
  Toggle,
  useAct,
  useAsk,
  useService,
  useStudio,
} from '@lotaki/studio/ui';
import { useRef, useState } from 'react';
import { useCopy } from '../below';
import { useBuilding } from '../edit';
import { Choose, Row, Section, Settings } from '../fields';
import type { PartProps } from '../points';
import { differences, draftOf, hasChanges, schemaText, type Agent } from '../share';
import { groupsOf } from './start';

export default function Versions(props: PartProps) {
  const [view, setView] = useState(0);
  return (
    <Pane
      label="Versions"
      className="whl"
      views={['Versions', 'Runs that wait']}
      value={view}
      onPick={setView}
      note="A run keeps the version it started with."
    >
      {view ? <Waiting agent={props.agent} /> : <Every {...props} />}
    </Pane>
  );
}

function Every({ agent, edit }: PartProps) {
  const { kit, saved, reset } = useBuilding();
  const { tenant } = useStudio();
  const service = useService('agents');
  const act = useAct();
  const { uid, name, version, yours, inUse } = agent;
  const versions = useAsk('agents', (s) => s.versions(uid), [uid]);
  const isDraft = !version || hasChanges(kit, agent);
  const back = (n: number) =>
    saved(async () => {
      const done = await act(
        () => service.goBack(uid, n),
        `The settings of version ${n} are in your draft. Nothing uses them yet.`,
      );
      if (done) reset();
      return done;
    });
  return (
    <div className="ver">
      <Scroll className="vl">
        <Answer of={versions}>
          {(all) => (
            <Settings
              label="Versions"
              className="vrs"
              head={['Version', 'When', "What's new", 'Used by']}
              rows={[
                ...(isDraft
                  ? [
                      {
                        key: 'draft',
                        line: { className: 'on' },
                        cells: [`Draft ${draftOf(agent)}`, 'Now', version ? 'What you changed since' : 'The first one', 'Nothing yet'],
                      },
                    ]
                  : []),
                ...all.toReversed().map((v) => ({
                  key: String(v.n),
                  cells: [
                    <span key="n">
                      Version {v.n}{' '}
                      {v.n === version && <span className="pfk">{agent.running ? 'Runs now' : 'Paused'}</span>}
                    </span>,
                    `${v.day}, ${v.who}`,
                    v.about,
                    plural(v.runs, 'run'),
                  ],
                  action: (v.n !== version || isDraft) && (
                    <Confirm
                      label={`Go back to version ${v.n}`}
                      tip="Go back to it"
                      summary={<Sign of="undo" />}
                      title={`Go back to version ${v.n}?`}
                      yes={{ name: 'Put it in the draft', do: () => back(v.n) }}
                    >
                      Its settings take the place of your draft. A limit that&apos;s lower now stays as it is.
                    </Confirm>
                  ),
                })),
              ]}
            />
          )}
        </Answer>
        {inUse && (
          <Section title={isDraft ? 'What the draft changes' : 'Your draft is the same as the version that runs'}>
            {isDraft &&
              differences(kit, inUse, agent).map(({ title, lines }) => (
                <div key={title}>
                  <h4>{title}</h4>
                  <ul className="dfp">
                    {lines.map(({ sign, text }, i) => (
                      // the same line can be in there twice
                      <li key={`${i} ${text}`} className={names(sign === '+' ? 'p' : 'm')}>
                        <span className="sr">{sign === '+' ? 'New: ' : 'Gone: '}</span>
                        <span aria-hidden="true">{sign} </span>
                        {text}
                      </li>
                    ))}
                  </ul>
                </div>
              ))}
          </Section>
        )}
        <Section title="Who may do what">
          <Row label="Change it">
            <span>{yours ? 'Whoever can deploy your code' : `Whoever may change agents in ${tenant}`}</span>
          </Row>
          <Row label="See its runs" help="And only runs where they may read every row behind it.">
            <Choose
              label="Who may see its runs"
              value={agent.seers}
              options={groupsOf(kit)}
              onPick={(seers) => edit({ seers })}
            />
          </Row>
        </Section>
      </Scroll>
      <GoLive agent={agent} isDraft={isDraft} name={name} />
    </div>
  );
}

/** What's in the way, and how the draft gets to run. */
function GoLive({ agent, isDraft, name }: { agent: Agent; isDraft: boolean; name: string }) {
  const { kit, saved, stops } = useBuilding();
  const service = useService('agents');
  const act = useAct();
  const copy = useCopy();
  const { uid, yours, version } = agent;
  const waiting = useAsk('agents', (s) => s.waiting(uid), [uid]);
  const going = useRef(false);
  /** Two presses are one version. */
  const use = async () => {
    if (going.current) return;
    going.current = true;
    await saved(() =>
      act(() => service.use(uid), version ? `${name} uses this from its next run.` : `${name} is running.`),
    );
    going.current = false;
  };
  const waits = waiting.state === 'ready' ? waiting.value.filter((w) => !w.moves).length : 0;
  if (!isDraft)
    return (
      <Scroll className="liv" role="complementary" aria-label="Go live" data-near>
        <h3>Version {version} has everything</h3>
        <p>Change a setting, and you get a draft to try before it goes live.</p>
      </Scroll>
    );
  return (
    <Scroll className="liv" role="complementary" aria-label="Go live" data-near>
      <h3>{yours ? 'Put it in your code' : version ? 'Use the draft' : 'Turn it on'}</h3>
      <ul>
        {stops.length ? (
          stops.map((s) => (
            <li className="stop" key={s.words}>
              <Sign of="close" />
              <span>{s.words}</span>
            </li>
          ))
        ) : (
          <li className="ok">
            <Sign of="yes" />
            <span>No check stops it</span>
          </li>
        )}
        {waits > 0 && (
          <li>
            <Sign of="past" />
            <span>
              {plural(waits, 'run')} waiting for a person
              <small>A run goes on with version {version}, unless you move it.</small>
            </span>
          </li>
        )}
      </ul>
      {yours ? (
        <>
          <p>
            This agent is in your schema, and your schema is in your code. Copy the text, put it in, and deploy. Studio
            keeps your draft until then.
          </p>
          <div className="row">
            <button
              type="button"
              className="btn go"
              disabled={stops.length > 0}
              onClick={() => copy(schemaText(kit, agent), 'Copied. Paste it into your schema and deploy.')}
            >
              <Sign of="copy" />
              Copy the schema
            </button>
            <button
              type="button"
              className="btn"
              disabled={!agent.instructions}
              onClick={() => copy(agent.instructions, 'Copied.')}
            >
              <Sign of="copy" />
              Copy the instructions
            </button>
          </div>
        </>
      ) : (
        <>
          <p>You made this one in Studio, so it can go live from here.</p>
          <div className="row">
            <button
              type="button"
              className="btn go"
              disabled={stops.length > 0}
              onClick={use}
            >
              {version ? 'Use from the next run' : 'Turn it on'}
            </button>
          </div>
        </>
      )}
    </Scroll>
  );
}

function Waiting({ agent }: { agent: Agent }) {
  const service = useService('agents');
  const act = useAct();
  const waiting = useAsk('agents', (s) => s.waiting(agent.uid), [agent.uid]);
  return (
    <Answer of={waiting}>
      {(runs) =>
        runs.length ? (
          <Scroll className="grow">
            <Section
              title="Waiting for a person"
              note="Each goes on with the version it started with. Move one, and it goes on with the next version once that goes live."
            >
              <div className="lns">
                {runs.map((r) => (
                  <Toggle
                    key={r.id}
                    name={`${r.on}, ${r.id}`}
                    note={`For ${r.who}. ${r.what}. ${r.moves ? 'Goes on with the next version' : `Stays on version ${r.version}`}`}
                    checked={r.moves}
                    onChange={(on) => act(() => service.move(agent.uid, r.id, on), '')}
                  />
                ))}
              </div>
            </Section>
          </Scroll>
        ) : (
          <div className="nth">
            <Sign of="past" />
            <h2>Nothing waits</h2>
            <p>When a run asks somebody something, it&apos;s here until they answer.</p>
          </div>
        )
      }
    </Answer>
  );
}
