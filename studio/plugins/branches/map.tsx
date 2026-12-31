'use client';

import { Go, num, plural, useStudio } from '@lotaki/studio/ui';
import type { CSSProperties } from 'react';
import { MAIN, undecided, type Branches } from './share';
import { lanesOf, paperOf } from './words';

const DAYS = ['Today', 'Yesterday', '2 days ago'];

/** Every branch as a strip that leaves its parent where it was made. From left to right is the log. */
export function BranchMap({
  all: { branches, lsn, days },
  open,
}: {
  all: Branches;
  /** The one you're looking at. */
  open?: string;
}) {
  const { branch: here } = useStudio();
  const lanes = lanesOf(branches);
  const last = Math.max(lsn, ...lanes.map((l) => l.branch.from + 14));
  const start = Math.min(days[0], ...lanes.map((l) => l.branch.from)) - 40;
  const at = (lsn: number) => `${((lsn - start) / (last + 6 - start)) * 100}%`;
  return (
    <div className="bmp win" role="group" aria-label="The branches, by where they started">
      <div className="bml trunk">
        <span className="bmn">
          <b>{MAIN}</b>
          <small>LSN {num(lsn)}</small>
        </span>
        <span className="bmt" aria-hidden="true">
          {days.map(
            (lsn, i) =>
              lsn > start && (
                <i key={lsn} className="day" style={{ left: at(lsn) }}>
                  <small>{DAYS[i]}</small>
                </i>
              ),
          )}
          <i className="line" />
        </span>
      </div>
      <ul>
        {lanes.map(({ branch, depth }, i) => {
          const up = i - lanes.findIndex((l) => l.branch.name === branch.parent);
          const marks = [...new Set(branch.marks.map(at))].slice(0, 40);
          const choices = undecided(branch).length;
          return (
            <li key={branch.name}>
              <Go
                className="bml"
                page="branches"
                rest={[branch.name]}
                aria-current={branch.name === open || undefined}
                style={
                  {
                    '--c': paperOf(branches, branch.name),
                    '--x': at(branch.from),
                    '--rise': up,
                    '--in': depth,
                  } as CSSProperties
                }
              >
                <span className="bmn">
                  <b>{branch.name}</b>
                  <small>
                    {branch.name === here ? "You're in it" : `By ${branch.by}`}
                    {', '}
                    {plural(branch.difference.length, 'row')}
                  </small>
                </span>
                <span className="bmt" aria-hidden="true">
                  <i className="stem" />
                  <i className="strip" />
                  {marks.map((left) => (
                    <i key={left} className="mark" style={{ left }} />
                  ))}
                </span>
                {choices > 0 && <em>{choices} to choose</em>}
              </Go>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
