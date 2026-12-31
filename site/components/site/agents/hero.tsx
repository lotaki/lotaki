'use client';

import Link from 'next/link';
import { useState } from 'react';
import { Hero } from '../page-parts';
import { RAMP } from '../paper/colors';
import type { Picture } from '../paper/types';
import { useEvery } from '../ui';

/** What an agent is made of stays put, and memories come and go on top. */
export function AgentsHero() {
  const [first, setFirst] = useState(0);
  useEvery(3000, () => {
    if (scrollY < innerHeight) setFirst(first + 1);
  });
  const picture: Picture = {
    view: (w) => (w > 620 ? { x: 0.58, rx: 0.56, seed: 41 } : { x: 0.5, rx: 0.46, seed: 41 }),
    sheets: [
      ...['#0f3140', ...RAMP.slice(0, 5)].map((c, i) => ({ id: i, t: 0.05 + i * 0.075, c })),
      ...[0, 1, 2, 3, 4].map((i) => ({
        id: `memory ${first + i}`,
        t: 0.5 + i * 0.082,
        c: RAMP[5 + ((first + i) % 5)],
      })),
    ],
  };
  return (
    <Hero
      title="An agent gets a name, a boss and a memory."
      lead="Lotaki treats it as a user, so you can see what it read, what it believed and what it changed."
      action={
        <Link className="btn go" href="/how-it-works">
          See how it&apos;ll work
        </Link>
      }
      picture={picture}
    />
  );
}
