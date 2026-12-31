'use client';

import Link from 'next/link';
import { useState } from 'react';
import { Hero } from '../page-parts';
import { RAMP } from '../paper/colors';
import type { Picture } from '../paper/types';
import { useEvery } from '../ui';

/** Identity ring locking cleanly around tenant sessions. */
export function AuthHero() {
  const [step, setStep] = useState(0);
  useEvery(2200, () => setStep((s) => s + 1));
  const picture: Picture = {
    view: (w) => (w > 620 ? { x: 0.56, rx: 0.52, seed: 101 } : { x: 0.5, rx: 0.46, seed: 101 }),
    sheets: [
      { id: 'ring', t: 0.04, c: '#86d3c6', outline: true },
      ...Array.from({ length: 9 }, (_, i) => ({
        id: i,
        t: 0.12 + i * 0.082,
        c: RAMP[(i + step) % RAMP.length],
      })),
    ],
  };
  return (
    <Hero
      title="Auth built into your data."
      lead="Passkeys, 2FA, and orgs with zero drift."
      action={
        <Link className="btn go" href="#methods">
          Explore auth
        </Link>
      }
      picture={picture}
    />
  );
}
