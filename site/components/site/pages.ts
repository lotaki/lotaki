export const PLATFORM_PAGES: [
  href: string,
  name: string,
  about: string,
  tag: string,
  color: string,
][] = [
  ['/how-it-works', 'Engine', 'Layered Rust core & comparisons', 'CORE', '#86d3c6'],
  ['/queries', 'Pipelines', 'SDKs, DQL, SQL & functions', 'QUERY', '#e9cf98'],
  ['/extensions', 'Extensions', 'Core, optional & planned plugins', 'PLUGINS', '#f0a08a'],
  ['/security', 'Security', 'Tenant isolation, RLS & erasure', 'TRUST', '#7fa8d6'],
];

export const PAGES: [href: string, name: string][] = [
  ['/how-it-works', 'Engine'],
  ['/queries', 'Pipelines'],
  ['/extensions', 'Extensions'],
  ['/agents', 'Agents'],
  ['/plan', 'Roadmap'],
  ['/docs', 'Docs'],
];
