'use client';

import Link from 'next/link';
import { useState } from 'react';
import { Hero } from '../page-parts';
import { RAMP } from '../paper/colors';
import type { Picture } from '../paper/types';
import { useEvery } from '../ui';

/** Records keep landing, and the oldest sheets make room. */
export function HowHero() {
  const [newest, setNewest] = useState(11);
  useEvery(2400, () => {
    if (scrollY < innerHeight) setNewest(newest + 1);
  });
  const picture: Picture = {
    view: (w) => (w > 620 ? { x: 0.6, rx: 0.56, seed: 11 } : { x: 0.5, rx: 0.46, seed: 11 }),
    sheets: Array.from({ length: 12 }, (_, i) => {
      const record = newest - 11 + i;
      return { id: record, t: 0.05 + (0.8 * i) / 11, c: RAMP[record % RAMP.length] };
    }),
  };
  return (
    <Hero
      title="One log, and everything reads from it."
      lead="Follow a write from your code to the disk, then see what search, live screens, undo and backups do with it."
      action={
        <Link className="btn go" href="#clash">
          Start with a write
        </Link>
      }
      picture={picture}
    />
  );
}
