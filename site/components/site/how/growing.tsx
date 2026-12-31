'use client';

import { useState } from 'react';
import { RED, SUN, TEAL } from '../paper/colors';
import { Relief } from '../paper/relief';
import type { Picture } from '../paper/types';
import { Code, Options, Segmented } from '../ui';

/** `piles` says where the piles stand, `rx` how wide each one is, and `each` how many sheets it has. */
const STEPS: {
  name: string;
  when: string;
  what: string;
  piles: number[];
  rx: number;
  each: number;
}[] = [
  {
    name: 'One folder',
    when: 'Phase 1',
    what: 'One commit thread and one folder on one machine.',
    piles: [0],
    rx: 0.4,
    each: 9,
  },
  {
    name: 'Several lanes',
    when: 'Phase 5',
    what: 'Many commit threads, each with its own files and its own group of customers.',
    piles: [0, 0.5],
    rx: 0.34,
    each: 6,
  },
  {
    name: 'Copies',
    when: '1.1',
    what: 'Other machines follow the log and answer reads.',
    piles: [0, 0.9],
    rx: 0.27,
    each: 5,
  },
  {
    name: 'Automatic failover',
    when: '1.1',
    what: 'A write counts once most of three machines have it.',
    piles: [-0.9, 0, 0.9],
    rx: 0.24,
    each: 5,
  },
  {
    name: 'Many machines',
    when: '2.0',
    what: 'Customers are spread over a cluster and can move while people are using them.',
    piles: [-1.1, -0.36, 0.36, 1.1],
    rx: 0.2,
    each: 4,
  },
  {
    name: 'One huge customer',
    when: '2.0',
    what: "One customer's big tables are split over lanes and machines. This is the only step that rewrites files.",
    piles: [-1.2, -0.6, 0, 0.6, 1.2],
    rx: 0.17,
    each: 4,
  },
];
const PILE_COLORS = [TEAL, SUN, RED, TEAL, SUN];
/** In these steps one pile is ahead, and the others are still catching up with it. */
const LEADER: Record<number, number> = { 2: 0, 3: 1 };

export function Growing() {
  const [step, setStep] = useState(0);
  const { piles, rx, each } = STEPS[step];
  const picture: Picture = {
    view: { seed: 17, rx, ry: 0.4 },
    sheets: piles.flatMap((x, p) =>
      Array.from({ length: each }, (_, i) => ({
        id: p * 10 + i,
        t: 0.05 + i * 0.075,
        x: x * 1.05,
        c: PILE_COLORS[p][i % PILE_COLORS[p].length],
        outline: step in LEADER && p !== LEADER[step] && i > 3,
      })),
    ),
  };
  return (
    <div className="grow2">
      <Options
        label="Steps as it grows"
        options={STEPS.map((s) => ({ name: s.name, note: s.when, tone: 'mu' }))}
        value={step}
        onPick={setStep}
      />
      <div className="gpic">
        <Relief picture={picture} />
        <p role="status">{STEPS[step].what}</p>
      </div>
    </div>
  );
}

const PROFILES = [
  {
    name: 'balanced',
    memory: '4GB',
    what: 'Most servers. This is what you get if you say nothing.',
  },
  {
    name: 'small',
    memory: '64MB',
    what: 'Devices, desktop apps and sidecars. Few threads and small caches.',
  },
  {
    name: 'writes',
    memory: '16GB',
    what: 'Events and logs. Bigger write buffers and larger groups.',
  },
  { name: 'reads', memory: '16GB', what: 'Catalogues and dashboards. Bigger caches.' },
  {
    name: 'tenants',
    memory: '8GB',
    what: 'Thousands of small customers, opened and closed quickly, with strict fair shares.',
  },
  {
    name: 'agents',
    memory: '8GB',
    what: 'Many branches and repeated questions, with shared results and tighter budgets.',
  },
];

export function Profiles() {
  const [picked, setPicked] = useState(5);
  const profile = PROFILES[picked];
  return (
    <div className="win">
      <Segmented
        className="six"
        label="Profile"
        options={PROFILES.map((p) => p.name)}
        value={picked}
        onPick={setPicked}
      />
      <Code
        label="The configuration file"
        text={`profile = <b>"${profile.name}"</b>\nmemory = "${profile.memory}"`}
      />
      <p className="nt" role="status">
        {profile.what}
      </p>
    </div>
  );
}
