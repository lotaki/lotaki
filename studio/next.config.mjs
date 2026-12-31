import { existsSync, readdirSync } from 'node:fs';
import { PHASE_DEVELOPMENT_SERVER } from 'next/constants.js';
import { checkNode } from './scripts/node.mjs';
import { assemble, folderOf, isFolder, readEdition, ROOT } from './scripts/read-edition.mjs';

checkNode();

const name = process.env.STUDIO_EDITION ?? 'standard';
const edition = await readEdition(name);
const facts = {
  brand: edition.brand,
  home: edition.home,
  fixed: edition.fixed ?? {},
  pages: assemble(edition).items('page').map(({ id, title }) => ({ id, title })),
};

const names = (folder) => readdirSync(new URL(`./${folder}/`, import.meta.url));
/** What a plugin can import. These are the exports in package.json, for packages outside this folder too. */
const studio = {
  '@lotaki/studio': './core/index.ts',
  '@lotaki/studio/ui': './core/ui.ts',
  '@lotaki/studio/paper': './core/paper/index.ts',
  '@lotaki/studio/standard': './editions/standard/index.ts',
  ...Object.fromEntries(
    ['plugins', 'connections'].flatMap((folder) =>
      names(folder)
        // what a plugin has for the ones that need it: data and types, and components
        .flatMap((n) => [n, `${n}/share`, `${n}/pieces`])
        .map((n) => [`@lotaki/studio/${folder}/${n}`, `./${folder}/${n}/index.ts`])
        .filter(([, file]) => existsSync(new URL(file, import.meta.url))),
    ),
  ),
};

/** For `pnpm test`: a build in .cover/ that keeps the code as written, so what ran can be traced back to it. */
const readable = {
  productionBrowserSourceMaps: true,
  experimental: {
    serverSourceMaps: true,
    turbopackMinify: false,
    turbopackScopeHoisting: false,
    turbopackRemoveUnusedImports: false,
    turbopackRemoveUnusedExports: false,
  },
};
const covering = !!process.env.STUDIO_COVERAGE;

/** @type {(phase: string) => import('next').NextConfig} */
export default (phase) => ({
  reactStrictMode: true,
  // its badge would cover the bar at the bottom of a phone. Errors still show without it
  devIndicators: false,
  // plain files, for the engine's binary to hand out
  output: 'export',
  trailingSlash: true,
  distDir: `${phase === PHASE_DEVELOPMENT_SERVER ? '.dev' : covering ? '.cover' : 'out'}/${folderOf(name)}`,
  ...(covering && readable),
  env: { STUDIO_FACTS: JSON.stringify(facts) },
  transpilePackages: isFolder(name) ? [] : [name],
  turbopack: {
    root: ROOT,
    resolveAlias: {
      ...studio,
      '@edition': isFolder(name) ? `./editions/${name}/index.ts` : name,
    },
  },
});
