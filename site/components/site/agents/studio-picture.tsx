import type { CSSProperties } from 'react';
import { Relief } from '../paper/relief';
import type { Picture } from '../paper/types';

const PICTURE: Picture = {
  view: { seed: 47, ry: 0.44 },
  sheets: [
    { id: 'limits', t: 0.02, c: '#ee7d52', outline: true },
    ...[
      '#26265a',
      '#3b3a86',
      '#1b6377',
      '#267f8f',
      '#3f9ea5',
      '#65b8b4',
      '#8dcfc4',
      '#f7d18a',
      '#f3b65f',
      '#ee7d52',
      '#d9473f',
      '#a22a43',
    ].map((c, i) => ({ id: i, t: 0.09 + i * 0.066, c })),
  ],
};
const PARTS = [
  ['#33306b', 'Brain', 'A small model, then a large one'],
  ['#8dcfc4', 'Knowledge', '4 tables'],
  ['#f3b65f', 'Memory', '6 facts, 2 replaced'],
  ['#d9473f', 'Tools', '7'],
  ['#ee7d52', 'Limits', '$0.50 a run, asks before sending'],
];

/** A picture of the agent builder in Studio. */
export function StudioPicture() {
  return (
    <div className="prom">
      <div className="pside">
        {['Purpose', 'Brain', 'Knowledge', 'Memory', 'Limits', 'Tools'].map((name) => (
          <span key={name} className={name === 'Memory' ? 'on' : undefined}>
            {name}
          </span>
        ))}
      </div>
      <Relief picture={PICTURE} />
      <ul>
        {PARTS.map(([color, name, what]) => (
          <li key={name} style={{ '--c': color } as CSSProperties}>
            <span>{name}</span>
            <small>{what}</small>
          </li>
        ))}
      </ul>
    </div>
  );
}
