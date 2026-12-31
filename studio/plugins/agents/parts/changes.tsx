'use client';

import { flip } from '@lotaki/studio/ui';
import { useBuilding, useSheets } from '../edit';
import { Choose, Radio, Row, Section, Settings, Tick } from '../fields';
import type { PartProps } from '../points';
import { asksToSave, asksWhenFull, CHANGES, DIRECT, holds, some, writableOf } from '../share';
import { groupsOf } from './start';

export default function Changes({ agent, edit }: PartProps) {
  const { kit } = useBuilding();
  const sheet = useSheets();
  const { writes, writesAfter, change, yours } = agent;
  const saves = asksToSave(agent);
  const approves = change !== DIRECT ? 'Who approves the copy' : saves ? 'Who approves the rest' : 'Who it asks';
  const helps = [
    saves &&
      (change === DIRECT
        ? "After a stranger's text they approve what isn't ticked for that, and what it wants to remember."
        : "They see every row that's different, and approve exactly that."),
    asksWhenFull(agent) && `They're ${saves ? 'also ' : ''}asked when its prompt is full.`,
  ].filter(Boolean);
  return (
    <>
      <Section title="Where its changes go">
        <div role="radiogroup" aria-label="Where its changes go" {...sheet('changes direct', 'lns')}>
          {CHANGES.map((c, i) => (
            <Radio
              key={c.word}
              name="agent-changes"
              title={c.name}
              note={i === DIRECT && !yours ? 'Only an agent in the schema you wrote can do this.' : c.what}
              checked={change === i}
              disabled={i === DIRECT && !yours}
              onChange={() => edit({ change: i })}
            />
          ))}
        </div>
      </Section>
      <Section
        title="What it may write"
        note="Once it has read a stranger's text, everything else it wants to save waits for a person."
      >
        {writableOf(kit).length ? (
          <Settings
            label="What it may write"
            className="wr"
            head={['Column', "After a stranger's text too", 'Can hold text from']}
            rows={writableOf(kit).map((place) => {
              const on = writes.includes(place);
              const from = holds(kit, agent, place);
              return {
                key: place,
                line: { className: on ? undefined : 'off' },
                cells: [
                  <span className="nmd" key="name">
                    <Tick
                      label={`Write ${place}`}
                      checked={on}
                      onChange={() => edit({ writes: flip(writes, place) })}
                    />
                    <span>
                      <code>{place}</code>
                      <small>{kit.writable[place]}</small>
                    </span>
                  </span>,
                  on && (
                    <Tick
                      key="after"
                      label={`Write ${place} after a stranger's text`}
                      checked={writesAfter.includes(place)}
                      disabled={!yours}
                      onChange={() => edit({ writesAfter: flip(writesAfter, place) })}
                    />
                  ),
                  on && (from.length ? some(from) : 'Nobody outside'),
                ],
              };
            })}
          />
        ) : (
          <p className="non">None of these tables has a column that agents may write.</p>
        )}
        {!yours && writes.length > 0 && (
          <p className="fine">You made this one in Studio, so only the schema you wrote can allow more after a stranger&apos;s text.</p>
        )}
      </Section>
      {helps.length > 0 && (
        <Section title={approves}>
          <Row
            label="Group"
            help={helps.join(' ')}
          >
            <Choose
              label={approves}
              value={agent.approver}
              options={groupsOf(kit)}
              onPick={(approver) => edit({ approver })}
            />
          </Row>
        </Section>
      )}
    </>
  );
}
