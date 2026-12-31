'use client';

import { useState } from 'react';
import { RAMP, RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { Cells, Code, Options, Segmented, type Tone } from '../ui';

/* ---------- how Lotaki fits vs traditional multi-tenancy ---------- */

const MODELS = ['Shared tables', 'DB per tenant', 'Lotaki native'] as const;
const MODEL_NOTES = [
  'One tenant_id column keeps idle costs low, until a missed WHERE leaks data, one loud customer saturates I/O, or a single tenant asks to restore yesterday.',
  'Spinning up one Postgres database per customer isolates data, but thousands of idle orgs drain RAM, connection pools, and schema migrations fail halfway.',
  'Lotaki puts an 8-byte tenant prefix on every key, index, and log record inside one engine. You get hard isolation, near-zero idle cost, and single-tenant restores together.',
];
const MODEL_ROWS: Record<number, [area: string, outcome: string, tone: 'k' | 'a' | 'n'][]> = {
  0: [
    ['Isolation', 'Missed WHERE leaks', 'n'],
    ['Idle org cost', 'Low memory', 'k'],
    ['Noisy neighbor', 'Shared queue stalls', 'n'],
    ['Schema change', 'One migration', 'k'],
    ['1-org restore', 'Manual row surgery', 'n'],
    ['Shared tables', 'Direct joins', 'k'],
  ],
  1: [
    ['Isolation', 'Separate instances', 'k'],
    ['Idle org cost', 'High RAM & pools', 'n'],
    ['Noisy neighbor', 'Still shares host I/O', 'a'],
    ['Schema change', 'N migrations can drift', 'n'],
    ['1-org restore', 'Per-DB backup', 'k'],
    ['Shared tables', 'Duplicated per DB', 'n'],
  ],
  2: [
    ['Isolation', 'Key prefix + typed API', 'k'],
    ['Idle org cost', 'Writers close cleanly', 'k'],
    ['Noisy neighbor', 'Fair turns + lane caps', 'k'],
    ['Schema change', 'Coordinated via home', 'k'],
    ['1-org restore', 'Exact WAL moment', 'k'],
    ['Shared tables', 'Stored once in home', 'k'],
  ],
};

export function FitChapter() {
  const [picked, setPicked] = useState(2);
  const picture: Picture = {
    view: { seed: 122 },
    sheets: [
      ...pile(4, (i) => ({ c: TEAL[i] }), 0.38),
      ...[0, 1, 2].map((i) => ({
        id: 20 + i,
        t: 0.5 + i * 0.1,
        c: i === 2 ? SUN[1] : RED[i + 1],
        outline: i !== picked,
      })),
    ],
    caption: 'No more trading security for low idle cost. Both come from the same storage format.',
  };

  return (
    <Chapter
      id="fit"
      picture={picture}
      title={
        <>
          <span>Neither shared-table risk nor database sprawl.</span> Tenants are built into the
          engine.
        </>
      }
    >
      <div className="win fg">
        <Segmented
          className="flat tri"
          label="Multi-tenancy architecture"
          options={[...MODELS]}
          value={picked}
          onPick={setPicked}
        />
        <table>
          <thead>
            <tr>
              <th>Dimension</th>
              <th>What happens</th>
            </tr>
          </thead>
          <tbody>
            {MODEL_ROWS[picked].map(([area, outcome, tone]) => (
              <tr key={area}>
                <td className="pl">{area}</td>
                <td className={tone}>{outcome}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <p className="nt" role="status">
          {MODEL_NOTES[picked]}
        </p>
      </div>
    </Chapter>
  );
}

/* ---------- how multi-tenancy works under the hood ---------- */

const MECHANICS: {
  name: string;
  tag: string;
  lang: 'rust' | 'toml';
  code: string;
  why: string;
}[] = [
  {
    name: 'Key-prefixed storage & typed API',
    tag: '8-byte ID',
    lang: 'rust',
    code: `// Every key starts with tenant ID
let acme = db
    .tenant("acme")
    .as_person(ann.id);

// Missing tenant -> Error::NoTenant
// Cross-tenant Row<T> -> refused`,
    why: 'Every row, index entry, unique key, link, and WAL record starts with an immutable 8-byte tenant number. A typo cannot spawn an empty tenant, and saving a Row<T> loaded from another tenant is rejected automatically.',
  },
  {
    name: 'Independent lanes & fair turns',
    tag: 'Fair shares',
    lang: 'toml',
    code: `profile = "tenants"
memory = "8GB"
lanes = 8

# Per-tenant caps & weights
share = 4
max_writes = 2000
max_live = 500`,
    why: 'Tenants spread across independent commit threads and files. Weighted turn-taking keeps a heavy customer from starving logins or health checks, and if one tenant’s search indexer falls behind, only its own writes slow down.',
  },
  {
    name: 'Shared home tables & local uniques',
    tag: 'Tenant 1',
    lang: 'rust',
    code: `// Tenant 1 = home (shared catalog)
// Tenant 2 = installation accounts
// Tenant 16+ = customer orgs

#[unique] // scoped inside 1 tenant
slug: String,`,
    why: 'Shared tables like plans, templates, and currencies live once in home and are read at one consistent moment alongside each tenant’s lane. Two customers can share identical unique slugs or add runtime custom tables without colliding.',
  },
  {
    name: 'Per-tenant keys & single restore',
    tag: '#[sealed]',
    lang: 'rust',
    code: `#[derive(Table, Clone)]
struct Invoice {
    #[sealed]
    margin: Decimal<2>, // org key
    #[personal]
    email: Guarded<String>, // user
}`,
    why: 'Mark sensitive org columns #[sealed] for per-tenant keys and #[personal] for per-person GDPR erasure. Continuous WAL backups restore one tenant to any second, carrying only its keys and erased-key list.',
  },
  {
    name: 'Zero-downtime live tenant moves',
    tag: 'Atomic flip',
    lang: 'toml',
    code: `# Move a hot org to its own lane:
# 1. Copy snapshot + follow WAL
# 2. Brief write pause & flush
# 3. Flip 1 owner record in home
# Branches, history & tokens stay`,
    why: 'When one customer outgrows its lane, Lotaki moves its rows, branches, history, timelines, and write keys together and switches ownership in one atomic home record. Saved client positions keep working with zero duplicate jobs.',
  },
];

export function HowItWorksChapter() {
  const [picked, setPicked] = useState(0);
  const item = MECHANICS[picked];
  const picture: Picture = {
    view: { seed: 123, x: 0.44, rx: 0.4, y: 0.52, ry: 0.4 },
    sheets: [
      ...pile(4, (i) => ({ c: TEAL[i] }), 0.34),
      ...MECHANICS.map((_, i) => ({
        id: 30 + i,
        t: 0.46 + i * 0.09,
        c: i === picked ? SUN[1] : RAMP[(i + 1) % RAMP.length],
        ...(i === picked ? { x: 0.26, y: 0.08, lift: 0.16 } : { outline: true }),
      })),
    ],
    caption: `${item.name}: isolation, fairness, and mobility enforced by the storage core.`,
  };

  return (
    <Chapter
      id="mechanics"
      picture={picture}
      title={
        <>
          <span>How multi-tenancy works inside Lotaki.</span> One format from disk keys to live
          moves.
        </>
      }
    >
      <div className="two">
        <Options
          label="Multi-tenancy mechanics"
          options={MECHANICS.map((m) => ({ name: m.name, note: m.tag, tone: 'mu' }))}
          value={picked}
          onPick={setPicked}
        />
        <div className="flu">
          <Code label="Tenant storage mechanic" lang={item.lang} text={item.code} />
          <p className="nt" role="status">
            {item.why}
          </p>
        </div>
      </div>
    </Chapter>
  );
}

/* ---------- how it maps to real use cases today ---------- */

const USE_CASES: {
  name: string;
  tag: string;
  tone: Tone;
  lang: 'rust' | 'toml';
  code: string;
  why: string;
}[] = [
  {
    name: 'B2B SaaS workspaces',
    tag: '10 to 100k+ orgs',
    tone: 'k',
    lang: 'rust',
    code: `// Every new org starts with admin
db.tenants()
    .create("northwind")
    .admin(mia)
    .await?;
// Idle free orgs drop RAM to ~0`,
    why: 'One installation account joins multiple customer workspaces without duplicating passwords. Idle free-tier workspaces close their search writers and release memory, while paid orgs get higher fair-share weights and runtime custom roles.',
  },
  {
    name: 'Multi-customer AI agent platforms',
    tag: 'Isolated runs',
    tone: 'k',
    lang: 'toml',
    code: `profile = "agents"
# Hard monthly cap per customer
agents.tenant_budget_usd = 250
agents.customer_budget_usd = 500`,
    why: 'Every customer gets isolated vector and full-text indexes, private approval branches, per-run row caps, and monthly USD caps. A prompt-injected agent in one workspace can never search another customer’s docs or exhaust their budget.',
  },
  {
    name: 'Healthcare, legal & fintech',
    tag: 'Regulated',
    tone: 'a',
    lang: 'toml',
    code: `# Floor no tenant can disable
access.least.edits = true
access.least.reads = true
access.least.refused = true`,
    why: 'Combine #[sealed] tenant encryption, #[personal] per-person erasure (erasing Ann in Org A leaves her intact in Org B), mandatory audit floors no tenant admin can turn off, and single-tenant point-in-time restores.',
  },
  {
    name: 'Agencies & white-label platforms',
    tag: 'Shared catalog',
    tone: 'k',
    lang: 'rust',
    code: `// Templates live once in home;
// each client org has its own lane
let client = db
    .tenant("studio-west")
    .as_person(user.id);`,
    why: 'Serve shared pricing, templates, or country tables once from home while giving every client isolated custom tables, branded permissions, and independent backups ready to graduate to a dedicated lane or host.',
  },
];

export function UseCasesChapter() {
  const [picked, setPicked] = useState(0);
  const item = USE_CASES[picked];
  const picture: Picture = {
    view: { seed: 124 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i + 1] }), 0.46),
      ...USE_CASES.map((_, i) => ({
        id: 40 + i,
        t: 0.56 + i * 0.08,
        c: SUN[i % SUN.length],
        outline: i !== picked,
      })),
    ],
    caption: `${item.name}: one set of tenant primitives covers SaaS, AI agents, and regulated apps.`,
  };

  return (
    <Chapter
      id="use-cases"
      picture={picture}
      title={
        <>
          <span>Mapped to how teams build today.</span> From free-tier SaaS to regulated AI fleets.
        </>
      }
    >
      <div className="two">
        <Options
          label="Multi-tenancy use cases"
          options={USE_CASES.map((u) => ({ name: u.name, note: u.tag, tone: u.tone }))}
          value={picked}
          onPick={setPicked}
        />
        <div className="flu">
          <Code label="Use case setup" lang={item.lang} text={item.code} />
          <p className="nt" role="status">
            {item.why}
          </p>
        </div>
      </div>
    </Chapter>
  );
}

