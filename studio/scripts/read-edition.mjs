/*
 * Reads an edition with plain Node, before Next.js sees it. Next.js would put every screen into every
 * page if its server code imported the plugins, so it only gets the addresses, the titles and the brand.
 * This works because a plugin's index.ts holds data and import() calls, and nothing that needs a bundler.
 */
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { registerHooks, stripTypeScriptTypes } from 'node:module';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

export const ROOT = path.join(import.meta.dirname, '..');
const inRoot = pathToFileURL(path.join(ROOT, 'package.json')).href;

registerHooks({
  resolve(name, context, next) {
    // a package outside this folder gets this Studio, wherever it's installed
    if (/^@lotaki\/studio(\/|$)/.test(name)) return next(name, { ...context, parentURL: inRoot });
    if (name.startsWith('.') && context.parentURL && !path.extname(name))
      for (const file of [`${name}.ts`, `${name}/index.ts`]) {
        const url = new URL(file, context.parentURL);
        if (existsSync(url)) return { url: url.href, shortCircuit: true };
      }
    return next(name, context);
  },
  load(url, context, next) {
    // Node reads TypeScript by itself, except in node_modules
    if (!url.endsWith('.ts') || !url.includes('/node_modules/')) return next(url, context);
    const source = stripTypeScriptTypes(readFileSync(fileURLToPath(url), 'utf8'));
    return { format: 'module', source, shortCircuit: true };
  },
});

export const { appOf, assemble, problems } = await import('../core/assemble.ts');

/** "standard" and "example" are folders in editions/. Anything else is the name of a package. */
export const isFolder = (name) => existsSync(path.join(ROOT, 'editions', name, 'index.ts'));
/** Where a build of it goes, in out/. */
export const folderOf = (name) => name.replace(/[^a-z0-9]+/gi, '-').replace(/^-/, '');

export async function readEdition(name) {
  let edition;
  try {
    ({ default: edition } = await import(
      isFolder(name) ? pathToFileURL(path.join(ROOT, 'editions', name, 'index.ts')).href : name
    ));
  } catch (cause) {
    const known = readdirSync(path.join(ROOT, 'editions')).join(', ');
    throw new Error(
      `Can't read the edition "${name}". It has to be one of ${known}, or an installed package. ` +
        'An index.ts may only hold data and import() calls, so keep components and styles out of it.',
      { cause },
    );
  }
  const found = problems(edition);
  if (found.length)
    throw new Error(`The edition "${name}" doesn't fit together:\n${found.map((p) => `- ${p}`).join('\n')}`);
  return edition;
}
