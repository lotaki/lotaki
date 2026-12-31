'use client';

import Link from 'next/link';
import { useState } from 'react';
import { Hero } from '../page-parts';
import { RAMP } from '../paper/colors';
import type { Picture } from '../paper/types';
import { useEvery } from '../ui';

/** Layered policy gates filtering what reaches each caller. */
export function PermissionsHero() {
  const [layer, setLayer] = useState(0);
  useEvery(2100, () => setLayer((n) => n + 1));
  const picture: Picture = {
    view: (w) => (w > 620 ? { x: 0.56, rx: 0.52, seed: 111 } : { x: 0.5, rx: 0.46, seed: 111 }),
    sheets: Array.from({ length: 10 }, (_, i) => ({
      id: i,
      t: 0.06 + i * 0.084,
      c: RAMP[(i + 2) % RAMP.length],
      outline: i >= 7 && (i + layer) % 2 === 0,
    })),
  };
  return (
    <Hero
      title="Every rule. One check."
      lead="Roles, shares, and quotas in every query."
      action={
        <Link className="btn go" href="#models">
          Explore access models
        </Link>
      }
      picture={picture}
    />
  );
}
