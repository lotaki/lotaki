// The parts of the docs that need no browser: what becomes of a document's text, and which files there are.
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { createRequire, registerHooks } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createMarkdownRenderer } from 'fumadocs-core/content/md';
import { remarkGfm } from 'fumadocs-core/mdx-plugins';

// the site's own files leave out the endings of each other
registerHooks({
  resolve: (name, from, next) =>
    next(
      name.startsWith('./') && /\/lotaki\/\w+\.ts$/.test(from.parentURL) ? `${name}.ts` : name,
      from,
    ),
});
const { contentOf, filesIn, isDocument, nameFor, pathIn, picturesIn, slugsFor } =
  await import('../lib/files.ts');
const { codeThemes } = await import('../themes/lotaki/code.ts');
const { show } = await import('../themes/lotaki/markdown.ts');
const { remarkLotaki } = await import('../themes/lotaki/remark.ts');
const { settingsOf } = await import('../themes/lotaki/settings.ts');
const { missing } = await import('../themes/lotaki/words.ts');

/** Runs it, and gives back what it found out, and what's left of the document. */
async function read(value) {
  let left;
  const data = {};
  const reader = createMarkdownRenderer({
    remarkPlugins: [remarkGfm, remarkLotaki, () => (tree) => void (left = structuredClone(tree))],
  });
  await reader.MarkdownServer({ children: { value, data } });
  return [data.about, left.children];
}
const shown = (node) =>
  node.children.map(({ value, data }) => [value, data && Object.keys(data.hProperties)[0]]);
const words = (nodes) =>
  nodes.map((n) => n.value ?? (n.type === 'image' ? n.url : words(n.children ?? []))).join('');

const [about, rest] = await read(
  '# The `db`  \n\nStatus: draft 3, 1 May 2026. Planning. **More.**\n',
);
assert.deepEqual(about, { title: 'The db', draft: 'draft 3', targets: [] });
assert.deepEqual(shown(rest[0]), [
  ['Status: ', 'data-status-hidden'],
  ['draft 3', 'data-status-part'],
  [', ', 'data-status-hidden'],
  ['1 May 2026', 'data-status-part'],
  ['. ', 'data-status-hidden'],
  ['Planning. ', undefined],
  [undefined, undefined],
]);
const [prototype, after] = await read('Prototype for piece 0.3. It worked.');
assert.deepEqual(prototype, { targets: [], draft: undefined });
assert.deepEqual(shown(after[0])[0], ['Prototype for piece 0.3', 'data-status-part']);

for (const [written, title] of [
  ['<!-- note -->\n\n# A', 'A'],
  ['# ![A picture](a.png)', 'A picture'],
  ['# ![](a.png)', 'a.png'],
  ['# ![by name][p]\n\n[p]: a.png', 'by name'],
  ['# ![][p]\n\n[p]: a.png', undefined],
  ['# A[^1]\n\n[^1]: b', 'A'],
  ['A line  \nmore\n===', 'A line more'],
  ['#', undefined],
  ['', undefined],
  ['## Second', undefined],
])
  assert.equal((await read(written))[0].title, title, written);
// left as it was
for (const first of ['Hello.', '**Hello**', '![](a.png)', '- a']) {
  const [, left] = await read(`# A\n\n${first}`);
  assert.equal(left.length, 1);
  assert.equal(left[0].data, undefined);
}

// HTML loses its tags and keeps its words, and what isn't HTML stays
for (const [html, left] of [
  ['<p>a &lt;b&gt;</p>', ' a <b> '],
  ['a <Vec> b', 'a <Vec> b'],
  ['a <B CLASS="x>y">b</B> c', 'a b c'],
  ['a <!-- b --> c', 'a  c'],
  ["<IMG alt=x src='a b.png'>", 'a b.png'],
  ['<img src=a.png>', 'a.png'],
  ['<img alt="none">', ''],
  ['<div>\n<!-- a -->\n</div>', ''],
  ['<div>a</div', '<div>a</div'],
  ['a <table> b', 'a <table> b'],
  ['a <table> b <table> c', 'a <table> b <table> c'],
  ['a </b> c', 'a </b> c'],
  ['<b>Result<A></b>', 'Result<A>'],
  ['<ul><li>a<li>b</ul>', '  a b '],
  ['a <kbd>b</kbd> <mark>c</mark> &quot;d&quot;', 'a b c "d"'],
  ['<p>&quot;a&quot;&nbsp;b</p>', ' "a"\u00a0b '],
  ['a <hr> b', 'a <hr> b'],
  ['a <img> b', 'a <img> b'],
  ['<picture><source srcset="a"><img src="b.png"></picture>', '  b.png '],
  ['<img src = "a.png">', 'a.png'],
  ['<img src="a&amp;b.png">', 'a&b.png'],
  ['<img alt="b src=c.png d" src="a.png">', 'a.png'],
  ['<img hidden alt=\'src="c.png"\' data-src=d.png SRC=a.png>', 'a.png'],
  ['<img src="a.png" src="b.png">', 'a.png'],
  ['<img src alt="b">', ''],
])
  assert.equal(words((await read(html))[1]), left, html);
