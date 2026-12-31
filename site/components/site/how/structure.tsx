'use client';

import { useState } from 'react';
import { RAMP, RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { Cells, Code, Options, type Tone } from '../ui';

/* ---------- layered engine structure ---------- */

const LAYERS: {
  name: string;
  tag: string;
  crates: string;
  role: string;
  why: string;
  color: string;
}[] = [
  {
    name: '5. Products & SDKs',
    tag: 'Embedded or server',
    crates: 'lotaki · lotaki-server\nlotaki-cli · lotaki-studio\nTS · Python · Go SDKs',
    role: 'Link lotaki directly into a Rust binary or deploy one server with Studio baked in as static assets.',
    why: 'Same engine, same types, and zero Node runtime needed to serve the Studio admin UI.',
    color: RED[2],
  },
  {
    name: '4. Workloads as plugins',
    tag: 'Public interface',
    crates:
      'lotaki-search · lotaki-vector\nlotaki-graph · lotaki-recall\nlotaki-mcp · lotaki-time\nlotaki-geo · lotaki-docs\nlotaki-agents',
    role: 'Search, vectors, graph, time series, CRDTs, and agents all run on the exact same public plugin API.',
    why: 'Zero privileged backdoors. Leave out plugins you do not need, or build your own with full WAL and access integration.',
    color: SUN[1],
  },
  {
    name: '3. Core engine',
    tag: 'One commit path',
    crates: 'lotaki-core · lotaki-access\nlotaki-schema · lotaki-query\nlotaki-live · lotaki-plugin',
    role: 'Runs snapshot isolation, conflict checks, tenant boundaries, row/column rules, query planning, and live subscriptions.',
    why: 'Every workload passes through one commit thread and one access engine, so nothing bypasses permissions or history.',
    color: TEAL[4],
  },
  {
    name: '2. Storage & WAL',
    tag: 'Single flush',
    crates: 'lotaki-store\nLSM-tree · WAL · key store',
    role: 'Writes rows, indexes, and the change log in one atomic batch with per-tenant key prefixes and column encryption.',
    why: 'Storage knows nothing about schemas or plugins, keeping crash recovery small, deterministic, and easy to verify.',
    color: TEAL[2],
  },
  {
    name: '1. Languages & runtime',
    tag: 'Reusable crates',
    crates: 'dql-lang · dtl-lang\ndql-run · servekit',
    role: 'Standalone query parser, expression evaluator, and async HTTP/gRPC server lifecycle.',
    why: 'Zero dependency on Lotaki storage, so other Rust tools and services can embed DQL, DTL, and servekit directly.',
    color: '#33306b',
  },
];

export function ArchitectureChapter() {
  const [picked, setPicked] = useState(2);
  const layer = LAYERS[picked];
  const picture: Picture = {
    view: { seed: 18, x: 0.44, rx: 0.4, y: 0.52, ry: 0.4 },
    sheets: LAYERS.map((l, i) => {
      const fromBottom = LAYERS.length - 1 - i;
      const active = i === picked;
      return {
        id: i,
        t: 0.1 + fromBottom * 0.15,
        c: l.color,
        ...(active ? { x: 0.28, y: 0.08, lift: 0.2 } : {}),
      };
    }),
    caption: `${layer.name}: lower layers never depend on upper layers.`,
  };

  return (
    <Chapter
      id="architecture"
      picture={picture}
      title={
        <>
          <span>Five strict layers.</span> Every workload shares one commit path and zero side doors.
        </>
      }
    >
      <div className="two">
        <Options
          label="Engine layers"
          options={LAYERS.map((l) => ({ name: l.name, note: l.tag, tone: 'mu' }))}
          value={picked}
          onPick={setPicked}
        />
        <div className="flu">
          <Code label="Crates in this layer" text={layer.crates} />
          <p className="nt" role="status">
            {layer.role} {layer.why}
          </p>
        </div>
      </div>
      <Cells
        cells={[
          [
            'shield-check',
            'Upward-only boundaries',
            'A crate may call only its own layer or lower ones. Storage and recovery stay small and testable without pulling in feature crates.',
          ],
          [
            'database',
            'No second-class data',
            'Vectors, full-text search, time series, and CRDTs flow through the exact same transactions, permissions, undo log, and backups as rows.',
          ],
        ]}
      />
    </Chapter>
  );
}

/* ---------- why lotaki vs alternatives ---------- */

const ALTERNATIVES: {
  name: string;
  tag: string;
  tone: Tone;
  problem: string;
  lotaki: string;
  rows: [dimension: string, them: string, us: string][];
}[] = [
  {
    name: 'Postgres + Search + Vector + Redis',
    tag: 'Stitched stack',
    tone: 'n',
    problem:
      'Four to six systems joined by CDC queues and app glue. Search lags behind writes, backups cannot restore to one shared millisecond, and row permissions get re-implemented in every store.',
    lotaki:
      'One WAL, one snapshot across rows, search, and vectors, one schema permission check, and one continuous backup stream.',
    rows: [
      ['Write-to-search lag', 'Seconds', 'Zero lag'],
      ['Permissions', 'Per service', 'One schema'],
      ['Point-in-time restore', 'Split logs', 'Single LSN'],
      ['Agent undo & branches', 'Custom build', 'Built in'],
    ],
  },
  {
    name: 'Supabase & Neon',
    tag: 'Managed Postgres',
    tone: 'a',
    problem:
      'Strong relational Postgres with branching or RLS, but server-only and bound to Postgres seams: bolted-on vector and search extensions, no native agent run attribution or selective undo, and no cryptographic per-person backup erasure.',
    lotaki:
      'Embeds inside Rust or runs as one self-hosted binary, with O(1) tenant branches, commit-path agent guardrails, per-run rollback, and per-person encryption keys.',
    rows: [
      ['Embedded in-process', 'No', 'Yes'],
      ['Agent run audit & undo', 'No', 'Built in'],
      ['Backup GDPR erasure', 'Manual scrub', 'Key destroy'],
      ['Live queries', 'Table events', 'Any query'],
    ],
  },
  {
    name: 'Convex & Firebase',
    tag: 'Realtime BaaS',
    tone: 'a',
    problem:
      'Fast realtime UX for JS/TS apps, but tightly coupled to a proprietary cloud runtime with no self-hosted Rust binary, limited polyglot access, and missing unified vector, graph, time-series, and CRDT storage.',
    lotaki:
      'Open-source Apache 2.0 binary you run locally, embedded, or on your own servers, with Rust, TypeScript, Python, and Go clients plus .live() queries.',
    rows: [
      ['Self-host & embed', 'Cloud only', 'Apache 2.0'],
      ['Languages', 'JS / TS first', 'Rust, TS, Py, Go'],
      ['Hybrid RAG recall', 'External DB', 'Built in'],
      ['Branch & approve', 'No', 'Built in'],
    ],
  },
  {
    name: 'SurrealDB',
    tag: 'Multi-model Rust',
    tone: 'a',
    problem:
      'Unifies documents, graph, and vectors in Rust, but focuses on query syntax rather than commit-path AI agent safety, per-run read/write audit trails, human-preserving undo, or verifiable GDPR erasure receipts.',
    lotaki:
      'Designed around verifiable state and safe autonomy: single-flush durability, zero-lag derived indexes, tenant and person key sealing, and commit-path agent limits.',
    rows: [
      ['Agent read/write audit', 'No', 'Every run'],
      ['Selective run undo', 'No', 'Keeps edits'],
      ['GDPR erasure receipt', 'No', 'Key-based'],
      ['Prompt-safe tool gen', 'No', 'From schema'],
    ],
  },
  {
    name: 'SQLite & Turso',
    tag: 'Embedded SQL',
    tone: 'mu',
    problem:
      'Lightweight embedded files and edge replicas, but lacks native multi-tenant key isolation, unified full-text + vector + live queries, schema-level column rules, copy-on-write tenant branches, and agent governance.',
    lotaki:
      'Keeps zero-daemon local ergonomics (lotaki::open("./data")) while scaling to a multi-lane server with all ten workloads, RLS, branches, and agent safety built in.',
    rows: [
      ['Multi-tenant isolation', 'Separate DBs', 'Key + quota'],
      ['Full-text & vectors', 'Extensions', 'Zero-lag core'],
      ['Live subscriptions', 'No', 'Built in'],
      ['Scale to server', 'Rewrite', 'One line'],
    ],
  },
];

export function CompareChapter() {
  const [picked, setPicked] = useState(0);
  const alt = ALTERNATIVES[picked];
  const picture: Picture = {
    view: { seed: 19 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i + 1] }), 0.44),
      ...ALTERNATIVES.map((_, i) => ({
        id: 20 + i,
        t: 0.54 + i * 0.075,
        c: i === picked ? SUN[1] : RAMP[(i + 3) % RAMP.length],
        outline: i !== picked,
      })),
    ],
    caption: `Comparing Lotaki against ${alt.name}.`,
  };

  return (
    <Chapter
      id="compare"
      picture={picture}
      title={
        <>
          <span>What Lotaki solves</span> versus the stacks teams build today.
        </>
      }
    >
      <div className="win">
        <Options
          label="Alternatives"
          options={ALTERNATIVES.map((a) => ({ name: a.name, note: a.tag, tone: a.tone }))}
          value={picked}
          onPick={setPicked}
        />
        <p className="nt" role="status">
          {alt.problem}
        </p>
      </div>
      <div className="win fg">
        <table>
          <thead>
            <tr>
              <th>Area</th>
              <th>{alt.tag}</th>
              <th>Lotaki</th>
            </tr>
          </thead>
          <tbody>
            {alt.rows.map(([dimension, them, us]) => (
              <tr key={dimension}>
                <td className="pl">{dimension}</td>
                <td className="mu">{them}</td>
                <td className="c">{us}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="mu">{alt.lotaki}</p>
    </Chapter>
  );
}
