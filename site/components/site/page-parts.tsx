import type { ReactNode } from 'react';
import { RAMP } from './paper/colors';
import { Relief } from './paper/relief';
import type { Picture } from './paper/types';
import { MotionButton } from './ui';

/** The top of a sub page. */
export function Hero({
  title,
  lead,
  action,
  picture,
}: {
  title: string;
  lead: string;
  action: ReactNode;
  picture: Picture;
}) {
  return (
    <div className="top sub">
      <div>
        <h1>
          {title}
          <span>{lead}</span>
        </h1>
        <div className="row">
          {action}
          <MotionButton className="btn" />
        </div>
      </div>
      <div className="hill">
        <Relief picture={picture} />
      </div>
    </div>
  );
}

export const Simulation = () => (
  <p className="note">
    Lotaki is still in design. Every example here is a simulation with made-up data.
  </p>
);

const PILE = Array.from({ length: 12 }, (_, i) => ({
  id: i,
  t: 0.02 + i * 0.075,
  c: RAMP[i % RAMP.length],
}));

/** The pale panel each page ends on. `seed` picks the hill behind it, so no two pages share one. */
export function Closing({
  title,
  lead,
  actions,
  points,
  seed,
}: {
  title: string;
  lead: string;
  actions: ReactNode;
  points: [title: string, body: ReactNode][];
  seed: number;
}) {
  return (
    <section className="fin" id="follow" aria-label={title}>
      <Relief picture={{ sheets: PILE, view: { y: 0.52, rx: 0.52, ry: 0.46, scale: 0.8, seed } }} />
      <div className="cta">
        <div>
          <h2>
            {title}
            <span>{lead}</span>
          </h2>
          <div className="row">{actions}</div>
        </div>
        <ul>
          {points.map(([name, body]) => (
            <li key={name}>
              <h3>{name}</h3>
              {typeof body === 'string' ? <p>{body}</p> : body}
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}
