/*
 * The plain versions of the documents, without a server: node tests/plain.mjs
 *
 * It counts what's read for them, and a browser can't tell. Next.js compiles the .tsx files here too.
 */
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import files from 'node:fs/promises';
import { createRequire, registerHooks, syncBuiltinESMExports } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const SITE = new URL('../', import.meta.url).href;
const swc = createRequire(import.meta.url)('next/dist/build/swc');
await swc.loadBindings();
registerHooks({
  resolve(name, from, next) {
    const own = name.startsWith('@/') ? SITE + name.slice(2) : name;
    if (/^(\.|file:)/.test(own) && !from.parentURL.includes('/node_modules/')) {
      const { href } = new URL(own, from.parentURL);
      const end = ['.ts', '.tsx'].find((e) => existsSync(fileURLToPath(href + e)));
      if (end) return next(href + end, from);
    }
    return next(own, from);
  },
  load(url, context, next) {
    if (!url.endsWith('.tsx')) return next(url, context);
    const { code } = swc.transformSync(readFileSync(fileURLToPath(url), 'utf8'), {
      jsc: {
        parser: { syntax: 'typescript', tsx: true },
        transform: { react: { runtime: 'automatic' } },
        target: 'es2022',
      },
      module: { type: 'es6' },
    });
    return { format: 'module', source: code, shortCircuit: true };
  },
});

const box = mkdtempSync(join(tmpdir(), 'lotaki-plain-'));
mkdirSync(join(box, 'site/public'), { recursive: true });
mkdirSync(join(box, 'docs'));
process.env.SITE_FOLDER = join(box, 'site');
const write = (name, words) => writeFileSync(join(box, 'docs', name), words);
write('dot.png', 'x');
write('ai.md', '# AI\n');
for (let n = 0; n < 20; n++)
  write(`d${n}.md`, `# ${n}\n\n${'[a](ai.md) ![b](dot.png)\n'.repeat(20)}`);

const read = [];
const { readFile } = files;
files.readFile = (path, ...more) => (read.push(String(path)), readFile(path, ...more));
syncBuiltinESMExports();
const { docsLlms } = await import('../lib/source.ts');
const serve = async (path) => {
  read.length = 0;
  return (await docsLlms.serve(path)).text();
};

// each file once, however many links there are
for (const path of ['/docs/d1.md', '/llms-full.txt']) {
  await serve(path);
  assert.equal(read.length, 22, path);
  assert.equal(new Set(read).size, 22, path);
}
await serve('/docs/ai.md');
assert.equal(read.length, 21, 'no pictures if there are none in it');

const DOT = /\/pictures\/[0-9a-f]{20}\.png/g;
for (const [written, left] of [
  // a name for an address, for a picture, for a link, for both and for neither
  ['![a][p]\n\n[p]: dot.png', '![a][p]\n\n[p]: DOT'],
  ['![a][P]\n\n[p]: <dot.png> "b"', '![a][P]\n\n[p]: <DOT> "b"'],
  ['[a][p]\n\n[p]: dot.png', '[a][p]\n\n[p]: dot.png'],
  ['[a][p] ![b][p]\n\n[p]: ai.md', '[a][p] ![b][p]\n\n[p]: /docs/ai.md'],
  ['[a][p] ![b][p]\n\n[p]: dot.png', '[a][p] ![b][p]\n\n[p]: DOT'],
  ['[p]: ai.md', '[p]: /docs/ai.md'],
  ['![a][p]\n\n[p]: gone.png', '![a][p]\n\n[p]: gone.png'],
  ['![a](ai.md)', '![a](ai.md)'],
  // an address has a / in it, and without quotes that can be the end of the tag
  ['<img src=dot.png alt=b>', '<img src="DOT" alt=b>'],
  ['a <img alt=b src=dot.png> c', 'a <img alt=b src="DOT"> c'],
  ['<img src=\'dot.png\'> <img src="dot.png">', '<img src=\'DOT\'> <img src="DOT">'],
  ['<img src=gone.png>', '<img src=gone.png>'],
  ['<img alt="b src=dot.png c" src="gone.png">', '<img alt="b src=dot.png c" src="gone.png">'],
  ['<img alt="b src=gone.png c" src=dot.png>', '<img alt="b src=gone.png c" src="DOT">'],
]) {
  write('new.md', `# New\n\n${written}\n`);
  assert.equal((await serve('/docs/new.md')).replace(DOT, 'DOT'), `# New\n\n${left}\n`);
}
// two with the same name, and then one of them has it to itself
write('new.markdown', 'FIRSTONE');
write('new.md', 'SECONDONE');
assert.equal(await serve('/docs/new.md'), 'FIRSTONE');
assert.equal(await serve('/docs/new-2.md'), 'SECONDONE');
rmSync(join(box, 'docs/new.markdown'));
assert.equal(await serve('/docs/new.md'), 'SECONDONE');
rmSync(box, { recursive: true });
console.log('the plain versions are fine');
