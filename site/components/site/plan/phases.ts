export type ReleaseId = 'v1.0' | 'v1.1' | 'v1.2' | 'v2.0';

export type Release = {
  id: ReleaseId;
  name: string;
  horizon: string;
  summary: string;
  highlights: string[];
};

export const RELEASES: Release[] = [
  {
    id: 'v1.0',
    name: 'v1.0 Core Platform',
    horizon: 'Core',
    summary: 'Everything in one single-node Rust engine, embedded or server.',
    highlights: [
      'Single-flush ACID rows, indexes, and write-ahead log',
      'Rust, TypeScript, Python, Go, React, and DQL clients',
      'Zero-lag full-text search, vectors, and hybrid token recall',
      'Instant copy-on-write branches, time travel, and selective undo',
      'Schema row/column security, GDPR erasure, and durable AI agents',
      'Time series, geospatial queries, CRDT merging tables, files, and Studio',
    ],
  },
  {
    id: 'v1.1',
    name: 'v1.1 High Availability',
    horizon: 'Next',
    summary: 'Multi-node durability, read scaling, and zero-downtime failover.',
    highlights: [
      'Streaming read replicas following the same write-ahead log',
      'Quorum writes across three or more machines',
      'Automatic leader failover with zero manual intervention',
      'Live queries fanned out cleanly across read replicas',
    ],
  },
  {
    id: 'v1.2',
    name: 'v1.2 SQL & Enterprise',
    horizon: 'Planned',
    summary: 'Drop-in BI compatibility, enterprise identity, and native Windows.',
    highlights: [
      'Standard SQL and Postgres wire protocol for BI tools',
      'SAML SSO and directory sync (SCIM) for enterprise teams',
      'Layered agent memory summaries and dynamic Studio plugins',
      'Locale-aware sorting rules and native Windows support',
    ],
  },
  {
    id: 'v2.0',
    name: 'v2.0 Global Scale',
    horizon: 'Future',
    summary: 'Multi-node clusters, live tenant migration, and WASM plugins.',
    highlights: [
      'Live tenant movement across cluster nodes with zero downtime',
      'Horizontal sharding for massive single-tenant workloads',
      'Multi-day offline client sync with automatic merge resolution',
      'Sandboxed WebAssembly (WASM) engine plugins',
    ],
  },
];