for (const tag of (
  'a abbr b cite code del dfn em font i ins kbd mark q s samp small span strong sub sup u var ' +
  'blockquote center dd details div dl dt figcaption figure h1 h2 h3 h4 h5 h6 li ol p picture pre ' +
  'summary table tbody td tfoot th thead tr ul'
).split(' '))
  assert.equal(words((await read(`a <${tag}>b</${tag}> c`))[1]).replace(/ +/g, ' '), 'a b c', tag);
// these end where the next one starts, and the others don't
for (const tag of 'dd dt li p tbody td tfoot th thead tr'.split(' '))
  assert.equal(words((await read(`<div><${tag}>a</div>`))[1]).trim(), 'a', tag);
assert.equal(words((await read('<div><b>a</div>'))[1]).trim(), '<b>a');
for (const nothing of ['<div>\n</div>', '<hr>', '<hr />', '<!-- a -->'])
  assert.deepEqual((await read(nothing))[1], [], nothing);
// a tag and its end can be in different places
assert.equal(words((await read('<div>\n\na\n\n</div>'))[1]), 'a');

// things that only show up when something refers to them, and cells without a column
for (const [written, left] of [
  ['a[^1]\n\n[^1]: b', 'ab'],
  ['a\n\n[^1]: b', 'a[^1]:b'],
  ['a\n\n[^1]: b[^1]', 'a[^1]:b[^1]'],
  ['a\n\n[^1\\]2]: b', 'a[^1\\]2]:b'],
  ['a\n\n[^1]: b[^2]\n[^2]: c', 'a[^1]:bc'],
  ['a[^1]\n\n[^1]: b[^2]\n[^2]: c[^1]', 'abc'],
  ['a[^1]\n\n[^1]: b\n[^1]: c', 'ab[^1]:c'],
  ['[a]: b.md', '[a]: b.md'],
  ['[a]\n\n[a]: b.md\n[a]: c.md', 'a[a]: c.md'],
  ['[//]: # (a)', ''],
  ['|a|\n|-|\n|b|c|d|', 'abcd'],
])
  assert.equal(words((await read(written))[1]), left, written);
const [table] = (await read('|a|\n|:-|\n|b|c|'))[1];
assert.deepEqual([table.children[0].children.length, table.align], [2, ['left', null]]);
const [second, marked] = (await read('a\n\n# b\n\n### c [!toc]'))[1].slice(1);
assert.deepEqual([second.depth, marked.depth, second.data], [2, 3, undefined]);
await assert.rejects(read('> '.repeat(400)), /levels deep/);

// what's in a text and not in another one
assert.equal(missing('a b-c 1.10', '1 0 cab 1'), undefined);
assert.equal(missing('one two, two', 'one'), 'two');
assert.equal(missing('two two', 'two'), 'two');
assert.equal(missing('q w e r t y', ''), 'q, w, e, r, t');
assert.equal(missing('ab ab cd', 'a b cd ab x'), undefined);
assert.equal(missing('ab ab cd ef', 'a b cd ab x'), 'ef');
const { renderToStaticMarkup } = createRequire(import.meta.url)('react-dom/server');
for (const [after, lost] of [
  ['title="Read me" {1,3-5} lineNumbers=4 noCopy', undefined],
  ["title='Read me' lineNumbers", undefined],
  ['a.js b=\"c\" {1}', 'a, js, b, c'],
  ['caption="Read this"', 'caption, Read, this'],
  ['{Read this}', 'Read, this'],
  ['title=Read', 'title, Read'],
  ['title="One" title="Two"', 'One'],
  ['tab="Two"', 'tab, Two'],
  ['{1, 3} noCopy{2}', undefined],
  ['lineNumbers="Read this"', 'lineNumbers, Read, this'],
  ["noCopy='Read this'", 'noCopy, Read, this'],
  ['lineNumbersAre fine', 'lineNumbersAre, fine'],
])
  assert.equal((await show(`\`\`\`text ${after}\n+\n\`\`\``, {})).lost, lost, after);
// a title in the place of the language, and a language without one
for (const [first, lost] of [
  ['title="Read-me.txt"', 'Read, me, txt'],
  ["title='Read me'", 'Read, me'],
  ['js{1,2}', undefined],
  ['c++', undefined],
  ['', undefined],
])
  assert.equal((await show(`\`\`\`${first}\n+\n\`\`\``, {})).lost, lost, first);