/* ---------- scaling path without rewriting application code ---------- */

const SCALE_ROWS: [stage: string, what: string, codeChange: string][] = [
  ['1. One lane', 'Single folder, one commit thread', 'None'],
  ['2. Many lanes', 'Independent commit threads & files', 'Config only'],
  ['3. HA copies (v1.1)', 'Read replicas & automatic failover', 'None'],
  ['4. Multi-machine (v2.0)', 'Live tenant moves across nodes', 'None'],
  ['5. Huge tenant (v2.0)', 'Split one giant org across lanes', 'None'],
];

export function ScaleChapter() {
  const picture: Picture = {
    view: { seed: 125 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i] }), 0.44),
      { id: 50, t: 0.6, c: SUN[1] },
      { id: 51, t: 0.72, c: SUN[2] },
    ],
    caption: 'Day-one tenant boundaries let you grow from one folder to clusters without rewrites.',
  };

  return (
    <Chapter
      id="scale"
      picture={picture}
      title={
        <>
          <span>Scale from one folder to a cluster</span> without rewriting your queries.
        </>
      }
    >
      <div className="win fg">
        <table>
          <thead>
            <tr>
              <th>Stage</th>
              <th>What changes</th>
              <th>App code</th>
            </tr>
          </thead>
          <tbody>
            {SCALE_ROWS.map(([stage, what, codeChange]) => (
              <tr key={stage}>
                <td className="pl">{stage}</td>
                <td className="mu">{what}</td>
                <td className="k">{codeChange}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <Cells
        cells={[
          [
            'hard-drive',
            'Three day-one guarantees',
            'Order stays inside each tenant, every key carries its tenant ID, and disk layout uses lanes from the start so steps 1 through 4 never rewrite files.',
          ],
          [
            'server',
            'Zero idle tax as you grow',
            'Small customers skip dedicated index files until they grow past a few thousand rows, and quiet tenants close search writers automatically.',
          ],
        ]}
      />
    </Chapter>
  );
}
