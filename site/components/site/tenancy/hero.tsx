'use client';

import Link from 'next/link';
import { useState } from 'react';
import { Hero } from '../page-parts';
import { RAMP, SUN, TEAL } from '../paper/colors';
import type { Picture } from '../paper/types';
import { useEvery } from '../ui';

/** Separate tenant stacks resting over one shared home base, shifting smoothly across lanes. */
export function TenancyHero() {
  const [lane, setLane] = useState(0);
  useEvery(2300, () => setLane((n) => (n + 1) % 3));
  const picture: Picture = {
    view: (w) => (w > 620 ? { x: 0.56, rx: 0.52, seed: 121 } : { x: 0.5, rx: 0.46, seed: 121 }),
    sheets: [
      { id: 'home', t: 0.05, c: TEAL[0] },
      { id: 'inst', t: 0.14, c: TEAL[2] },
      ...[0, 1, 2].map((i) => ({
        id: 10 + i,
        t: 0.28 + i * 0.1,
        c: RAMP[(i + 2) % RAMP.length],
        x: i === lane ? -0.18 : 0.16,
        y: i === lane ? 0.06 : -0.04,
      })),
      ...[0, 1, 2].map((i) => ({
        id: 20 + i,
        t: 0.62 + i * 0.09,
        c: i === lane ? SUN[1] : RAMP[(i + 5) % RAMP.length],
        ...(i === lane ? { x: 0.24, y: 0.08, lift: 0.14 } : { outline: true }),
      })),
    ],
  };
  return (
    <Hero
      title="Native multi-tenancy."
      lead="Hard isolation, fair shares, zero idle cost."
      action={
        <Link className="btn go" href="#fit">
          See how it fits
        </Link>
      }
      picture={picture}
    />
  );
}
