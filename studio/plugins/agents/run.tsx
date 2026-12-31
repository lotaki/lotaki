'use client';

import { Facts, Go, names, Note, num, Sign, useHasPage } from '@lotaki/studio/ui';
import type { CSSProperties } from 'react';
import { KIND_NAMES, partColor, price, took, totalsOf, type Answers, type RunStep } from './share';

/* A run on screen: its steps, and everything about one of them. */

const inColor = (step: RunStep) => ({ '--c': partColor(step.part) }) as CSSProperties;
const STATE = { waits: 'Waits', refused: 'Refused', returned: 'Sent back' };

export const Totals = ({ steps }: { steps: RunStep[] }) => {
  const { steps: many, ms, tokens, dollars } = totalsOf(steps);
  return (
    <p className="tot">
      <span>{many === 1 ? '1 step' : `${many} steps`}</span>
      <span>{took(ms)}</span>
      <span>{num(tokens)} tokens</span>
      <span>{price(dollars)}</span>
    </p>
  );
};

/** One step after the other. Pick one to see everything about it. */
export const RunSteps = ({
  steps,
  picked,
  onPick,
}: {
  steps: RunStep[];
  /** None before the first one came in. */
  picked?: string;
  onPick: (id: string) => void;
}) => (
  <ol className="sps">
    {steps.map((s) => (
      <li key={s.id} className={names(s.id === picked && 'on')}>
        <button type="button" aria-pressed={s.id === picked} onClick={() => onPick(s.id)}>
          <i style={inColor(s)} />
          <span>
            <b>{s.name}</b>
            <small>
              {KIND_NAMES[s.kind]}. {s.about}
            </small>
          </span>
          <em className={s.state}>
            {s.state === 'done' ? took(s.ms) : STATE[s.state]}
            {s.cost > 0 && <small>{price(s.cost)}</small>}
          </em>
        </button>
      </li>
    ))}
  </ol>
);

/** What went in and came out of a step, what it read and changed, and the setting that decided it. */
export function StepDetail({
  agent,
  step,
  onAnswer,
}: {
  /** Its name, for the link to the setting. */
  agent: string;
  step: RunStep;
  onAnswer: (answer: Answers[string]) => void;
}) {
  const hasTables = useHasPage('tables');
  const { ask, tokens, state } = step;
  const facts: [string, string][] = [
    ['Took', state === 'waits' ? 'Waiting' : took(step.ms)],
    ['Tokens in', num(tokens?.in ?? 0)],
    ['Out', num(tokens?.out ?? 0)],
    ['Cost', price(step.cost)],
  ];
  return (
    <div className="std">
      <h3>{step.name}</h3>
      <p>{step.about}</p>
      <Facts className="nums" of={facts} />
      {step.note && <Note of="about">{step.note}</Note>}
      {step.input && (
        <>
          <h4>In</h4>
          <pre>{step.input}</pre>
        </>
      )}
      {step.output && (
        <>
          <h4>Out</h4>
          <pre>{step.output}</pre>
        </>
      )}
      {step.changed.length > 0 && (
        <>
          <h4>{state === 'done' ? 'It changed' : 'It wants to change'}</h4>
          <table className="df">
            <tbody>
              {step.changed.map(({ cell, before, after }) => (
                <tr key={cell}>
                  <th scope="row">
                    <code>{cell}</code>
                  </th>
                  <td className="mu">{before}</td>
                  <td>{after}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      {ask && (
        <div className="aks">
          <h4>
            {state === 'waits'
              ? ask.who
                ? `Asks ${ask.who}`
                : 'Has to ask, and nobody is named'
              : state === 'returned'
                ? 'You sent this back'
                : 'You approved this'}
          </h4>
          <Facts of={ask.shows} />
          {state === 'waits' && (
            <>
              <p className="row">
                <button type="button" className="btn go" onClick={() => onAnswer('approved')}>
                  {ask.what}
                </button>
                <button type="button" className="btn" onClick={() => onAnswer('returned')}>
                  Send it back
                </button>
              </p>
              <small className="mu">You answer for them here. In a test nothing is sent.</small>
            </>
          )}
        </div>
      )}
      {step.rows.length > 0 && (
        <>
          <h4>It read</h4>
          <ul className="rd1">
            {step.rows.map(({ name, table, key, columns }) => (
              <li key={name}>
                <Sign of="tables" />
                <span>
                  {hasTables ? (
                    <Go className="lk" page="tables" rest={key ? [table, key] : [table]}>
                      {name}
                    </Go>
                  ) : (
                    name
                  )}
                  <small>{columns}</small>
                </span>
              </li>
            ))}
          </ul>
        </>
      )}
      <h4>Decided by</h4>
      <Go className="by" page="agents" rest={[agent, step.part]}>
        <i style={inColor(step)} />
        <span>{step.by}</span>
        <Sign of="next" />
      </Go>
    </div>
  );
}
