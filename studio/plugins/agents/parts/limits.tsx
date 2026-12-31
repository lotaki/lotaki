'use client';

import { Answer, num, plural } from '@lotaki/studio/ui';
import { useBuilding, useSheets } from '../edit';
import { NumberField, Row, Section } from '../fields';
import type { PartProps } from '../points';
import { dollars, FENCE, RANGES, spread, type Limits as Fence, type Used } from '../share';

const LIMITS: {
  id: keyof Fence;
  name: string;
  unit: string;
  /** What it is of a run, and how many of those are one of these. */
  of: keyof Used;
  each: number;
  words: (n: number) => string;
}[] = [
  { id: 'steps', name: 'Steps', unit: 'steps', of: 'steps', each: 1, words: num },
  { id: 'tokens', name: 'Tokens', unit: 'thousand', of: 'tokens', each: 1000, words: num },
  { id: 'minutes', name: 'Time', unit: 'minutes', of: 'seconds', each: 60, words: (n) => `${n} s` },
  { id: 'dollars', name: 'Money', unit: 'dollars', of: 'dollars', each: 1, words: dollars },
];

export default function Limits({ agent, edit }: PartProps) {
  const { usual } = useBuilding();
  const sheet = useSheets();
  const week = usual.state === 'ready' ? usual.value : null;
  return (
    <>
      <Section
        title="For one run"
        note="The database holds it to these, whatever it's told. A lower limit also reaches runs that are already going, from their next step."
      >
        <div {...sheet(FENCE)}>
          {LIMITS.map(({ id, name, unit, of, each, words }) => {
            const limit = agent.limits[id];
            const used = week && spread(week.runs, of);
            // the longest of the two is as wide as there's room
            const most = used ? Math.max(limit * each, used.most) * 1.08 : 1;
            const at = (n: number) => `${(n / most) * 100}%`;
            return (
              <div className="lm" key={id}>
                <label htmlFor={`limit-${id}`}>{name}</label>
                <NumberField
                  id={`limit-${id}`}
                  unit={unit}
                  range={RANGES[id]}
                  value={limit}
                  onChange={(n) => edit({ limits: { ...agent.limits, [id]: Number(n.toFixed(2)) } })}
                />
                {used && (
                  <div>
                    <div className="mt" aria-hidden="true">
                      <i style={{ left: at(used.low), right: `calc(100% - ${at(used.high)})` }} />
                      <u style={{ left: at(used.most) }} />
                      <b style={{ left: at(limit * each) }} />
                    </div>
                    <small>
                      {used.low === used.high ? words(used.low) : `${words(used.low)} to ${words(used.high)}`} mostly,
                      and {words(used.most)} at most
                    </small>
                  </div>
                )}
              </div>
            );
          })}
        </div>
        <Answer of={usual}>
          {(of) => (
            <p className="fine">
              {of
                ? `From ${plural(of.runs.length, 'run')} since ${of.since}.`
                : "It hasn't run yet, so there's nothing to compare these with."}
            </p>
          )}
        </Answer>
      </Section>
      <Section title="Waiting for a person">
        <Row id="wait-days" label="At most" help="Then the run ends, and its private copy goes too.">
          <NumberField
            id="wait-days"
            unit="days"
            range={RANGES.waitDays}
            value={agent.waitDays}
            onChange={(waitDays) => edit({ waitDays })}
          />
        </Row>
        <Row id="wait-many" label="Runs that may wait">
          <NumberField
            id="wait-many"
            unit="at a time"
            range={RANGES.waitMany}
            value={agent.waitMany}
            onChange={(waitMany) => edit({ waitMany })}
          />
        </Row>
      </Section>
    </>
  );
}
