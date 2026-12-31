'use client';

import Link from 'next/link';
import { useState, type CSSProperties } from 'react';
import { Hero } from '../page-parts';
import { RAMP } from '../paper/colors';
import type { Picture } from '../paper/types';
import { Options } from '../ui';
import { RELEASES, type ReleaseId } from './phases';

const USES: { name: string; release: ReleaseId; index: number; why: string }[] = [
  {
    name: 'Multi-tenant SaaS app',
    release: 'v1.0',
    index: 0,
    why: 'Per-tenant key isolation, schema row/column security, ACID writes, zero-lag search, and live queries.',
  },
  {
    name: 'AI assistant & cited RAG',
    release: 'v1.0',
    index: 0,
    why: 'Hybrid text, vector, and graph recall packed into your exact token budget after permission checks.',
  },
  {
    name: 'Autonomous AI agents',
    release: 'v1.0',
    index: 0,
    why: 'Commit-path guardrails, isolated approval branches, durable crash-safe runs, and one-click undo.',
  },
  {
    name: 'Realtime collaborative workspace',
    release: 'v1.0',
    index: 0,
    why: 'Live query subscriptions, CRDT merging tables, shared documents, presence, and file storage.',
  },
  {
    name: 'Zero-downtime HA cluster',
    release: 'v1.1',
    index: 1,
    why: 'Streaming read replicas, three-node quorum durability, and automatic failover with zero code changes.',
  },
  {
    name: 'BI dashboards & SQL tooling',
    release: 'v1.2',
    index: 2,
    why: 'Standard SQL and Postgres wire protocol compatibility so existing BI tools connect directly.',
  },
  {
    name: 'Enterprise SSO & governance',
    release: 'v1.2',
    index: 2,
    why: 'SAML login, company directory sync, locale collations, and dynamic Studio plugins without rebuilds.',
  },
  {
    name: 'Global multi-node scale',
    release: 'v2.0',
    index: 3,
    why: 'Live tenant migration across machines, single-tenant sharding, offline sync, and WASM plugins.',
  },
];

export function Finder() {
  const [picked, setPicked] = useState(0);
  const use = USES[picked];
  const picture: Picture = {
    view: (w) => (w > 620 ? { x: 0.58, rx: 0.54, seed: 51 } : { x: 0.5, rx: 0.46, seed: 51 }),
    sheets: RELEASES.flatMap((_, r) =>
      [0, 1, 2].map((j) => {
        const idx = r * 3 + j;
        return {
          id: idx,
          t: 0.06 + idx * 0.072,
          c: RAMP[(idx + 1) % RAMP.length],
          outline: r > use.index,
        };
      }),
    ),
  };

  return (
    <>
      <Hero
        title="The Lotaki roadmap."
        lead="From single-node Rust core to global scale."
        action={
          <Link className="btn go" href="#v10">
            Explore releases
          </Link>
        }
        picture={picture}
      />
      <section id="yours" tabIndex={-1} aria-label="Find your workload">
        <div className="win yr">
          <div>
            <h2>What are you building?</h2>
            <Options
              label="What you're building"
              options={USES.map((u) => ({ name: u.name, note: u.release, tone: 'mu' }))}
              value={picked}
              onPick={setPicked}
            />
          </div>
          <div className="yp">
            <div className="yh" role="status">
              <b>
                Supported in {use.release} ({RELEASES[use.index].horizon})
              </b>
              <p>{use.why}</p>
            </div>
            <ol>
              {RELEASES.map((release, i) => {
                const included = i <= use.index;
                const color = included ? RAMP[(i * 2 + 2) % RAMP.length] : '#ffffff30';
                return (
                  <li
                    key={release.id}
                    className={included ? 'in' : undefined}
                    style={{ '--c': color } as CSSProperties}
                  >
                    <span>{release.name}</span>
                    <small>{included ? release.horizon : ''}</small>
                  </li>
                );
              })}
            </ol>
          </div>
        </div>
      </section>
    </>
  );
}
