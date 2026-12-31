'use client';

import { useState } from 'react';
import { RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { Cells, Options, Segmented, type Tone } from '../ui';

/* ---------- v1.0 Core Platform ---------- */

const CORE_AREAS: { name: string; what: string; detail: string }[] = [
  {
    name: 'Storage & durability',
    what: 'Single-flush ACID rows, write-ahead log, time travel, and continuous streamed backups.',
    detail: 'Embedded in-process inside Rust or running as a multi-lane server with zero sync drift.',
  },
  {
    name: 'Queries, search & vectors',
    what: 'Typed SDKs for Rust, TypeScript, Python, and Go, plus DQL, zero-lag full-text search, and hybrid vector recall.',
    detail: 'Append .live() to any query for realtime UI subscriptions with React hooks.',
  },
  {
    name: 'AI agents & branches',
    what: 'Instant copy-on-write branches, human approval gates, cited versioned memory, MCP tools, and crash-safe durable runs.',
    detail: 'Roll back any agent run cleanly while preserving newer human edits.',
  },
  {
    name: 'Security & workloads',
    what: 'Per-tenant key isolation, schema row/column rules, cryptographic GDPR erasure, time series, geospatial, CRDTs, and Lotaki Studio.',
    detail: 'Every workload runs off the same transaction boundary and audit log.',
  },
];

export function CoreChapter() {
  const [picked, setPicked] = useState(0);
  const area = CORE_AREAS[picked];
  const picture: Picture = {
    view: { seed: 52 },
    sheets: pile(
      8,
      (i) => ({
        c: i < 4 ? TEAL[i + 1] : SUN[i - 4],
        outline: i >= 4 && i - 4 !== picked,
      }),
      0.72,
    ),
    caption: 'v1.0 brings every core workload into one unified Rust binary.',
  };

  return (
    <Chapter
      id="v10"
      picture={picture}
      title={
        <>
          <span>v1.0 Core Platform.</span> One Rust engine for apps, search, vectors, and AI agents.
        </>
      }
    >
      <div className="two">
        <Options
          label="Core platform areas"
          options={CORE_AREAS.map((a) => ({ name: a.name }))}
          value={picked}
          onPick={setPicked}
        />
        <div role="status">
          <h3>{area.name}</h3>
          <p>{area.what}</p>
          <p className="mu" style={{ marginTop: 12 }}>
            {area.detail}
          </p>
        </div>
      </div>
    </Chapter>
  );
}

/* ---------- v1.1 High Availability ---------- */

const HA_ITEMS: { name: string; tag: string; tone: Tone; what: string }[] = [
  {
    name: 'Streaming read replicas',
    tag: 'Read scale',
    tone: 'k',
    what: 'Replica nodes follow the write-ahead log in real time and serve low-latency local reads without loading the primary.',
  },
  {
    name: 'Quorum write durability',
    tag: 'Zero data loss',
    tone: 'k',
    what: 'A commit returns only after a majority of three or more machines flush it to disk, surviving full machine loss.',
  },
  {
    name: 'Automatic failover',
    tag: 'Always on',
    tone: 'a',
    what: 'If a primary node drops, a replica promotes automatically and clients reconnect with no manual intervention.',
  },
  {
    name: 'Distributed live queries',
    tag: 'Realtime scale',
    tone: 'k',
    what: 'Fan out tens of thousands of concurrent live subscriptions across replicas while keeping snapshot consistency.',
  },
];

export function AvailabilityChapter() {
  const [picked, setPicked] = useState(0);
  const item = HA_ITEMS[picked];
  const picture: Picture = {
    view: { seed: 53 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i] }), 0.46),
      ...HA_ITEMS.map((_, i) => ({
        id: 20 + i,
        t: 0.54 + i * 0.08,
        c: SUN[i],
        outline: i !== picked,
      })),
    ],
    caption: 'Multi-node replication and failover arrive in v1.1 with zero application changes.',
  };

  return (
    <Chapter
      id="v11"
      picture={picture}
      title={
        <>
          <span>v1.1 High Availability.</span> Replicas, quorum durability, and automatic failover.
        </>
      }
    >
      <div className="win">
        <Options
          label="High availability features"
          options={HA_ITEMS.map((h) => ({ name: h.name, note: h.tag, tone: h.tone }))}
          value={picked}
          onPick={setPicked}
        />
        <p className="nt" role="status">
          {item.what}
        </p>
      </div>
    </Chapter>
  );
}

