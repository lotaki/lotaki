/*
 * Verifies marketing-ready positioning across product pages, chrome, docs landing, brand metadata,
 * and the customer-facing Roadmap page (/plan).
 *
 * Run: node tests/marketing.mjs
 */
import assert from 'node:assert/strict';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const SITE = fileURLToPath(new URL('..', import.meta.url));

function walk(dir) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) out.push(...walk(full));
    else out.push(full);
  }
  return out;
}

const ALL_SITE_FILES = [
  'app/layout.tsx',
  'app/(home)/page.tsx',
  'app/(home)/how-it-works/page.tsx',
  'app/(home)/multi-tenancy/page.tsx',
  'app/(home)/queries/page.tsx',
  'app/(home)/agents/page.tsx',
  'app/(home)/security/page.tsx',
  'app/(home)/extensions/page.tsx',
  'app/(home)/crdt/page.tsx',
  'app/(home)/live/page.tsx',
  'app/(home)/auth/page.tsx',
  'app/(home)/permissions/page.tsx',
  'app/(home)/plan/page.tsx',
  'app/docs/layout.tsx',
  'app/docs/[[...slug]]/page.tsx',
  'lib/docs.ts',
  'public/site.webmanifest',
  'public/brand/lotaki-og.svg',
  'components/site/nav.tsx',
  'components/site/footer.tsx',
  'components/site/pages.ts',
  'components/site/page-parts.tsx',
  ...walk(join(SITE, 'components/site/home')).map((p) => relative(SITE, p)),
  ...walk(join(SITE, 'components/site/how')).map((p) => relative(SITE, p)),
  ...walk(join(SITE, 'components/site/tenancy')).map((p) => relative(SITE, p)),
  ...walk(join(SITE, 'components/site/queries')).map((p) => relative(SITE, p)),
  ...walk(join(SITE, 'components/site/agents')).map((p) => relative(SITE, p)),
  ...walk(join(SITE, 'components/site/security')).map((p) => relative(SITE, p)),
  ...walk(join(SITE, 'components/site/extensions')).map((p) => relative(SITE, p)),
  ...walk(join(SITE, 'components/site/crdt')).map((p) => relative(SITE, p)),
  ...walk(join(SITE, 'components/site/live')).map((p) => relative(SITE, p)),
  ...walk(join(SITE, 'components/site/auth')).map((p) => relative(SITE, p)),
  ...walk(join(SITE, 'components/site/permissions')).map((p) => relative(SITE, p)),
  ...walk(join(SITE, 'components/site/plan')).map((p) => relative(SITE, p)),
];

const STAGE_APOLOGIES = [
  /\bin (active |early )?development\b/i,
  /\bin design\b/i,
  /\bbefore any of it is built\b/i,
  /\bno release to install yet\b/i,
  /\bmade-up (data|tickets)\b/i,
  /\bphase 0\b/i,
  /\bphase 1\b/i,
  /\bstorage core is (being built|underway)\b/i,
  /\bhow it(?:'ll|&apos;ll) work\b/i,
  /\bstill to prove\b/i,
  /\bthrowaway prototype\b/i,
  /\bplanned to hold\b/i,
  /\bwhat opening it should look like\b/i,
  /\bwhere things stand\b/i,
  /\bshould work\b/i,
  /\bwhat still has to prove itself\b/i,
  /\bwhat it won(?:'t|&apos;t) do in 1\.0\b/i,
  /\byou can connect one in preview\b/i,
  /\bif it runs long\b/i,
  /\bplenty could go wrong\b/i,
  /\bsurrealdb is well ahead\b/i,
  /\bplan says to stop\b/i,
  /\bpiece 3\.19\b/i,
  /\bcould afford to lose\b/i,
];

const BANNED_CLICHES = [
  /\b(unlock|supercharge|empower|elevate|revolutionize|reimagine|game-changer|next-generation|blazingly fast|seamless|delve|harness|cutting-edge|paradigm shift|unleash|frictionless)\b/i,
  /\bin today's fast-paced\b/i,
  /\bsay goodbye to\b/i,
  /\btired of juggling\b/i,
];

const failures = [];
const check = (label, condition, detail = '') => {
  if (!condition) failures.push(detail ? `${label}: ${detail}` : label);
};

// 1. All marketing and roadmap files: zero em/en dashes, zero LotakiDB, zero clichés, zero stage/process leaks
for (const rel of ALL_SITE_FILES) {
  const text = readFileSync(join(SITE, rel), 'utf8');
  check(`${rel} has no em/en dashes`, !/[\u2013\u2014]/.test(text));
  check(`${rel} uses Lotaki (not LotakiDB)`, !/\bLotakiDB\b/i.test(text));
  for (const pattern of BANNED_CLICHES) {
    const match = text.match(pattern);
    check(`${rel} avoids SaaS/AI cliche`, !match, match?.[0]);
  }
  for (const pattern of STAGE_APOLOGIES) {
    const match = text.match(pattern);
    check(`${rel} has no stage apology or internal process leak`, !match, match?.[0]);
  }
}

// 2. Hero display word-budget check (title <= 7 words, lead <= 12 words)
const HERO_FILES = [
  'components/site/how/hero.tsx',
  'components/site/tenancy/hero.tsx',
  'components/site/queries/builder.tsx',
  'components/site/agents/hero.tsx',
  'components/site/security/hero.tsx',
  'components/site/extensions/hero.tsx',
  'components/site/crdt/hero.tsx',
  'components/site/live/hero.tsx',
  'components/site/auth/hero.tsx',
  'components/site/permissions/hero.tsx',
  'components/site/plan/finder.tsx',
];
for (const rel of HERO_FILES) {
  const text = readFileSync(join(SITE, rel), 'utf8');
  const title = text.match(/title="([^"]+)"/)?.[1] ?? '';
  const lead = text.match(/lead="([^"]+)"/)?.[1] ?? '';
  check(`${rel} hero title <= 7 words`, title.split(/\s+/).length <= 7, `"${title}"`);
  check(`${rel} hero lead <= 12 words`, lead.split(/\s+/).length <= 12, `"${lead}"`);
}

