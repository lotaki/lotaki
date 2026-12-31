'use client';

import Link from 'next/link';
import { useState } from 'react';
import { Hero } from '../page-parts';
import { RAMP } from '../paper/colors';
import type { Picture } from '../paper/types';
import { useEvery } from '../ui';

/** Two editing streams converging cleanly onto one shared stack. */
export function CrdtHero() {
  const [merged, setMerged] = useState(false);
  useEvery(2400, () => setMerged((m) => !m));
  const picture: Picture = {
    view: (w) => (w > 620 ? { x: 0.56, rx: 0.52, seed: 81 } : { x: 0.5, rx: 0.46, seed: 81 }),
    sheets: [
      ...Array.from({ length: 5 }, (_, i) => ({
        id: i,
        t: 0.06 + i * 0.08,
        c: RAMP[i % 4],
      })),
      ...[0, 1, 2].map((i) => ({
        id: 10 + i,
        t: 0.52 + i * 0.1,
        c: RAMP[5 + i],
        x: merged ? 0 : (i % 2 === 0 ? -0.26 : 0.28),
        y: merged ? 0 : 0.08,
      })),
    ],
  };
  return (
    <Hero
      title="Conflict-free columns."
      lead="Shared docs and offline sync inside normal rows."
      action={
        <Link className="btn go" href="#types">
          See merge types
        </Link>
      }
      picture={picture}
    />
  );
}