/* ---------- v1.2 SQL & Enterprise ---------- */

const ENTERPRISE_TABS = ['SQL & BI', 'Enterprise & Platform'] as const;
const ENTERPRISE_ROWS: Record<number, [feature: string, summary: string][]> = {
  0: [
    ['Standard SQL', 'Query tables, joins, and aggregations with familiar SQL syntax'],
    ['Postgres wire protocol', 'Connect Metabase, Grafana, Tableau, and psql directly'],
    ['Scheduled exports', 'Stream analytical snapshots cleanly to object storage'],
    ['Layered agent summaries', 'Hierarchical memory compression for long-running agents'],
  ],
  1: [
    ['SAML & directory sync', 'Enterprise SSO and automated SCIM team provisioning'],
    ['Dynamic Studio plugins', 'Install custom Studio views without rebuilding the binary'],
    ['Locale collations', 'Language-specific sorting and comparison rules per column'],
    ['Native Windows support', 'First-class native Windows server and CLI binaries'],
  ],
};

export function EnterpriseChapter() {
  const [tab, setTab] = useState(0);
  const picture: Picture = {
    view: { seed: 54 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i + 1] }), 0.44),
      ...[0, 1, 2, 3].map((i) => ({
        id: 30 + i,
        t: 0.52 + i * 0.08,
        c: tab ? RED[i] : SUN[i],
      })),
    ],
    caption: 'SQL compatibility, enterprise identity, and native Windows land in v1.2.',
  };

  return (
    <Chapter
      id="v12"
      picture={picture}
      title={
        <>
          <span>v1.2 SQL &amp; Enterprise.</span> Plug in BI tools, SAML, and native Windows.
        </>
      }
    >
      <div className="win fg">
        <Segmented
          className="flat"
          label="v1.2 focus"
          options={[...ENTERPRISE_TABS]}
          value={tab}
          onPick={setTab}
        />
        <table>
          <tbody>
            {ENTERPRISE_ROWS[tab].map(([feature, summary]) => (
              <tr key={feature}>
                <td className="pl">{feature}</td>
                <td>{summary}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </Chapter>
  );
}

/* ---------- v2.0 Global Scale ---------- */

export function ScaleChapter() {
  const picture: Picture = {
    view: { seed: 55 },
    sheets: [
      ...pile(6, (i) => ({ c: TEAL[i] }), 0.52),
      ...[0, 1, 2].map((i) => ({ id: 40 + i, t: 0.6 + i * 0.09, c: SUN[i * 2], outline: true })),
    ],
    caption: 'v2.0 expands Lotaki across multi-node clusters and WebAssembly extensions.',
  };

  return (
    <Chapter
      id="v20"
      picture={picture}
      title={
        <>
          <span>v2.0 Global Scale.</span> Multi-node clusters, offline sync, and WASM plugins.
        </>
      }
    >
      <Cells
        cells={[
          [
            'server',
            'Live tenant migration',
            'Move active tenants across cluster nodes cleanly without downtime or dropped queries.',
          ],
          [
            'columns-3',
            'Single-tenant sharding',
            'Split massive individual tenants across multiple lanes and machines when one node is no longer enough.',
          ],
          [
            'radio',
            'Multi-day offline sync',
            'Local-first desktop and edge apps edit offline for days and merge automatically on reconnect.',
          ],
          [
            'braces',
            'WebAssembly plugins',
            'Write sandboxed plugins in any WASM-capable language alongside native Rust plugins.',
          ],
        ]}
      />
    </Chapter>
  );
}
