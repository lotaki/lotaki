export const PLATFORM_PAGES: [
  href: string,
  name: string,
  about: string,
  tag: string,
  color: string,
][] = [
  ['/how-it-works', 'Engine', 'Layered Rust core & diffs', 'CORE', '#86d3c6'],
  ['/multi-tenancy', 'Multi-Tenancy', 'Isolation, lanes & shares', 'TENANTS', '#86d3c6'],
  ['/live', 'Live Queries', 'Realtime .live() streams', 'LIVE', '#86d3c6'],
  ['/queries', 'Pipelines', 'SDKs, DQL, SQL & actions', 'QUERY', '#e9cf98'],
  ['/crdt', 'CRDT', 'Mergeable rows & offline', 'MERGE', '#e9cf98'],
  ['/extensions', 'Extensions', 'Core & optional plugins', 'PLUGINS', '#f0a08a'],
  ['/auth', 'Auth', 'Passkeys, 2FA & orgs', 'AUTH', '#f0a08a'],
  ['/permissions', 'Permissions', 'RBAC, ReBAC & quotas', 'ACCESS', '#7fa8d6'],
  ['/security', 'Security', 'Encryption & GDPR erasure', 'TRUST', '#7fa8d6'],
];

export const PAGES: [href: string, name: string][] = [
  ['/how-it-works', 'Engine'],
  ['/queries', 'Pipelines'],
  ['/extensions', 'Extensions'],
  ['/agents', 'Agents'],
  ['/plan', 'Roadmap'],
  ['/docs', 'Docs'],
];