// 3. No Simulation apology banner in page-parts
const pageParts = readFileSync(join(SITE, 'components/site/page-parts.tsx'), 'utf8');
check('page-parts removes Simulation apology banner', !/\bexport const Simulation\b/.test(pageParts));

// 4. Nav & Footer structure
const nav = readFileSync(join(SITE, 'components/site/nav.tsx'), 'utf8');
const pages = readFileSync(join(SITE, 'components/site/pages.ts'), 'utf8');
const footer = readFileSync(join(SITE, 'components/site/footer.tsx'), 'utf8');
const shared = readFileSync(join(SITE, 'lib/shared.ts'), 'utf8');
check('shared.ts links lotaki/lotaki GitHub repo', /'https:\/\/github\.com\/lotaki\/lotaki'/.test(shared));
check('nav labels GitHub link as Lotaki on GitHub', /Lotaki on GitHub/.test(nav));
check('footer labels GitHub link as Lotaki on GitHub', /Lotaki on GitHub/.test(footer));
check('pages.ts links Roadmap (/plan)', /'\/plan',\s*'Roadmap'/.test(pages));
check('pages.ts links Extensions (/extensions)', /'\/extensions',\s*'Extensions'/.test(pages));
check('pages.ts links Multi-Tenancy (/multi-tenancy)', /'\/multi-tenancy',\s*'Multi-Tenancy'/.test(pages));
check('pages.ts links CRDT (/crdt)', /'\/crdt',\s*'CRDT'/.test(pages));
check('pages.ts links Live Queries (/live)', /'\/live',\s*'Live Queries'/.test(pages));
check('pages.ts links Auth (/auth)', /'\/auth',\s*'Auth'/.test(pages));
check('pages.ts links Permissions (/permissions)', /'\/permissions',\s*'Permissions'/.test(pages));
check('pages.ts uses Pipelines (not Queries & Code)', /'\/queries',\s*'Pipelines'/.test(pages));
check('nav has nested Platform dropdown', /className="dd"/.test(nav) && /Platform/.test(nav));
check(
  'nav expands Platform dropdown on pointer hover',
  /onPointerEnter/.test(nav) && /onPointerLeave/.test(nav),
);
check('nav has Get started CTA', /Get started/.test(nav));
check('footer links Roadmap', /Roadmap/.test(footer));

// 5. Roadmap page (/plan) showcases customer-facing release horizons v1.0..v2.0
const plan = readFileSync(join(SITE, 'app/(home)/plan/page.tsx'), 'utf8');
check('roadmap page title is Roadmap', /title:\s*'Roadmap'/.test(plan));
check('roadmap page renders Finder', /\bFinder\b/.test(plan));
check(
  'roadmap page renders all 4 release chapters',
  /\bCoreChapter\b/.test(plan) &&
    /\bAvailabilityChapter\b/.test(plan) &&
    /\bEnterpriseChapter\b/.test(plan) &&
    /\bScaleChapter\b/.test(plan),
);

if (failures.length) {
  for (const line of failures) console.error(`FAIL ${line}`);
  console.error(`\n${failures.length} marketing check(s) failed`);
  process.exit(1);
}

assert.equal(failures.length, 0);
console.log(`marketing checks passed (${ALL_SITE_FILES.length} site files)`);
