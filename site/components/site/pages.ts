export const PLATFORM_PAGES: [
  href: string,
  name: string,
  about: string,
  tag: string,
  color: string,
][] = [
  ['/how-it-works', 'Engine', 'Layered Rust core & comparisons', 'CORE', '#86d3c6'],
  ['/live', 'Live Queries', 'Realtime .live() streams & hooks', 'LIVE', '#86d3c6'],
  ['/queries', 'Pipelines', 'SDKs, DQL, SQL & functions', 'QUERY', '#e9cf98'],
  ['/crdt', 'CRDT', 'Conflict-free tables & offline sync', 'MERGE', '#e9cf98'],
  ['/extensions', 'Extensions', 'Core, optional & planned plugins', 'PLUGINS', '#f0a08a'],
  ['/auth', 'Auth', 'Passkeys, 2FA, orgs & sessions', 'AUTH', '#f0a08a'],
  ['/security', 'Security', 'Tenant isolation & GDPR erasure', 'TRUST', '#7fa8d6'],
  ['/permissions', 'Permissions', 'RBAC, ReBAC, quotas & approvals', 'ACCESS', '#7fa8d6'],
];

export const PAGES: [href: string, name: string][] = [
  ['/how-it-works', 'Engine'],
  ['/queries', 'Pipelines'],
  ['/extensions', 'Extensions'],
  ['/agents', 'Agents'],
  ['/plan', 'Roadmap'],
  ['/docs', 'Docs'],
];