// words that are also somewhere else
const named = 'The filename is next.config.js.\n\n```js filename="next.config.js"\n+\n```';
assert.equal((await show(named, {})).lost, 'filename, next, config, js');
// a heading somebody wrote, and the one Fumadocs puts above the footnotes
assert.equal((await show('## Footnote label\n\na', {})).lost, undefined);
assert.equal((await show('```js Footnotes\n+\n```\n\n[^1]\n\n[^1]: a', {})).lost, 'Footnotes');
const { toc } = await show('## ![](a.png)', {});
assert.equal(renderToStaticMarkup(toc[0].title), 'a.png');
// no link in a link
const html = async (value) => renderToStaticMarkup((await show(value, {})).body);
assert.equal(
  await html('## a\n\n## [b](c.md) d'),
  '<h2 id="a">a</h2>\n<h2 id="b-d" data-linked=""><a href="c.md">b</a> d</h2>',
);
for (const written of ['[a[^1]](b.md)\n\n[^1]: c', '[a [b](c.md) d](e.md)', '[a www.b.co](d.md)'])
  assert.ok(!/<a (?:(?!<\/a>).)*<a /s.test(await html(written)), written);
assert.equal((await show('# a\n\nb `c` ![d](e.png)[^1]\n\n[^1]: f', {})).lost, undefined);

/** Where the addresses are in a text. */
const found = async (value) =>
  (await read(value))[0].targets.map(
    ({ from, to, picture }) => value.slice(from, to) + (picture ? '!' : ''),
  );
for (const [written, addresses] of [
  [
    '[a](b.md) [c]( <d e.md> "f") [g]( h(1).md\n \'i\' ) [j](k(l(m)).md (n))',
    'b.md,d e.md,h(1).md,k(l(m)).md',
  ],
  ['![a](b.png "c") [![d](e.png)](f.md)', 'b.png!,e.png!,f.md'],
  ['[](a.md) ![](b.png)', 'a.md,b.png!'],
  ['[a]: b.md\n[c]:\n  <d e.md> "f"\n\n> [g]:\n> h.md\n', 'b.md,d e.md,h.md'],
  ['[a\\]b]: c.md', 'c.md'],
  ['[a]() [b](<>) https://c.md <https://d.md> [e][f] `[g](h.md)` \\[i](j.md)', ''],
  ['[a](b\\(c.md)', 'b\\(c.md'],
  ['![a [b](c.md) d](e.png) ![(](f.png "g](h)")', 'e.png!,f.png!'],
  ['[a](<b)c.md>) [a]( <b\\>c.md> )', 'b)c.md,b\\>c.md'],
  ['[a](b.md\\ "c")', 'b.md\\'],
  ['[https://a.b] "www.a.b" [c@a.b] [d](e.md)', 'e.md'],
  ['[www.a.b](c.md)', 'c.md'],
  [
    'a <img src="b c.png"> <img alt=d src=e.png>\n\n<p><IMG SRC=\'f.png\'></p>',
    'b c.png!,e.png!,f.png!',
  ],
  ['<!-- <img src="a.png"> --> <img alt="b"> <b>', ''],
  ['<img alt="b src=c.png d" src="a.png">', 'a.png!'],
])
  assert.equal((await found(written)).join(), addresses, written);

// what stands between two lines at the top is settings, or text
for (const [top, settings] of [
  ['---\ntitle: A\ndescription: B c\n---\n', { title: 'A', description: 'B c' }],
  ['---\r\ntitle: 7\r\ndraft:\r\n---\r\n', { title: '7' }],
  ['---\n---\n', {}],
  ['---\ntitle: 1.10\ndraft: 2026-12-30\n---\n', { title: '1.10', draft: '2026-12-30' }],
  ['---\ntitle: " "\ndescription: "C # guide"\n---\n', { description: 'C # guide' }],
])
  assert.deepEqual(settingsOf(`${top}# D\n`), { settings, text: '# D\n' });
for (const between of [
  'a line',
  'a: b: c',
  '- a',
  '# A title',
  'draft: [1',
  'draft: true',
  'title: [a]',
  'title: &a [*a]',
  'title: A\nNote: b',
  'toString: a',
  'x: *y',
  '# Read this\ntitle: A',
  'title: A # and this',
  '{title: 1.10}',
]) {
  const text = `---\n${between}\n---\n`;
  assert.deepEqual(settingsOf(text), { settings: {}, text });
}
for (const text of ['# A\n', '', '\n---\ntitle: A\n---\n'])
  assert.deepEqual(settingsOf(text), { settings: {}, text });

