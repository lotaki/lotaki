'use client';

import Link from 'next/link';
import { useState } from 'react';
import { Hero } from '../page-parts';
import { RAMP } from '../paper/colors';
import type { Picture } from '../paper/types';
import { useEvery } from '../ui';

/** Live stream sheets rising smoothly off the WAL stack. */
export function LiveHero() {
  const [tick, setTick] = useState(0);
  useEvery(1900, () => setTick((t) => t + 1));
  const picture: Picture = {
    view: (w) => (w > 620 ? { x: 0.56, rx: 0.52, seed: 91 } : { x: 0.5, rx: 0.46, seed: 91 }),
    sheets: Array.from({ length: 10 }, (_, i) => {
      const hot = i === 9 - (tick % 4);
      return {
        id: i,
        t: 0.06 + i * 0.085,
        c: RAMP[(i + 1) % RAMP.length],
        ...(hot ? { x: 0.22, y: 0.06, lift: 0.14 } : {}),
      };
    }),
  };
  return (
    <Hero
      title="Every query can go live."
      lead="One .live() call keeps every screen current."
      action={
        <Link className="btn go" href="#stream">
          Try a live stream
        </Link>
      }
      picture={picture}
    />
  );
}
