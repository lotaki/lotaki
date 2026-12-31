'use client';

import Link from 'next/link';
import { useState, type CSSProperties } from 'react';
import { RAMP } from '../paper/colors';
import type { Picture } from '../paper/types';
import { Hero } from '../page-parts';
import { Options } from '../ui';
import { PHASES, PREVIEWS } from './phases';

/** `phase` is the last one you'd need before you could try it. */
const USES: { name: string; phase: number; why: string }[] = [
  {
    name: 'A desktop app',
    phase: 2,
    why: 'It runs inside your program on the small profile, with no server.',
  },
  {
    name: 'A backend that reacts to events',
    phase: 4,
    why: 'It leans on the change feed and code that runs when a row changes.',
  },
  {
    name: 'A business app with many customers',
    phase: 5,
    why: 'Customers kept apart, access rules, transactions and search.',
  },
  {
    name: 'A shared board or a chat',
    phase: 5,
    why: 'Live queries, with changes on screen straight away.',
  },
  {
    name: 'An assistant that knows your company',
    phase: 6,
    why: 'Recall with citations, inside the access rules you already have.',
  },
  {
    name: 'A team of agents',
    phase: 7,
    why: 'Branches, limits and undo, so they can work without breaking things.',
  },
  {
    name: 'Agents that react to your data',
    phase: 11,
    why: 'Lotaki starts them itself, keeps their place and holds them to a budget.',
  },
  { name: 'A ledger', phase: 7, why: 'Exact decimals, strict transactions and full history.' },
  {
    name: 'Dashboards over big tables',
    phase: 8,
    why: 'Totals that stay up to date while data is being written.',
  },
  { name: 'Maps and field teams', phase: 9, why: 'Searches by distance and area.' },
  { name: 'A writing tool', phase: 10, why: 'Edits that merge, and seeing who else is there.' },
];

/** Phases 0 to 7 run in order, 8 and 9 follow on, and 10 doesn't need those two. The end of 11 needs them all. */
const needs = (last: number, phase: number) => phase <= (last === 10 ? 7 : last) || phase === last;

export function Finder() {
  const [picked, setPicked] = useState(4);
  const use = USES[picked];
  const preview = PREVIEWS.find((p) => p.after >= use.phase)!;
  const picture: Picture = {
    view: (w) => (w > 620 ? { x: 0.58, rx: 0.56, seed: 51 } : { x: 0.5, rx: 0.46, seed: 51 }),
    sheets: PHASES.map((_, i) => ({
      id: i,
      t: 0.04 + i * 0.063,
      c: RAMP[(i + 1) % RAMP.length],
      outline: !needs(use.phase, i),
    })).sort((a, b) => +a.outline - +b.outline || a.t - b.t),
  };
  return (
    <>
      <Hero
        title="What gets built, and in what order."
        lead="There are no dates. A phase is over when it passes its test. Phase 0 is done and phase 1 is underway."
        action={
          <Link className="btn go" href="#yours">
            Find yours
          </Link>
        }
        picture={picture}
      />
      <section id="yours" tabIndex={-1} aria-label="Find what you're building">
        <div className="win yr">
          <div>
            <h2>What are you building?</h2>
            <Options
              label="What you're building"
              options={USES.map((u) => ({ name: u.name }))}
              value={picked}
              onPick={setPicked}
            />
          </div>
          <div className="yp">
            <div className="yh" role="status">
              <b>
                Done in phase {use.phase}, and you can try it in preview {preview.version}
              </b>
              <p>{use.why}</p>
            </div>
            <ol>
              {PHASES.map((phase, i) => {
                const needed = needs(use.phase, i);
                const color = needed ? RAMP[(i + 2) % RAMP.length] : '#ffffff30';
                return (
                  <li
                    key={phase.name}
                    className={needed ? 'in' : undefined}
                    style={{ '--c': color } as CSSProperties}
                  >
                    <span>{phase.name}</span>
                    <small>
                      {!needed ? '' : i === 0 ? 'Done' : i === 1 ? 'In progress' : 'Needed'}
                    </small>
                  </li>
                );
              })}
            </ol>
          </div>
        </div>
      </section>
    </>
  );
}