// which files are documents, and what their pages are called
const names = {
  'ai.md': 'ai',
  'index.md': 'overview',
  'overview.md': 'overview-2',
  'spec/index.md': 'spec',
  'spec.md': 'spec-2',
  'spec-2.md': 'spec-2-2',
  'AI.markdown': 'AI-2',
  '(a)/[b].mdx': '-a-/-b-',
  'a.md.md': 'a-md',
  'a?b#c\\d.md': 'a-b-c-d',
  'é.md': '%C3%A9',
  'index/index.md': 'overview-3',
  'b/index/Index.md': 'b',
  'index/c.md': 'index/c',
  'ai.rsc.md': 'ai-rsc',
  'x.segments.md': 'x-segments',
  '0.11.md': '0.11',
};
assert.deepEqual(
  slugsFor(Object.keys(names)).map((s) => s.join('/')),
  Object.values(names),
);
assert.deepEqual(slugsFor(['AI.md', 'ai.markdown']), [['AI'], ['ai-2']]);
// there's an end to how long an address can be, and two long ones are still two
const long = 'データベースの設計についての長い会議の記録と決定事項のまとめ第';
const far = Array(9).fill('とても長い名前').join('/');
const shortened = slugsFor([`${long}二版.md`, `${long}三版.md`, `${far}/a.md`, `${far}/b.md`]);
for (const slugs of shortened) {
  assert.ok(slugs.join('/').length <= 400 && slugs.every((s) => s.length <= 120), slugs);
  slugs.forEach(decodeURIComponent);
}
assert.equal(new Set(shortened.map(String)).size, 4);
assert.match(shortened[2].join('/'), /^a-[0-9a-f]{8}$/);
for (const file of Object.keys(names)) assert.ok(isDocument(file), file);
for (const file of ['a.txt', 'tools/a.md', 'b/tools/a.md', 'md'])
  assert.ok(!isDocument(file), file);
assert.ok(isDocument('mytools/a.md'));
for (const [url, path] of [
  ['a%20b.png?c#d', 'a b.png'],
  ['%zz.png#', '%zz.png'],
])
  assert.equal(pathIn(url), path);

const box = mkdtempSync(join(tmpdir(), 'lotaki-files-'));
mkdirSync(join(box, 'in/deep'), { recursive: true });
mkdirSync(join(box, '.hidden'));
for (const name of ['b.md', 'a.PNG', 'h.jpg', 'i.webp', 'in/c.svg', 'in/deep/d.md', '.hidden/e.md'])
  writeFileSync(join(box, name), name);
symlinkSync('../..', join(box, 'in/deep/up'));
symlinkSync('gone', join(box, 'f.md'));
symlinkSync('gone', join(box, 'g.png'));
symlinkSync('in/deep', join(box, 'linked'));
assert.deepEqual(await filesIn(box), [
  'a.PNG',
  'b.md',
  'f.md',
  'g.png',
  'h.jpg',
  'i.webp',
  'in/c.svg',
  'in/deep/d.md',
  'linked/d.md',
]);
assert.deepEqual(await filesIn(join(box, 'gone')), ['']);
assert.equal(String(await contentOf(join(box, 'b.md'))), 'b.md');
for (const name of ['f.md', 'in']) assert.equal(await contentOf(join(box, name)), undefined);
const pictures = await picturesIn(box);
assert.deepEqual(
  [...pictures].map(([name, { file, type }]) => [name === nameFor(file), file, type]),
  [
    [true, 'a.PNG', 'image/png'],
    [true, 'h.jpg', 'image/jpeg'],
    [true, 'i.webp', 'image/webp'],
    [true, 'in/c.svg', 'image/svg+xml'],
  ],
);
assert.match(nameFor('a b?#.PNG'), /^[0-9a-f]{20}\.png$/);
rmSync(box, { recursive: true });

/** How well you can tell two colours apart, as WCAG counts it. Small text needs 4.5. */
const light = (hex) =>
  [1, 3, 5]
    .map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
    .map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4))
    .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
const contrast = (a, b) =>
  (Math.max(light(a), light(b)) + 0.05) / (Math.min(light(a), light(b)) + 0.05);
for (const { name, appearance, style } of Object.values(codeThemes)) {
  const { 'editor.background': paper, 'editor.foreground': ink, syntax } = style;
  assert.equal(name, `lotaki-${appearance}`);
  for (const [kind, color] of Object.entries({ ink, ...syntax }))
    assert.ok(contrast(paper, color) >= 4.5, `${kind} in ${name}: ${contrast(paper, color)}`);
  assert.equal(new Set(Object.values(syntax)).size, 4);
  assert.notEqual(syntax.keyword, syntax.string);
}
console.log('the theme is fine');
