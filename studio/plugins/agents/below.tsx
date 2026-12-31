'use client';

import {
  Answer,
  Code,
  Coloured,
  Go,
  IconButton,
  names,
  Pane,
  Scroll,
  Sign,
  useAct,
  useAsk,
  useStudio,
} from '@lotaki/studio/ui';
import { useLayoutEffect, useRef } from 'react';
import { useBuilding } from './edit';
import type { useParts } from './list';
import { blocks, hasChanges, noWord, rust, schemaText, type Agent, type checksOf } from './share';

type Found = ReturnType<typeof checksOf>;

/** Puts text where you can paste it. */
export function useCopy() {
  const act = useAct();
  return (text: string, words: string) => act(() => navigator.clipboard.writeText(text), words);
}

/** What the builder looked at, the worst first. Some of it one press puts right. */
function Checks({
  agent,
  parts,
  part,
  found: { found, fine },
}: {
  agent: Agent;
  parts: ReturnType<typeof useParts>;
  part: string;
  found: Found;
}) {
  const { edit } = useBuilding();
  return (
    <ul className="chk">
      {found.map(({ part: of, level, words, fix }) => (
        <li key={words} className={level}>
          <Sign of={level === 'stop' ? 'close' : 'warn'} />
          <span>{words}</span>
          <span className="row">
            {of !== part && (
              <Go className="lk" page="agents" rest={[agent.name, of]}>
                {parts.find((p) => p.id === of)!.title}
              </Go>
            )}
            {fix && (
              <button type="button" className="btn" onClick={() => edit(fix.edit)}>
                {fix.name}
              </button>
            )}
          </span>
        </li>
      ))}
      <li className="ok">
        <Sign of="yes" />
        <span className="mu">
          {found.length ? `The other ${fine} checks are fine` : `All ${fine} checks are fine`}
        </span>
      </li>
    </ul>
  );
}

/** The agent in the schema, with the lines you're working on lit up. */
export function Schema({ agent, part }: { agent: Agent; part?: string }) {
  const { kit } = useBuilding();
  const box = useRef<HTMLDivElement>(null);
  // the lines you're working on may be further down than fits
  useLayoutEffect(() => {
    const line = box.current!.querySelector<HTMLElement>('.hot');
    box.current!.scrollTop = line ? line.offsetTop - 30 : 0;
  }, [part, agent.uid]);
  let n = 0;
  return (
    <Scroll className="grow" ref={box}>
      <div className="cdl" tabIndex={0} role="group" aria-label="The agent in the schema">
        {blocks(kit, agent).map((block) => (
          <div key={block.name}>
            <p className="h">
              <i aria-hidden="true">{++n}</i>
              <strong>{block.name}:</strong>
            </p>
            {block.lines.map(({ word, value, part: of }) => (
              <p key={`${word} ${value}`} className={names(of === part && 'hot')}>
                <i aria-hidden="true">{++n}</i>
                <b>{word}</b>
                <span>{value}</span>
              </p>
            ))}
          </div>
        ))}
      </div>
      <div className="nw">
        <h3>Not in the schema language yet</h3>
        <ul>
          {noWord(kit, agent).map(({ words, part: of }) => (
            <li key={words} className={names(of === part && 'hot')}>
              {words}
            </li>
          ))}
        </ul>
      </div>
    </Scroll>
  );
}

function Rust({ agent }: { agent: Agent }) {
  const { kit } = useBuilding();
  const { tenant } = useStudio();
  const cases = useAsk('agents', (s) => s.cases(agent.uid), [agent.uid]);
  return (
    <Answer of={cases}>
      {({ ask }) => (
        <Scroll className="grow">
          <Code label="The agent in Rust" className="rs1">
            <Coloured text={rust(kit, agent, ask, tenant)} language="rust" />
          </Code>
        </Scroll>
      )}
    </Answer>
  );
}

/** Under the settings: what's wrong with them, and what Lotaki writes. */
export function Below({
  agent,
  parts,
  part,
  found,
  view,
  onView,
}: {
  agent: Agent;
  parts: ReturnType<typeof useParts>;
  part: string;
  found: Found;
  view: number;
  onView: (view: number) => void;
}) {
  const { kit } = useBuilding();
  const copy = useCopy();
  const stops = found.found.some((c) => c.level === 'stop');
  const count = found.found.length;
  const notes = [
    stops ? "It can't go live yet." : 'Nothing stops it from going live.',
    agent.yours
      ? `What ${hasChanges(kit, agent) ? 'the draft' : 'your schema'} says. The lines of this part are lit.`
      : 'What it would say in a schema.',
    'What has a name in Rust so far.',
  ];
  return (
    <Pane
      label="Checks and code"
      views={[
        <span key="checks">
          Checks{count > 0 && <small className={stops ? 'stop' : 'look'}>{count}</small>}
        </span>,
        'Schema',
        'Rust',
      ]}
      value={view}
      onPick={onView}
      note={notes[view]}
      actions={
        view === 1 && (
          <IconButton
            of="copy"
            label="Copy the schema"
            onClick={() => copy(schemaText(kit, agent), 'Copied. Paste it into your schema.')}
          />
        )
      }
    >
      {view === 0 ? (
        <Scroll className="grow">
          <Checks agent={agent} parts={parts} part={part} found={found} />
        </Scroll>
      ) : view === 1 ? (
        <Schema agent={agent} part={part} />
      ) : (
        <Rust agent={agent} />
      )}
    </Pane>
  );
}
