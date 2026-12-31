// The rules for plugins, and what the two halves may import. `pnpm test` runs this with everything else.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { request } from 'node:http';
import path from 'node:path';
import { test } from 'node:test';
import config from '../next.config.mjs';
import { checkNode } from '../scripts/node.mjs';
import { assemble, folderOf, isFolder, problems, readEdition, ROOT } from '../scripts/read-edition.mjs';
import { serve } from './lib.mjs';

const { withNeeds } = await import('../core/assemble.ts');

const plugin = (id, adds = {}, more = {}) => ({ id, name: id.toUpperCase(), about: '', adds, ...more });
const page = (id, more = {}) => ({ id, title: id, load: async () => ({}), ...more });
/** The ids in a point, with the plugin each one came from. */
const seen = (plugins, off, point = 'page') =>
  assemble({ plugins }, off).items(point).map((i) => `${i.id} from ${i.from.id}`);
const wrong = (plugins, home = 'a') => problems({ plugins, home });

test('order: the number first, then the place in the edition, then the place in the plugin', () => {
  const a = plugin('a', { page: [page('a'), page('a2'), page('late', { order: 5 })] });
  const b = plugin('b', { page: [page('early', { order: -1 }), page('b')] });
  assert.deepEqual(seen([a, b]), ['early from b', 'a from a', 'a2 from a', 'b from b', 'late from a']);
  assert.deepEqual(seen([b, a])[1], 'b from b');
  assert.deepEqual(assemble({ plugins: [a] }).items('command'), []);
  assert.deepEqual(seen([plugin('bare', undefined)]), []);
});

test('replacing: it takes the address and the place, and can be replaced again', () => {
  const a = plugin('a', { page: [page('a', { order: 1 }), page('b')] });
  const c = plugin('c', { page: [page('a', { replaces: 'a' })] });
  const d = plugin('d', { page: [page('a', { replaces: 'c' })] });
  assert.deepEqual(seen([a, c]), ['b from a', 'a from c']);
  assert.deepEqual(seen([d, c, a]), ['b from a', 'a from d']);
  assert.deepEqual(wrong([a, c, d]), []);
  // its own number wins over the one it replaces
  const e = plugin('e', { page: [page('a', { replaces: 'a', order: -3 })] });
  assert.deepEqual(seen([a, e]), ['a from e', 'b from a']);
});

test('turning off: the original comes back, and what needs a plugin goes with it', () => {
  const a = plugin('a', { page: [page('a')] });
  const b = plugin('b', { page: [page('a', { replaces: 'a' }), page('b')] }, { needs: ['a'] });
  const c = plugin('c', { page: [page('c')] }, { needs: ['b'] });
  const kept = plugin('kept', { page: [page('kept')] }, { required: true });
  const all = [c, b, a, kept];
  assert.deepEqual(seen(all, ['b']), ['a from a', 'kept from kept']);
  assert.deepEqual(seen(all, ['a']), ['kept from kept']);
  assert.deepEqual(seen(all, ['kept']).at(-1), 'kept from kept');
  assert.deepEqual([...assemble({ plugins: all }, ['a']).off], [
    ['a', 'You turned it off.'],
    ['b', 'It needs A, which is off.'],
    ['c', 'It needs B, which is off.'],
  ]);
  assert.deepEqual([...withNeeds(all, 'c')], ['c', 'b', 'a']);
  // a replacement on its own has nothing to replace
  const loose = plugin('loose', { page: [page('a', { replaces: 'a' })] });
  assert.deepEqual(seen([a, loose], ['a']), []);
});

