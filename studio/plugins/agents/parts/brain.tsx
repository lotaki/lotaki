'use client';

import { flip, IconButton, num, plural, Segmented, Sign } from '@lotaki/studio/ui';
import type { CSSProperties } from 'react';
import { flushSync } from 'react-dom';
import { useBuilding, useSheets } from '../edit';
import { Choose, NumberField, Row, Section, Settings, Tick } from '../fields';
import type { PartProps } from '../points';
import { asksWhenFull, GUARDS, HARNESSES, modelsOf, price, promptOf, RANGES, unseenBy, WHEN_LONG, type Agent } from '../share';

export default function Brain({ agent, edit }: PartProps) {
  const { kit } = useBuilding();
  const sheet = useSheets();
  const { models } = agent;
  const earlier = (model: string) => {
    const next = [...models];
    const i = next.indexOf(model);
    [next[i - 1], next[i]] = [next[i], next[i - 1]];
    flushSync(() => edit({ models: next }));
    // the first one has no button to move it, and this one may just have become that
    if (i === 1) document.getElementById(`model-${model}`)!.focus({ preventScroll: true });
  };
  return (
    <>
      <Section
        title="Models"
        note={
          models.length > 1
            ? 'It tries them in this order. It only reads what all of them may see.'
            : models.length
              ? 'It only reads what this one may see.'
              : 'It needs one before it can do anything.'
        }
      >
        <Settings
          label="Models"
          className="mdl"
          head={['Model', 'Runs on', 'A call', 'May see']}
          rows={[...models, ...modelsOf(kit).filter((m) => !models.includes(m))].map((m) => {
            const { runsOn, cost, local, what } = kit.models[m];
            const place = models.indexOf(m);
            const hidden = place < 0 ? 0 : unseenBy(kit, agent, m).length;
            return {
              key: m,
              line: sheet(`brain ${m}`, place < 0 ? 'off' : undefined),
              cells: [
                <span className="nmd" key="name">
                  <Tick
                    id={`model-${m}`}
                    label={m}
                    checked={place >= 0}
                    onChange={() => edit({ models: flip(models, m) })}
                  />
                  <span>
                    <code>{m}</code>
                    <small>{what}</small>
                  </span>
                </span>,
                runsOn,
                price(cost),
                hidden ? (
                  <span className="stop" key="sees">
                    <Sign of="warn" />
                    Not {plural(hidden, 'column')} it reads
                  </span>
                ) : local ? (
                  'Everything'
                ) : (
                  'What you listed'
                ),
              ],
              action: place > 0 && (
                <IconButton of="up" label={`Try ${m} earlier`} tip="Try it earlier" onClick={() => earlier(m)} />
              ),
            };
          })}
        />
      </Section>
      <Section title="How it works" note={HARNESSES[agent.harness].what}>
        <Segmented
          className="tri"
          label="How it works"
          options={HARNESSES.map((h) => h.name)}
          value={agent.harness}
          onPick={(harness) => edit({ harness })}
        />
      </Section>
      <Section title="One call">
        <Row id="brain-answer" label="Longest answer" help="So a call can never cost more than you expect.">
          <NumberField
            id="brain-answer"
            unit="tokens"
            range={RANGES.answer}
            value={agent.answer}
            onChange={(answer) => edit({ answer })}
          />
        </Row>
        <Row id="brain-context" label="Room for the prompt">
          <NumberField
            id="brain-context"
            unit="thousand tokens"
            range={RANGES.context}
            value={agent.context}
            onChange={(context) => edit({ context })}
          />
          <Prompt agent={agent} />
        </Row>
        <Row label="When it gets long" help={asksWhenFull(agent) && `It asks ${agent.approver}. You pick who that is under Changes.`}>
          <Choose
            label="When it gets long"
            value={String(agent.whenLong)}
            options={WHEN_LONG.map((name, i) => ({ value: String(i), name }))}
            onPick={(i) => edit({ whenLong: Number(i) })}
          />
        </Row>
        <Row label="In and out" help="Lotaki takes it out before a model sees it, and out of what it answers.">
          <Choose
            label="In and out"
            value={String(agent.guard)}
            options={GUARDS.map((name, i) => ({ value: String(i), name }))}
            onPick={(i) => edit({ guard: Number(i) })}
          />
        </Row>
      </Section>
    </>
  );
}

/** About what the prompt gets filled with, in tokens. */
function Prompt({ agent }: { agent: Agent }) {
  const sizes = promptOf(agent);
  const parts = [
    { name: 'Instructions', color: '#dcdde2', size: sizes.instructions },
    { name: 'Its tools', color: '#d9473f', size: sizes.tools },
    { name: 'What it knows', color: '#f3b65f', size: sizes.memory },
    { name: 'A row of each table', color: '#3f9ea5', size: sizes.rows },
  ].filter((p) => p.size);
  const used = parts.reduce((n, p) => n + p.size, 0);
  const all = [...parts, { name: 'Left for its steps', color: 'var(--up2)', size: Math.max(0, agent.context * 1000 - used) }];
  return (
    <>
      <div className="cb" aria-hidden="true">
        {all.map((p) => (
          <i key={p.name} style={{ flex: p.size, background: p.color }} />
        ))}
      </div>
      <ul className="cbl" aria-label="About what's in it">
        {all.map((p) => (
          <li key={p.name} style={{ '--c': p.color } as CSSProperties}>
            {p.name} <span>{num(p.size)}</span>
          </li>
        ))}
      </ul>
    </>
  );
}
