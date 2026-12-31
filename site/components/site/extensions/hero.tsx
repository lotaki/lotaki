'use client';

import Link from 'next/link';
import { useState } from 'react';
import { Hero } from '../page-parts';
import { RAMP } from '../paper/colors';
import type { Picture } from '../paper/types';
import { useEvery } from '../ui';

/** Plug-in sheets docking onto a steady core stack. */
export function ExtensionsHero() {
  const [step, setStep] = useState(0);
  useEvery(2000, () => setStep((n) => n + 1));
  const picture: Picture = {
    view: (w) => (w > 620 ? { x: 0.58, rx: 0.54, seed: 71 } : { x: 0.5, rx: 0.46, seed: 71 }),
    sheets: [
      ...Array.from({ length: 5 }, (_, i) => ({
        id: i,
        t: 0.06 + i * 0.08,
        c: RAMP[i % 4],
      })),
      ...Array.from({ length: 5 }, (_, i) => ({
        id: 10 + i,
        t: 0.5 + i * 0.085,
        c: RAMP[4 + ((i + step) % 6)],
        ...(i === step % 5 ? { x: 0.24, y: 0.06, lift: 0.16 } : {}),
      })),
    ],
  };
  return (
    <Hero
      title="Extend the engine."
      lead="Every workload runs on the same public plugin API."
      action={
        <Link className="btn go" href="#catalog">
          Browse extensions
        </Link>
      }
      picture={picture}
    />
  );
}
