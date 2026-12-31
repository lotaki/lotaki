'use client';

import { useState } from 'react';
import type { Language } from '../code';
import { RAMP, RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { Cells, Code, Options, Segmented, type Tone } from '../ui';

/* ---------- built-in, optional & planned catalog ---------- */

const CATALOG_TABS = ['Core plugins', 'Optional & security', 'Planned'] as const;

const CATALOG: Record<
  number,
  {
    caption: string;
    note: string;
    rows: [name: string, status: string, what: string][];
  }
> = {
  0: {
    caption: 'Core workloads ship as plugins on the exact same public interface.',
    note: 'Full-text search, vectors, graph walks, time series, CRDTs, and agents are ordinary plugins in the box. Leave out any you do not need.',
    rows: [
      ['lotaki-search', 'Core', 'Full-text, fuzzy & prefix search with zero read lag'],
      ['lotaki-vector', 'Core', 'Filtered nearest-neighbor vector search'],
      ['lotaki-graph', 'Core', 'Bidirectional relationship walks & custom rules'],
      ['lotaki-recall', 'Core', 'Token-budgeted hybrid RAG & background embeddings'],
      ['lotaki-time & geo', 'Core', 'Columnar time-series rollups & spatial search'],
      ['lotaki-docs & files', 'Core', 'CRDT merging tables, shared docs & sealed files'],
      ['lotaki-agents', 'Core', 'Durable background reactors, MCP tools & agents'],
    ],
  },
  1: {
    caption: 'Install security, identity, and domain plugins only when your product needs them.',
    note: 'Optional plugins extend Lotaki with auth, anomaly detection, model routing, and domain engines without bloating the core binary.',
    rows: [
      ['lotaki-auth', 'Optional', 'Passkeys, 2FA, OIDC, orgs, invites & impersonation'],
      ['lotaki-watch', 'Optional', 'Access-log anomaly detection with step-up limits'],
      ['lotaki-models', 'Optional', 'Shared OpenAI, Anthropic & local model providers'],
      ['lotaki-kg', 'Domain', 'Ontology-checked knowledge graph & source imports'],
    ],
  },
  2: {
    caption: 'Planned official extensions arriving across v1.2 and v2.0.',
    note: 'Upcoming extensions plug into the same stable interface, expanding BI compatibility, enterprise SSO, memory compression, and WASM sandboxing.',
    rows: [
      ['lotaki-sql & pg', 'v1.2', 'Standard SQL & Postgres wire protocol for BI tools'],
      ['lotaki-digest', 'v1.2', 'Layered hierarchical memory summaries for agents'],
      ['lotaki-export', 'v1.2', 'Continuous analytical & CDC exports to object storage'],
      ['lotaki-saml', 'v1.2', 'Enterprise SAML SSO & SCIM directory sync'],
      ['WASM runtime', 'v2.0', 'Hot-loadable sandboxed plugins in any WASM language'],
    ],
  },
};

export function CatalogChapter() {
  const [tab, setTab] = useState(0);
  const group = CATALOG[tab];
  const picture: Picture = {
    view: { seed: 72 },
    sheets: [
      ...pile(4, (i) => ({ c: TEAL[i + 1] }), 0.34),
      ...group.rows.map((_, i) => ({
        id: 20 + i,
        t: 0.44 + i * 0.075,
        c: tab === 2 ? RAMP[(i + 5) % RAMP.length] : tab === 1 ? SUN[i % SUN.length] : TEAL[Math.min(6, i + 1)],
        outline: tab === 2,
      })),
    ],
    caption: group.caption,
  };

  return (
    <Chapter
      id="catalog"
      picture={picture}
      title={
        <>
          <span>Built-in, optional, and planned.</span> Every extension uses one clean interface.
        </>
      }
    >
      <div className="win fg">
        <Segmented
          className="flat tri"
          label="Extension category"
          options={[...CATALOG_TABS]}
          value={tab}
          onPick={setTab}
        />
        <table>
          <thead>
            <tr>
              <th>Extension</th>
              <th>Tier</th>
              <th>What it adds</th>
            </tr>
          </thead>
          <tbody>
            {group.rows.map(([name, status, what]) => (
              <tr key={name}>
                <td className="pl">
                  <code>{name}</code>
                </td>
                <td className={tab === 2 ? 'mu' : 'c'}>{status}</td>
                <td>{what}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <p className="nt" role="status">
          {group.note}
        </p>
      </div>
    </Chapter>
  );
}

/* ---------- what a plugin can hook into ---------- */

const PLUG_POINTS: { name: string; tag: string; lang: Language; code: string; why: string }[] = [
  {
    name: 'Tables & migrations',
    tag: 'Namespaced',
    lang: 'rust',
    code: `let db = App::open("./data")
    .plugin(Search::default())
    .plugin(KnowledgeGraph::new(
        schema,
    ))
    .await?;`,
    why: 'Each plugin owns its namespaced tables (such as kg.node and kg.edge) with forward-only numbered migrations. No other plugin can silently overwrite them.',
  },
  {
    name: 'Query sources & indexes',
    tag: 'DQL & SDKs',
    lang: 'rust',
    code: `acme.ask_text(
    "source kg.related_to($id)
     | limit 10",
    params! { id: "S-101" },
).await?;`,
    why: 'Register custom DQL sources, pipeline steps, functions, and index kinds (in-transaction or log-backed) that automatically inherit live queries, branches, and row rules.',
  },
  {
    name: 'Before-commit hooks',
    tag: 'Atomic checks',
    lang: 'rust',
    code: `hook.on_write(Edge::TABLE)
    .declares_writes([Edge::TABLE])
    .check(|tx, edge| {
        ontology.verify(edge)
    });`,
    why: 'Validate or enrich writes inside the transaction before commit. Hooks declare touched tables up front and run in deterministic dependency order.',
  },
  {
    name: 'Row policies & workers',
    tag: 'Zero leaks',
    lang: 'rust',
    code: `policy.on_read(Edge::TABLE, |ctx, edge| {
    ctx.can_read(edge.from)
        && ctx.can_read(edge.to)
});`,
    why: 'Policies tighten visibility across every query, search hit, graph walk, and live stream. Background workers follow the WAL with transactional checkpoints.',
  },
  {
    name: 'Studio UI & routes',
    tag: 'Static bundle',
    lang: 'toml',
    code: `lotaki build --with lotaki-auth \\
    --with lotaki-kg`,
    why: 'Expose server routes under /_api/<plugin> and bundle optional Studio pages right into the server binary with strict per-page CSP hashes and zero Node runtime.',
  },
];

export function SurfaceChapter() {
  const [picked, setPicked] = useState(0);
  const point = PLUG_POINTS[picked];
  const picture: Picture = {
    view: { seed: 73, x: 0.44, rx: 0.4, y: 0.52, ry: 0.4 },
    sheets: [
      ...pile(4, (i) => ({ c: TEAL[i] }), 0.36),
      ...PLUG_POINTS.map((_, i) => ({
        id: 30 + i,
        t: 0.46 + i * 0.09,
        c: i === picked ? SUN[1] : RAMP[(i + 2) % RAMP.length],
        ...(i === picked ? { x: 0.26, y: 0.08, lift: 0.16 } : { outline: true }),
      })),
    ],
    caption: `${point.name}: plugins extend capabilities without touching storage internals.`,
  };

  return (
    <Chapter
      id="surface"
      picture={picture}
      title={
        <>
          <span>Deep extension points.</span> Closed safety boundaries.
        </>
      }
    >
      <div className="two">
        <Options
          label="Extension points"
          options={PLUG_POINTS.map((p) => ({ name: p.name, note: p.tag, tone: 'mu' }))}
          value={picked}
          onPick={setPicked}
        />
        <div className="flu">
          <Code label="Plugin API example" lang={point.lang} text={point.code} />
          <p className="nt" role="status">
            {point.why}
          </p>
        </div>
      </div>
      <Cells
        cells={[
          [
            'lock',
            'Safety core stays closed',
            'Plugins can never alter the commit thread, WAL format, tenant isolation, conflict checks, permission gates, or backup streams.',
          ],
          [
            'shield-check',
            'Built to avoid plugin clashes',
            'Owned table namespaces, declared write scopes, and fixed dependency ordering prevent the cross-extension conflicts common in legacy databases.',
          ],
        ]}
      />
    </Chapter>
  );
}

/* ---------- spotlight: lotaki-auth & lotaki-watch ---------- */

const WATCH_STEPS: { name: string; tag: string; tone: Tone; what: string }[] = [
  {
    name: '1. Tell',
    tag: 'Alert only',
    tone: 'mu',
    what: 'Logs an alert in Studio with the plain-language reason. Webhooks and emails send only a safe link with zero leaked customer data.',
  },
  {
    name: '2. Ask 2FA',
    tag: 'Step-up',
    tone: 'a',
    what: 'Requires an existing second factor on the next request. If it is really Ann on a new laptop, she is back to work in ten seconds.',
  },
  {
    name: '3. Hold back',
    tag: 'Throttle',
    tone: 'a',
    what: 'Temporarily pauses bulk exports and long list queries while letting normal single-row work continue.',
  },
  {
    name: '4. Stop',
    tag: 'Lock session',
    tone: 'n',
    what: 'Applies a temporary core limit on the compromised session, key, or agent until re-authenticated, while preserving emergency rescue paths.',
  },
];

export function SpotlightChapter() {
  const [step, setStep] = useState(1);
  const current = WATCH_STEPS[step];
  const picture: Picture = {
    view: { seed: 74 },
    sheets: [
      ...pile(4, (i) => ({ c: TEAL[i + 1] }), 0.38),
      ...WATCH_STEPS.map((_, i) => ({
        id: 40 + i,
        t: 0.5 + i * 0.1,
        c: i === 3 ? RED[3] : SUN[i],
        outline: i > step,
      })),
    ],
    caption: 'lotaki-watch escalates in four reversible steps and starts in 30-day observe mode.',
  };

  return (
    <Chapter
      id="spotlight"
      picture={picture}
      title={
        <>
          <span>Real plugins, zero special privileges.</span> Auth and anomaly watch run on the same
          API.
        </>
      }
    >
      <div className="win">
        <Options
          label="Anomaly watch steps"
          options={WATCH_STEPS.map((w) => ({ name: w.name, note: w.tag, tone: w.tone }))}
          value={step}
          onPick={setStep}
        />
        <p className="nt" role="status">
          {current.what}
        </p>
      </div>
      <Cells
        cells={[
          [
            'users',
            'lotaki-auth separates identity from rights',
            'The auth plugin verifies passkeys, 2FA, and invites, while Lotaki core decides what each person can read or write. Swap auth providers without losing roles.',
          ],
          [
            'eye',
            'lotaki-watch never locks out critical work',
            'Starts in 30-day observe-only mode, respects never-block tables, and can only issue expiring temporary limits, never strip roles.',
          ],
        ]}
      />
    </Chapter>
  );
}

/* ---------- native Rust vs WASM ---------- */

const RUNTIME_ROWS: [area: string, native: string, wasm: string][] = [
  ['Language', 'Rust crates', 'Any WASM target'],
  ['Install', 'lotaki build --with', 'Hot-load at runtime'],
  ['Isolation', 'In-process', 'Sandboxed caps'],
  ['Release', 'v1.0', 'v2.0'],
];

export function RuntimeChapter() {
  const picture: Picture = {
    view: { seed: 75 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i] }), 0.48),
      { id: 50, t: 0.6, c: SUN[1] },
      { id: 51, t: 0.72, c: RED[2], outline: true },
    ],
    caption: 'Native Rust crates ship in v1.0; sandboxed WASM components arrive in v2.0.',
  };

  return (
    <Chapter
      id="runtime"
      picture={picture}
      title={
        <>
          <span>Native Rust speed today.</span> Sandboxed WebAssembly in v2.0.
        </>
      }
    >
      <div className="win fg">
        <table>
          <thead>
            <tr>
              <th>Dimension</th>
              <th>Native</th>
              <th>WASM</th>
            </tr>
          </thead>
          <tbody>
            {RUNTIME_ROWS.map(([area, native, wasm]) => (
              <tr key={area}>
                <td className="pl">{area}</td>
                <td className="c">{native}</td>
                <td className="mu">{wasm}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="mu">
        The native interface passes batched values with no raw pointers into storage, so the same
        plugin model carries cleanly over to sandboxed WebAssembly components in v2.0.
      </p>
    </Chapter>
  );
}