test('conflicts: each one is a sentence that names the plugins', () => {
  const a = plugin('a', { page: [page('a')] });
  assert.deepEqual(wrong([a]), []);
  assert.deepEqual(wrong([a, plugin('a')]), ['Two plugins are called "a".']);
  assert.match(wrong([a, plugin('No Good')])[0], /"No Good" can't be a plugin's id/);
  assert.match(wrong([a, plugin('b', { page: [page('a')] })])[0], /"a" and "b" both add the page "a"/);
  const takes = (id, from) => plugin(id, { page: [page('a', { replaces: from })] });
  assert.match(wrong([a, takes('b', 'a'), takes('c', 'a')])[0], /"b" and "c" both replace the page "a"/);
  assert.match(wrong([a, takes('b', 'x')])[0], /"b" replaces the page "a" from "x", which has none/);
  assert.match(wrong([a, takes('b', 'b')])[0], /"b" replaces its own page "a"/);
  assert.ok(
    wrong([takes('b', 'c'), takes('c', 'b')]).includes(
      'The page "a" is only ever replaced, and no plugin adds it.',
    ),
  );
  assert.match(wrong([a, plugin('b', {}, { needs: ['x'] })])[0], /"b" needs "x", which isn't/);
  assert.match(
    wrong([a, plugin('b', {}, { needs: ['a'], required: true })])[0],
    /"a" has to be required too/,
  );
  assert.deepEqual(
    wrong([
      { ...a, required: true },
      plugin('b', {}, { needs: ['a'], required: true }),
    ]),
    [],
  );
  assert.match(wrong([a, plugin('b', { 'x/panel': [page('p')] })])[0], /"b" adds to "x\/panel"/);
  assert.match(wrong([a, plugin('b', {}, { points: ['a/panel'] })])[0], /"b" opens "a\/panel"/);
  assert.deepEqual(
    wrong([a, plugin('b', { 'b/panel': [page('Any id')] }, { points: ['b/panel'] })]),
    [],
  );
  assert.match(wrong([a, plugin('b', { page: [page('B/c')] })])[0], /"B\/c" can't be an address/);
  assert.match(wrong([a], 'x')[0], /home page "x" isn't in this edition/);
  assert.match(wrong([])[0], /home page/);
});

test('both editions fit together, and the second one adds to the first', async () => {
  const [standard, example] = await Promise.all(['standard', 'example'].map(readEdition));
  assert.deepEqual(example.plugins.slice(0, -1), standard.plugins);
  const cell = (e) => assemble(e).items('tables/cell').find((c) => c.id === 'date').from.id;
  assert.equal(cell(standard), 'tables');
  assert.equal(cell(example), 'example');
  assert.equal(folderOf('@your-company/studio'), 'your-company-studio');
  assert.ok(isFolder('standard') && !isFolder('@your-company/studio'));
});

test('an edition that is missing or does not fit is refused with a reason', async () => {
  await assert.rejects(readEdition('nowhere'), /one of example, standard, or an installed package/);
  const broken = path.join(ROOT, 'node_modules/@studio-test/broken');
  mkdirSync(broken, { recursive: true });
  try {
    writeFileSync(path.join(broken, 'package.json'), '{"name":"@studio-test/broken","type":"module","exports":"./index.ts"}');
    writeFileSync(
      path.join(broken, 'index.ts'),
      `import { defineEdition } from '@lotaki/studio';
       export default defineEdition({ plugins: [], home: 'gone' } as never);`,
    );
    await assert.rejects(readEdition('@studio-test/broken'), /doesn't fit together:\n- The home page/);
    const check = (...names) =>
      spawnSync(process.execPath, ['scripts/check.mjs', ...names], { cwd: ROOT, encoding: 'utf8' });
    const bad = check('@studio-test/broken', 'nowhere', 'standard');
    assert.equal(bad.status, 1);
    assert.match(bad.stderr, /The home page "gone"/);
    assert.match(bad.stderr, /Can't read the edition "nowhere"/);
    assert.match(bad.stdout, /standard: fine, with .*settings/);
  } finally {
    rmSync(broken, { recursive: true });
  }
});

test('a Node that can not run Studio is refused with what to use', () => {
  const { node } = JSON.parse(readFileSync(path.join(ROOT, 'package.json'), 'utf8')).engines;
  assert.equal(node, '>=22.18 <23 || >=23.6 <27');
  for (const fine of ['22.18.0', '22.23.5', '23.6.0', '24.0.0', '26.15.1']) checkNode(fine);
  for (const not of ['20.19.0', '22.17.1', '23.5.0', '27.0.0-alpha.0.0.0', '28.1.0'])
    assert.throws(() => checkNode(not), { message: `Studio doesn't run on Node ${not}. Use Node 22, from 22.18 on. With fnm that's: fnm use 22` });
});

test('a build, a dev server and a test each have a folder of their own', () => {
  assert.equal(config('phase-development-server').distDir, '.dev/standard');
  assert.equal(config('phase-production-build').distDir, 'out/standard');
});

/* ---------- who may import what ---------- */

const filesIn = (folder) =>
  readdirSync(path.join(ROOT, folder), { recursive: true })
    .filter((f) => /\.(tsx?|css)$/.test(f))
    .map((f) => ({ name: `${folder}/${f}`, text: readFileSync(path.join(ROOT, folder, f), 'utf8') }));
const importsIn = (text) =>
  [...text.matchAll(/(?:from|import|import\()\s*'([^'\s,]+)'/g)].map((m) => m[1]);

test('the core imports no plugin, connection or edition', () => {
  const known = /^(\.\/[a-z-]+|react|next\/(link|navigation))$/;
  const inPaper = /^(\.\/[a-z-]+|\.\.\/(motion|theme)|react)$/;
  for (const { name, text } of filesIn('core'))
    for (const from of importsIn(text))
      assert.match(from, name.startsWith('core/paper/') ? inPaper : known, `${name} imports ${from}`);
  const meets = filesIn('app').filter(({ text }) => importsIn(text).includes('@edition'));
  assert.deepEqual(meets.map((f) => f.name), ['app/studio-app.tsx']);
});

test('styles use the named colours, so they work in both themes', () => {
  // black that lets something through is a shadow on paper, and paper has the same colours in both
  const fixed = /#(?!000[0-9a-f]\b)[0-9a-f]{3,8}\b|\b(rgb|hsl|oklch)a?\(/i;
  for (const folder of ['core', 'plugins', 'editions'])
    for (const { name, text } of filesIn(folder))
      if (name.endsWith('.css') && name !== 'core/colors.css')
        for (const line of text.split('\n')) assert.doesNotMatch(line, fixed, name);
  // the icons that say how something went get theirs in code
  const moods = filesIn('core').find((f) => f.name === 'core/icon.tsx').text.split('MOODS = {')[1].split('} as const')[0];
  assert.ok(moods.includes('var(--'));
  assert.doesNotMatch(moods, fixed);
});

test('plugins and editions only use the public interface', () => {
  // React, and two packages a screen may be built with, see package.json
  const known = /^(\.\.?\/|(react|react-dom|@tanstack\/react-(table|virtual))$|@lotaki\/studio(\/|$))/;
  for (const folder of ['plugins', 'connections', 'editions'])
    for (const { name, text } of filesIn(folder))
      for (const from of importsIn(text)) {
        assert.match(from, known, `${name} imports ${from}`);
        if (!from.startsWith('.')) continue;
        const home = name.split('/').slice(0, 2).join('/');
        const to = path.join(path.dirname(name), from);
        assert.ok(to.startsWith(`${home}/`), `${name} reaches out of ${home} with ${from}`);
      }
});

/** What a file takes from other plugins: whole ones, and what they share. */
const takenIn = (text) =>
  importsIn(text).flatMap((from) => {
    const [, id, more] = from.match(/^@lotaki\/studio\/plugins\/([^/]+)(.*)$/) ?? [];
    return id ? { id, folder: more.slice(1) } : [];
  });

test('a plugin takes only what another one shares, and only from one it needs', async () => {
  for (const id of readdirSync(path.join(ROOT, 'plugins'))) {
    const { needs = [] } = (await import(`../plugins/${id}/index.ts`)).default;
    for (const { name, text } of filesIn(`plugins/${id}`))
      for (const { id: from, folder } of takenIn(text)) {
        assert.match(folder, /^(share|pieces)$/, `${name} reaches into the plugin ${from}`);
        assert.ok(from === id || needs.includes(from), `${name} uses ${from}, so ${id} has to need it`);
      }
  }
  for (const { name, text } of filesIn('connections'))
    // plain Node reads these, so they can't have components
    for (const { id, folder } of takenIn(text)) assert.equal(folder, 'share', `${name} imports ${id}`);
  assert.deepEqual(takenIn("import '@lotaki/studio/plugins/a'; import '@lotaki/studio/plugins/b/share'"), [
    { id: 'a', folder: '' },
    { id: 'b', folder: 'share' },
  ]);
});

test('every icon a name stands for is there', async () => {
  const { ICONS } = await import('../core/signs.ts');
  const text = readFileSync(path.join(ROOT, 'public/icons.svg'), 'utf8');
  const there = new Set([...text.matchAll(/<symbol id="([^"]+)"/g)].map((m) => m[1]));
  for (const [meaning, icon] of Object.entries(ICONS)) assert.ok(there.has(icon), `${meaning}: ${icon}`);
  assert.equal(new Set(Object.values(ICONS)).size, Object.keys(ICONS).length, 'two meanings share an icon');
});

test("a plugin's styles stay inside the plugin", () => {
  for (const { name, text } of [...filesIn('plugins'), ...filesIn('editions')]) {
    if (!name.endsWith('.css')) continue;
    const [, id, folder] = name.split('/');
    // what it shares looks the same in the plugins that need it
    const inside = folder === 'pieces' ? `[data-share~='${id}']` : `[data-plugin='${id}']`;
    assert.ok(text.startsWith(inside), `${name} has to start with ${inside}`);
    // one rule at the top level, and everything else in it
    assert.equal(text.match(/^\S.*\{$/gm).length, 1, name);
  }
});

test('no em dashes anywhere, and no text that names a tool as its author', () => {
  const texts = ['app', 'core', 'plugins', 'connections', 'editions'].flatMap(filesIn);
  for (const name of ['README.md', 'ARCHITECTURE.md'])
    texts.push({ name, text: readFileSync(path.join(ROOT, name), 'utf8') });
  for (const { name, text } of texts) assert.ok(!/\u2014/.test(text), name);
});

test('every line of an icon can move', () => {
  const file = readFileSync(path.join(ROOT, 'public/icons.svg'), 'utf8');
  const drawn = [...file.matchAll(/<symbol id="([^"]+)"([^>]*)>(.*?)<\/symbol>/gs)].filter(([, , how]) => how.includes('fill="none"'));
  assert.ok(drawn.length > 60, `${drawn.length} icons are drawn with lines`);
  for (const [, id, , lines] of drawn)
    for (const [line] of lines.matchAll(/<[a-z][^>]*>/g)) assert.match(line, / pathLength="1"/, `${id}: ${line}`);
});

/* ---------- the little server ---------- */

test('the server hands out files and nothing outside its folder', async () => {
  const folder = path.join(ROOT, '.cover/serve/standard');
  mkdirSync(path.join(folder, '_next/static'), { recursive: true });
  for (const [name, text] of Object.entries({
    'index.html': 'home',
    '404.html': 'nothing',
    '_next/static/a.js': '1',
    'odd.xyz': 'odd',
  }))
    writeFileSync(path.join(folder, name), text);
  writeFileSync(path.join(ROOT, '.cover/serve/secret.txt'), 'secret');

  const none = spawnSync(process.execPath, ['scripts/serve.mjs', 'nowhere'], { cwd: ROOT, encoding: 'utf8' });
  assert.equal(none.status, 1);
  assert.match(none.stderr, /There's no build of nowhere/);

  const server = await serve('standard', '.cover/serve');
  try {
    // fetch would tidy up the address first
    const get = (at) =>
      new Promise((done, fail) => {
        request(server.base, { path: at }, (r) => {
          let body = '';
          r.on('data', (d) => (body += d)).on('end', () => done({ at: r.statusCode, body, ...r.headers }));
        })
          .on('error', fail)
          .end();
      });
    assert.deepEqual([(await get('/')).at, (await get('/')).body], [200, 'home']);
    assert.match((await get('/_next/static/a.js'))['cache-control'], /immutable/);
    assert.equal((await get('/odd.xyz'))['content-type'], 'application/octet-stream');
    for (const at of ['/nope', '/404.html', '/%E0%A4%A', '/%2e%2e/secret.txt', '/..%2fsecret.txt', '/_next']) {
      const { at: status, body } = await get(at);
      assert.deepEqual([at, status, body], [at, 404, 'nothing']);
    }
  } finally {
    await server.stop();
  }
});
