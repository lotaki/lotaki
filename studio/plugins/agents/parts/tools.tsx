'use client';

import { flip, names } from '@lotaki/studio/ui';
import { useState } from 'react';
import { useBuilding, useSheets } from '../edit';
import { Choose, Row, Section, Settings, Tick } from '../fields';
import type { PartProps } from '../points';
import { listOf, toolsOf, upper, whyAsked } from '../share';
import { groupsOf } from './start';

export default function Tools({ agent, edit }: PartProps) {
  const { kit } = useBuilding();
  const sheet = useSheets();
  const { tools, asks } = agent;
  const [picked, setPicked] = useState(() => tools.find((t) => kit.tools[t].leaves) ?? tools[0] ?? toolsOf(kit)[0]);
  const tool = kit.tools[picked];
  const has = tools.includes(picked);
  const asked = asks[picked] ?? '';
  const people = kit.groups[asked];
  const why = whyAsked(kit, agent, picked);
  const ask = (group: string) => {
    const { [picked]: _, ...others } = asks;
    edit({ asks: group ? { ...others, [picked]: group } : others });
  };
  return (
    <>
      <Section title="What it can do" note="It only knows about the tools you tick.">
        <Settings
          label="Tools"
          className="pk"
          head={['Tool', 'What it is', 'Where', 'Asks first']}
          rows={toolsOf(kit).map((t) => {
            const { name, what, kind, leaves } = kit.tools[t];
            const on = tools.includes(t);
            return {
              key: t,
              line: {
                ...sheet(`tools ${t}`, names(!on && 'off', t === picked && 'on')),
                onClick: () => setPicked(t),
              },
              cells: [
                <span className="nmd" key="name">
                  <Tick
                    label={name}
                    checked={on}
                    onChange={() => edit({ tools: flip(tools, t) })}
                  />
                  <button type="button" aria-pressed={t === picked} aria-label={`Settings of ${name}`}>
                    <code>{name}</code>
                  </button>
                </span>,
                what,
                kind,
                on && asks[t] ? <code key="asks">{asks[t]}</code> : on && leaves ? 'Nobody' : '',
              ],
            };
          })}
        />
      </Section>
      <Section
        title={<code>{tool.name}</code>}
        note={`${tool.what}. ${tool.leaves ? 'It reaches outside Lotaki.' : 'It stays inside Lotaki, so nothing leaves.'}`}
      >
        {has ? (
          <>
            {tool.leaves && (
              <Row
                label="Who is asked first"
                help={
                  asked
                    ? `${people === 1 ? '1 person is' : `${people || 'Nobody'} ${people ? 'people are' : 'is'}`} in it now.`
                    : why
                      ? `${upper(why)}, so somebody has to say yes. Pick who.`
                      : 'It goes out as soon as the agent wants it.'
                }
              >
                <Choose
                  label="Who is asked first"
                  value={asked}
                  options={[{ value: '', name: 'Nobody' }, ...groupsOf(kit)]}
                  onPick={ask}
                />
              </Row>
            )}
            {tool.to && (
              <Row label="Goes to" help="Lotaki fills it in. The model never sees it.">
                <code>{tool.to}</code>
              </Row>
            )}
            {tool.reliesOn && (
              <Row label="Asks again when" help="A yes only counts for what they saw.">
                <span className="chs">
                  {tool.reliesOn.map((place) => (
                    <span className="pfk" key={place}>
                      {place}
                    </span>
                  ))}
                  <span className="mu">{tool.reliesOn.length > 1 ? 'change' : 'changes'}</span>
                </span>
              </Row>
            )}
            {tool.sees && (
              <Row label="May be sent">
                <code className="cd">{listOf(tool.sees)}</code>
              </Row>
            )}
            <Row label="If it's cut off">
              <span>{tool.cut}</span>
            </Row>
            <Row label="Who may use it">
              <span>{tool.who}</span>
            </Row>
            <Row label="Costs">
              <span>{tool.price}</span>
            </Row>
          </>
        ) : (
          <p className="non">{agent.name} doesn&apos;t know about this one. Tick it, and it does.</p>
        )}
      </Section>
    </>
  );
}
