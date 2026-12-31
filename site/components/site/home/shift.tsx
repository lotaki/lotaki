'use client';

import { useState } from 'react';
import { RED, SUN, TEAL } from '../paper/colors';
import { Relief } from '../paper/relief';
import { pile, type Picture } from '../paper/types';
import { Segmented } from '../ui';

const ROWS: [topic: string, legacy: string, lotaki: string][] = [
  ['Access patterns', 'Breaks on ad-hoc loops', 'Bounded by tenant & budget'],
  ['Bad write at 3 AM', 'Restore wipes team edits', 'Selective per-run undo'],
  ['Search & vector sync', 'Stale index hallucinations', 'Zero-lag single snapshot'],
  ['Prompt injection', 'App checks bypassed', 'Commit-path schema rules'],
  ['Trying hypotheses', 'Slow copy or prod risk', 'Instant tenant branch'],
];

export function ShiftSection() {
  const [mode, setMode] = useState(0);
  const lotaki = mode === 1;

  const picture: Picture = {
    view: { seed: 4, y: 0.54, ry: 0.4 },
    sheets: lotaki
      ? [
          ...pile(6, (i) => ({ c: TEAL[i] }), 0.54),
          { id: 10, t: 0.64, c: SUN[0] },
          { id: 11, t: 0.74, c: SUN[2] },
        ]
      : [
          ...pile(4, (i) => ({ c: TEAL[i] }), 0.36),
          { id: 10, t: 0.48, c: RED[1], outline: true, x: 0.34, y: 0.14, lift: 0.25 },
          { id: 11, t: 0.58, c: RED[3], outline: true, x: -0.22, y: 0.18, lift: 0.35 },
          { id: 12, t: 0.68, c: SUN[1], outline: true, x: 0.26, y: 0.24, lift: 0.45 },
          { id: 13, t: 0.78, c: RED[4], outline: true, x: -0.14, y: 0.28, lift: 0.55 },
        ],
  };

  return (
    <section className="pl" id="shift" tabIndex={-1} style={{ paddingBottom: 0 }}>
      <div className="in plan">
        <div>
          <h2>
            AI changed how software works.{' '}
            <span>Databases built for predictable human traffic break under autonomous agents.</span>
          </h2>
          <p>
            Traditional databases assume fixed routes, human-paced clicks, and separate stores for
            search, vectors, and audit logs. Autonomous agents break every one of those assumptions:
            they query unpredictably, write at machine speed, and turn one bad prompt into a
            thousand broken rows overnight.
          </p>
          <Relief className="plr" picture={picture} />
        </div>
        <div>
          <p className="surf">
            <span className="mu">Under autonomous agent load</span>
            <span>{lotaki ? 'One atomic engine' : 'Fragmented legacy stack'}</span>
          </p>
          <div className="win">
            <Segmented
              className="flat"
              label="Compare under AI agent load"
              options={['Legacy stack', 'Lotaki']}
              value={mode}
              onPick={setMode}
            />
            <div className="v0">
              {ROWS.map(([topic, legacy, ours]) => (
                <div className="kv" key={topic}>
                  <span>{topic}</span>
                  <span className={lotaki ? 'k' : 'r'}>{lotaki ? ours : legacy}</span>
                </div>
              ))}
            </div>
            <p className="nt" role="status">
              {lotaki
                ? 'Rows, search, vectors, branches, and permissions share one write-ahead log, so agents scale safely without drifting state.'
                : 'When search, vectors, permissions, and backups live in separate systems, scaling autonomous agents multiplies drift and blast radius.'}
            </p>
          </div>
          <p className="aft">
            Scroll down to cut the power mid-write, branch a tenant in milliseconds, and roll back a
            bad agent run while keeping human edits intact.
          </p>
        </div>
      </div>
    </section>
  );
}
