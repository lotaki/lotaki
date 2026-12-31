'use client';

import Link from 'next/link';
import { useState } from 'react';
import { Hero } from '../page-parts';
import { RAMP } from '../paper/colors';
import type { Picture } from '../paper/types';
import { useEvery } from '../ui';

/** Layered security rings around the tenant data core. */
export function SecurityHero() {
  const [step, setStep] = useState(0);
  useEvery(1800, () => setStep((n) => n + 1));
  const picture: Picture = {
    view: (w) => (w > 620 ? { x: 0.58, rx: 0.54, seed: 61 } : { x: 0.5, rx: 0.46, seed: 61 }),
    sheets: [
      { id: 'perimeter', t: 0.04, c: '#ee7d52', outline: true },
      ...Array.from({ length: 10 }, (_, i) => ({
        id: i,
        t: 0.1 + i * 0.078,
        c: RAMP[(i + step) % RAMP.length],
      })),
    ],
  };
  return (
    <Hero
      title="Secure by default."
      lead="Tenant isolation, row rules, and provable erasure."
      action={
        <Link className="btn go" href="#isolation">
          Inspect the guarantees
        </Link>
      }
      picture={picture}
    />
  );
}
