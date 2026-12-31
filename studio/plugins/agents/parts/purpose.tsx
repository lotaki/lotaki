'use client';

import { IconButton, num, TextField, useAct, useService } from '@lotaki/studio/ui';
import { useState } from 'react';
import { useBuilding, useSheets } from '../edit';
import { Add, Row, Section, takeOut } from '../fields';
import type { PartProps } from '../points';
import { cleanName, nameProblem, tokensOf, type Agent } from '../share';

export default function Purpose({ agent, edit }: PartProps) {
  const { kit } = useBuilding();
  const sheet = useSheets();
  const { instructions, skills } = agent;
  const tokens = tokensOf(instructions);
  return (
    <>
      <Section title="What it is">
        <Name key={agent.name} agent={agent} />
        <div {...sheet('purpose about')}>
          <Row id="agent-about" label="What it's for" help="One line. Every list of agents shows it.">
            <div className="fl">
              <input
                id="agent-about"
                autoComplete="off"
                maxLength={90}
                value={agent.about}
                onChange={(e) => edit({ about: e.target.value })}
              />
            </div>
          </Row>
        </div>
      </Section>
      <Section
        title={<label htmlFor="agent-instructions">Instructions</label>}
        note={
          tokens
            ? `About ${num(tokens)} tokens. Every call of a model pays for them.`
            : 'What it should do, step by step, and what it must never do.'
        }
      >
        <div className="fl">
          <textarea
            id="agent-instructions"
            rows={13}
            placeholder="Read the ticket and the customer. Set the topic. Write a draft of at most 120 words."
            value={instructions}
            onChange={(e) => edit({ instructions: e.target.value })}
          />
        </div>
      </Section>
      <Section title="Skills" note="Instructions, tools and knowledge under one name. It loads one when it needs it.">
        {skills.length > 0 && (
          <ul className="lns">
            {skills.map((s) => (
              <li className="ln" key={s}>
                <code>{s}</code>
                <span className="mu">{kit.skills[s]}</span>
                <IconButton
                  of="close"
                  label={`Take out ${s}`}
                  tip="Take it out"
                  onClick={(e) => takeOut(e, () => edit({ skills: skills.filter((x) => x !== s) }))}
                />
              </li>
            ))}
          </ul>
        )}
        <Add
          label="Add a skill"
          options={Object.entries(kit.skills).flatMap(([value, note]) =>
            skills.includes(value) ? [] : { value, name: value, note },
          )}
          onPick={(s) => edit({ skills: [...skills, s] })}
        />
      </Section>
    </>
  );
}

/** It gets its new name when you leave the field or press Enter, and links to the old one go on working. */
function Name({ agent: { uid, name } }: { agent: Agent }) {
  const { agents } = useBuilding();
  const service = useService('agents');
  const act = useAct();
  const [typed, setTyped] = useState<string | null>(null);
  const problem = typed === null ? '' : nameProblem(agents, uid, typed);
  const settle = async () => {
    const to = cleanName(typed ?? name);
    if (!problem && to !== name) await act(() => service.rename(uid, to), `It's called ${to} now.`);
    setTyped(null);
  };
  return (
    <Row id="agent-name" label="Name" help="Old links keep working when you change it.">
      <TextField
        id="agent-name"
        label="Name"
        quiet
        className="mono"
        value={typed ?? name}
        maxLength={18}
        spellCheck={false}
        aria-invalid={!!problem}
        aria-describedby="name-problem"
        onChange={(e) => setTyped(e.target.value)}
        onKeyDown={(e) => e.key === 'Enter' && settle()}
        onBlur={settle}
      >
        <p id="name-problem" className="pb" role="status">
          {problem && `${problem} It's still called ${name}.`}
        </p>
      </TextField>
    </Row>
  );
}
