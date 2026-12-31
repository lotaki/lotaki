'use client';

import { useState, type CSSProperties } from 'react';
import { RAMP } from '../paper/colors';
import { Relief } from '../paper/relief';
import type { Picture } from '../paper/types';
import { PHASES, PREVIEWS, SIZES } from '../plan/phases';

/** Phases done or underway are solid paper. The rest are cut lines. */
const PICTURE: Picture = {
  view: { seed: 4 },
  sheets: PHASES.map((_, i) => ({
    id: i,
    t: 0.04 + i * 0.061,
    c: i ? RAMP[i % RAMP.length] : '#17607a',
    outline: i > 1,
  })),
};
export const PlanRelief = () => <Relief className="plr" picture={PICTURE} />;

/** The ramp again, with its darkest colours lightened so a thin line shows on charcoal. */
const LINES = [
  '#4b8ba6',
  '#2f8ba3',
  '#2a93a3',
  '#7cc9bd',
  '#e9e4cf',
  '#f3b65f',
  '#ee7d52',
  '#d9473f',
  '#c9485f',
  '#b0567f',
  '#7a76c4',
];

export function PhaseList() {
  const [open, setOpen] = useState<number[]>([1]);
  return (
    <ol className="lay" reversed start={PHASES.length - 1}>
      {PHASES.map((phase, i) => {
        const preview = PREVIEWS.find((p) => p.after === i);
        const isOpen = open.includes(i);
        const style = {
          '--h': `${SIZES[phase.size].height}px`,
          '--t': i ? LINES[i % LINES.length] : '#2a93a3',
        } as CSSProperties;
        const status =
          i === 0
            ? 'Medium, done'
            : i === 1
              ? "Extra large, and we're here"
              : SIZES[phase.size].name;
        return (
          <li key={phase.name} value={i} className={i <= 1 ? 'gd' : undefined} style={style}>
            {preview && (
              <p className="pv">
                <b>Preview {preview.version}</b>
                {preview.what}
              </p>
            )}
            <button
              type="button"
              aria-expanded={isOpen}
              aria-controls={`phase-${i}`}
              onClick={() => setOpen(isOpen ? open.filter((o) => o !== i) : [...open, i])}
            >
              <span>{phase.name}</span>
              <span>{status}</span>
            </button>
            <div className="m" id={`phase-${i}`} hidden={!isOpen}>
              <p>{phase.what}</p>
              <p>
                <b>It&apos;s done when</b> {phase.done}
              </p>
            </div>
          </li>
        );
      }).reverse()}
    </ol>
  );
}
