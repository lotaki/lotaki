'use client';

import {
  flip,
  IconButton,
  Moments,
  Note,
  Scroll,
  Slider,
  Toggle,
  useAct,
  useService,
} from '@lotaki/studio/ui';
import { useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { useBuilding, useSheets } from '../edit';
import { Section } from '../fields';
import type { PartProps } from '../points';
import { isLimited, MEMORIES, MEMORY_IDS, OWN, RANGES, type Agent } from '../share';

export default function Memory({ agent, edit }: PartProps) {
  const { kit } = useBuilding();
  const sheet = useSheets();
  const { memories, facts, writesAfter, yours } = agent;
  const waits = memories.length > 0 && isLimited(kit, agent);
  return (
    <>
      <Section title="What it keeps" note="Without a tick it forgets, and that's often what you want.">
        <div className="lns">
          {MEMORY_IDS.map((m) => (
            <div key={m} {...sheet(`memory ${m}`)}>
              <Toggle
                name={MEMORIES[m].name}
                note={MEMORIES[m].what}
                checked={memories.includes(m)}
                onChange={() => edit({ memories: flip(memories, m) })}
              />
            </div>
          ))}
        </div>
        {!memories.length && (
          <Note of="about">It starts every run knowing nothing about the last one.</Note>
        )}
      </Section>
      {memories.length > 0 && (
        <>
          <Section title="Before it writes something down">
            <Slider
              id="agent-sure"
              label="How sure it has to be"
              range={RANGES.sure}
              value={agent.sure}
              format={(n) => `${n}%`}
              onChange={(sure) => edit({ sure })}
            />
            {waits && (
              <div className="lns">
                <Toggle
                  name="Save what it learned from a stranger's text"
                  note={
                    yours
                      ? 'Without this a person says yes to each fact first.'
                      : 'Only the schema you wrote can allow this. A person says yes to each fact first.'
                  }
                  checked={writesAfter.includes(OWN)}
                  disabled={!yours}
                  onChange={() => edit({ writesAfter: flip(writesAfter, OWN) })}
                />
              </div>
            )}
          </Section>
          <Section
            title="What it knows"
            note={
              facts.length ? (
                'Every fact is a row you can read or delete.'
              ) : (
                <>
                  Nothing yet. What it learns goes in a table called <code>{agent.name}_memory</code>.
                </>
              )
            }
          >
            {facts.length > 0 && <Beliefs agent={agent} days={kit.days} />}
          </Section>
        </>
      )}
    </>
  );
}

function Beliefs({ agent, days }: { agent: Agent; days: string[] }) {
  const today = days.length - 1;
  const service = useService('agents');
  const act = useAct();
  const [day, setDay] = useState(today);
  /** What you just forgot, which is gone from here before the answer comes back. */
  const [gone, setGone] = useState<string[]>([]);
  const list = useRef<HTMLDivElement>(null);
  const facts = agent.facts.filter((f) => f.since <= day && !gone.includes(f.what)).toReversed();
  const drop = async (what: string) => {
    const place = facts.findIndex((f) => f.what === what);
    flushSync(() => setGone([...gone, what]));
    // the row is gone, so go to the one that took its place
    const left = list.current!.querySelectorAll<HTMLElement>('.fgt');
    (left[Math.min(place, left.length - 1)] ?? list.current!.querySelector('input')!).focus({
      preventScroll: true,
    });
    if (!(await act(() => service.forget(agent.uid, what), 'Forgotten. The row is deleted.'))) setGone(gone);
  };
  return (
    <div className="lns" ref={list}>
      <Moments
        id="belief-day"
        moments={days.map((name, i) => (i === today ? `${name}, today` : name))}
        value={day}
        onChange={setDay}
      />
      <Scroll className="mem facts" role="group" aria-label="What it knows" tabIndex={0}>
        <ul>
          {facts.map((f) => {
            const replaced = f.until !== undefined && f.until <= day;
            const unsure = f.sure < agent.sure;
            return (
              <li key={f.what} className={replaced ? 'old' : unsure ? 'low' : undefined}>
                <span>
                  {f.what}
                  <small>
                    {replaced
                      ? `Replaced on ${days[f.until!]}`
                      : unsure
                        ? `Only ${f.sure}% sure, so today it wouldn't be kept`
                        : `From ${f.from}, ${f.sure}% sure`}
                  </small>
                </span>
                {day === today && !replaced ? (
                  <IconButton
                    of="remove"
                    label={`Forget: ${f.what}`}
                    tip="Forget"
                    className="fgt"
                    onClick={() => drop(f.what)}
                  />
                ) : (
                  <em>{replaced ? 'Replaced' : 'Known'}</em>
                )}
              </li>
            );
          })}
        </ul>
      </Scroll>
    </div>
  );
}
