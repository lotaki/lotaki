// The docs when the folder holds other files than you'd expect: the ones in odd/, and thirty more in many/.
// tests/all.mjs builds the site from them.
import { finish, SITE, test } from './lib.mjs';

/** The hard names tests/all.mjs made, and where each of them is. */
const NAMES = Object.entries(JSON.parse(process.env.NAMES));

const get = (path, headers) => fetch(SITE + path, { headers });

test('the front page', async ({ open, ok }) => {
  const page = await open('/docs');
  const [front, index] = await page.evaluate(() =>
    ['[data-shelf] a', '#nd-sidebar a[data-active]'].map((s) =>
      [...document.querySelectorAll(s)].map((a) => a.pathname),
    ),
  );
  ok('lists everything', front.length === 79 && front.includes('/docs/sub/below'), front);
  ok('in the same order as the index', index.join() === ['/docs', ...front].join(), index);
  const shelves = await page.locator('[data-shelf] h2').allInnerTexts();
  ok('puts what is new at the end', shelves.join() === 'Queries and agents,Also here', shelves);
  ok('has no reading tips', !(await page.locator('[data-first-read]').isVisible()));
  const about = await page.locator('[data-shelf] a[href="/docs/said"] > span').last().innerText();
  ok('a document can say what it is about', about === 'What it says about itself.', about);
  const label = (path) => page.locator(`[data-shelf] a[href="${path}"] small`).innerText();
  ok(
    'knows a draft without a full stop',
    (await label('/docs/overview')).toLowerCase() === 'draft 1',
  );
  ok('and one from the settings', (await label('/docs/said')).toLowerCase() === 'draft 7');
  ok('says nothing about the others', (await label('/docs/zebra')) === '');
  const sheets = await page.locator('[data-relief] canvas').getAttribute('data-sheets');
  ok('draws as many sheets as it can', sheets === '64', sheets);
  await page.locator('[data-shelf] a').last().hover();
});

test('titles', async ({ open, ok }) => {
  for (const [path, title, words] of [
    ['overview', 'An index at the top', 'INDEXTEXT'],
    ['comment', 'A comment comes first', 'COMMENTTEXT'],
    ['frontmatter', 'From the text', 'No status here'],
    ['no-title', 'No title', 'Only a paragraph'],
    ['empty', 'Empty', ''],
    ['guide', 'The start of a folder', 'GUIDETEXT'],
    ['year', '2024', 'YEARTEXT'],
    ['picture-title', 'A title in a picture', 'PICTURETEXT'],
    ['two-words', 'Two words', 'SPACETEXT'],
    ['twin', 'Next to a folder', 'NEXTTEXT'],
    ['twin-2', 'In the folder', 'INSIDETEXT'],
    ['said', '1.10', 'EXTRACELL'],
    ['bare', 'Bare addresses', 'BARETEXT'],
    ['overview-2', 'In a folder called index', 'INDEXFOLDER'],
    ['ai-rsc', 'Not for Next', 'RSCTEXT'],
    ['drawn-title', 'قاعدة البيانات 🚀', 'ARABICTEXT'],
    ['deep', 'Deep', 'DEEPTEXT'],
    ['steps', 'Steps', 'STEPSTEXT'],
  ]) {
    const page = await open(`/docs/${path}`);
    const h1 = await page.locator('h1').evaluateAll((all) => all.map((h) => h.firstChild.data));
    ok(path, h1.join() === title, h1);
    const saw = await page.locator('#nd-page > .prose').innerText();
    ok(`${path} has its text`, saw.includes(words), saw);
  }
  for (const [path, words] of [
    ['settings', 'full: maybe'],
    ['words', 'WORDSTEXT'],
    ['japanese', 'JAPANESETEXT'],
    ['loop', 'LOOPTEXT'],
    ['words', 'Important: read this before you start'],
    ['japanese', '大事な見出し'],
    ['loop', 'title: &a [*a]'],
    ['bad-settings', 'Notes: from a meeting: about keys'],
    ['bad-settings', 'BADTEXT'],
    ['line', 'This stands between two lines.'],
    ['line-title', 'Between the lines'],
    ['line-title', 'TITLETEXT'],
  ]) {
    const odd = await open(`/docs/${path}`);
    const saw = await odd.locator('#nd-page > .prose').innerText();
    ok(`${path} shows ${words}`, saw.includes(words), saw);
  }
  const page = await open('/docs/comment');
  ok('a status after a comment', (await page.locator('[data-status]').count()) === 1);
});

test('long names', async ({ open, ok }) => {
  const page = await open('/docs');
  for (const title of ['A long name', 'Another one', 'A plain one', 'Far away']) {
    const at = await page.locator('[data-shelf] a', { hasText: title }).getAttribute('href');
    ok(`${title} has a page`, (await (await get(at)).text()).includes('LONGTEXT'), at);
    ok('and a plain version', (await (await get(`${at}.md`)).text()).includes('LONGTEXT'));
    ok('and a picture', (await get(`/og${at}/image.png`)).ok);
  }
});

test('words that could go missing', async ({ open, ok }) => {
  const page = await open('/docs/said');
  const saw = await page.locator('#nd-page > .prose').innerText();
  for (const words of [
    'Copy x from <table> to <source>, and you get a Result<A> back. Press K & go.',
    'Fix the parser [#12]',
    'Only here [toc]',
    'EXTRACELL',
    'USEDNOTE',
    '[^b]:',
    'UNUSEDNOTE',
    '[^c]:',
    'SELFNOTE[^c]',
    '[unused]: NAMEDWORD',
    '// [!code --]',
    'A second title',
  ])
    ok(`shows ${words}`, saw.includes(words), saw);
  ok('a comment stays one', !saw.includes('NOBODY'), saw);
  const h2 = await page.locator('#nd-page > .prose h2 > a').allInnerTexts();
  const inHeading = await page.locator('.prose h2 a[href="/docs/ai"]').innerText();
  ok('a link in a heading is one', inHeading === 'the first', inHeading);
  ok('a second title is a part', h2.includes('A second title'), h2);
  const shown = await page.locator('.prose img').evaluateAll(async (all) => {
    all.forEach((i) => (i.loading = 'eager'));
    await Promise.all(all.map((i) => i.decode().catch(() => {})));
    return all.map((i) => i.alt + (i.naturalWidth > 0));
  });
  ok(
    'a picture in the text itself',
    shown.join() === 'DOTWORDtrue,DATAWORDtrue,QUOTEWORDtrue,TAGGEDtrue,BAREWORDtrue',
    shown,
  );
  const index = page.locator('#nd-toc a');
  const items = await index.allInnerTexts();
  ok('the index has them all', items.includes('Only here [toc]'), items);
  ok('with words for a picture', items.includes('See the first and DOTWORD'), items);
  ok('and no link in a link', !(await index.locator('a').count()));
  const plain = await (await get('/docs/said.md')).text();
  ok(
    'a tag has its picture there too',
    /<img src="\/pictures\/\w+\.png" alt="TAGGED">/.test(plain),
  );
  ok('with quotes, if it had none', /<img src="\/pictures\/\w+\.png" alt=BAREWORD>/.test(plain));
  ok('and the data is left alone', plain.includes('(data:image/gif;base64,R0lGOD'));
  ok('and so is an address that works', plain.includes("%20width='8'%20height='8'/%3E)"));

  const bare = await open('/docs/bare');
  const links = await bare
    .locator('.prose a')
    .evaluateAll((all) => all.map((a) => a.getAttribute('href')).join());
  ok(
    'bare addresses are links',
    links ===
      'https://example.com,http://www.example.com,http://www.example.org,mailto:git@github.com,mailto:me@example.com,HTTPS://EXAMPLE.COM/UP,vscode+x:open',
    links,
  );
});

test('a document as it is written, on a phone', async ({ open, ok }) => {
  for (const [path, words] of [
    ['deep', 'DEEPTEXT'],
    ['steps', 'STEPSTEXT'],
  ]) {
    const page = await open(`/docs/${path}`, { width: 360, height: 800 });
    const [wide, ends, text] = await page.evaluate(() => {
      const written = document.querySelector('[data-as-written]');
      const range = document.createRange();
      range.selectNodeContents(written);
      const ends = Math.max(...[...range.getClientRects()].map((r) => r.right));
      return [document.documentElement.scrollWidth, ends, written.innerText];
    });
    ok(`${path} fits`, wide === 360 && ends <= 360, [wide, ends]);
    ok(
      'and has its lines',
      /^#.+\n\n> [^]*$/.test(text) && text.includes(words),
      text.slice(0, 40),
    );
  }
});

test('hard names', async ({ open, ok }) => {
  for (const [name, path] of NAMES) {
    const page = await open(`/docs/${path}`);
    const words = await page.locator('.prose').innerText();
    ok(`${name} has a page`, words === `It's called ${name}.`, words);
    const plain = await get(`/docs/${path}.md`);
    ok(`and a plain version`, (await plain.text()).includes(name), plain.status);
    ok('and a picture', (await get(`/og/docs/${path}/image.png`)).ok);
  }
});

test('HTML', async ({ open, ok }) => {
  const page = await open('/docs/html');
  const saw = await page.locator('.prose').innerText();
  for (const words of [
    'The type <String> in a bold sentence,\nand a line.',
    'WORDSINABOX & more',
    'one two',
    'SUMMARYWORDS',
    'DETAILWORDS',
    'QUOTEDWORDS',
    'gone from html',
    '<Tabs>TABWORDS</Tabs>',
  ])
    ok(`shows ${words}`, saw.replace(/[ \u00a0]+/g, ' ').includes(words), saw);
  ok('without the tags', !/NOBODY|<\/?(b|div|td|p|img|details)\b/.test(saw), saw);
  const quote = await page.locator('.prose blockquote p').allInnerTexts();
  ok('a quote stays one', quote.join().trim() === 'QUOTEDWORDS', quote);
  ok('a picture in a tag is one', (await page.getByAltText('from html').count()) === 1);
});

test('languages nobody can colour', async ({ open, ok }) => {
  const page = await open('/docs/grammar');
  const code = await page.locator('figure pre').allInnerTexts();
  ok('are shown as they are', code.join() === 'from tickets,rule = "a" ;', code);
});

test('pictures', async ({ open, ok }) => {
  const page = await open('/docs/pictures', { expected: /Failed to load resource/ });
  const saw = await page.evaluate(async () => {
    const all = [...document.querySelectorAll('.prose img')];
    all.forEach((i) => (i.loading = 'eager'));
    await Promise.all(all.map((i) => i.decode().catch(() => {})));
    return {
      words: document.querySelector('.prose').innerText,
      shown: all.map((i) => [i.alt, i.naturalWidth > 0]),
    };
  });
  for (const alt of ['here', 'by name', 'from public', 'svg'])
    ok(
      `${alt} is shown`,
      saw.shown.some(([a, shown]) => a === alt && shown),
      saw.shown,
    );
  for (const words of ['a gone one', 'gone2.png', 'gone by name', 'odd', 'bad percent', 'text'])
    ok(`"${words}" in place of what is not there`, saw.words.includes(words), saw.words);
  ok(
    'a broken one is only broken',
    saw.shown.some(([a, shown]) => a === 'broken' && !shown),
  );
});

test('pictures with hard names', async ({ open, ok }) => {
  const page = await open('/docs/names');
  const saw = await page.evaluate(async () => {
    const all = [...document.querySelectorAll('.prose img')];
    all.forEach((i) => (i.loading = 'eager'));
    await Promise.all(all.map((i) => i.decode().catch(() => {})));
    const shown = all.filter((i) => i.naturalWidth).map((i) => i.alt);
    return [shown.join(), document.querySelector('.prose').innerText.match(/\w+/g).join()];
  });
  ok('the ones that are there', saw[0] === 'big ending,percent,question', saw);
  ok('words for the others', saw[1] === 'capitals,outside,nowhere,locked', saw);
  ok('nobody gets the others', (await get('/pictures/dot.png')).status === 404);
});

test('hard links', async ({ open, ok }) => {
  const page = await open('/docs/links');
  const saw = await page.evaluate(() =>
    [...document.querySelectorAll('.prose :is(li, blockquote)')].map((li) =>
      [...li.querySelectorAll('a')].map((a) => a.getAttribute('href')).join(),
    ),
  );
  const expected = [
    '/docs/two-words',
    '/docs/two-words#a-part',
    '/docs/plain-1-',
    '/docs/two-words',
  ];
  expected.push(
    '/docs/ai',
    '',
    '',
    '',
    '',
    '/docs/ai',
    '/docs/ai',
    '/docs/ai?plain=1',
    '/docs/ai?a=)b',
    '/docs/ai',
  );
  expected.forEach((e, i) => ok(`number ${i + 1}`, saw[i] === e, saw[i]));
  const inside = await page.locator('.prose a img').getAttribute('alt');
  ok('a picture in a link', inside === 'in a link', inside);

  const plain = await (await get('/docs/links.md')).text();
  for (const written of [
    '[spaces](</docs/two-words.md>)',
    '[spaces and a title](</docs/two-words.md#a-part> "T")',
    '[brackets](/docs/plain-1-.md)',
    '[spaces]: </docs/two-words.md>',
    '[twice]: /docs/ai.md\n[twice]: gone.md',
    '[a question](gone.md?plain=1)',
    '[capitals](AI.md)',
    '[a [name] in it](/docs/ai.md)',
    '[a bracket](/docs/ai.md?a=%29b)',
    "> [q]: /docs/ai.md 'Q'",
    'keeps `[x](ai.md)`, and so does \\[y](ai.md).',
    '```md\n[z](ai.md)\n[z]: ai.md\n```',
  ])
    ok(`${written} in the plain version`, plain.includes(written), plain);
  const [, dot, svg] =
    /!\[a picture\]\((\S+)\) and \[!\[in a link\]\((\S+)\)\]\(\/docs\/ai\.md\)/.exec(plain) ?? [];
  for (const [src, type] of [
    [dot, 'image/png'],
    [svg, 'image/svg+xml'],
  ])
    ok(`${type} there too`, (await get(src ?? '')).headers.get('content-type') === type, src);
});

test('links', async ({ open, ok }) => {
  const page = await open('/docs/zebra');
  const saw = await page.evaluate(() =>
    [...document.querySelectorAll('.prose ol li')].map((li) => {
      const a = li.querySelector('a');
      return [a ? a.getAttribute('href') : null, li.textContent];
    }),
  );
  const ai = 'Lotaki for people and agents';
  const expected = [
    ['/docs/ai', ai],
    ['/docs/ai', ai],
    ['/docs/ai', ai],
    ['/docs/ai', ai],
    ['/docs/ai#second-part', ai],
    ['/docs/ai#second-part', 'the second part'],
    ['/docs/overview', 'An index at the top'],
    ['/docs/sub/below', 'below'],
    [null, 'gone.md'],
    [null, 'a program'],
    [null, 'on my computer'],
    ['#last-part', 'here'],
    ['https://example.com/ai.md', 'elsewhere'],
    ['mailto:a@example.com', 'a letter'],
  ];
  expected.forEach((e, i) => ok(`number ${i + 1}`, `${saw[i]}` === `${e}`, saw[i]));

  const below = await open('/docs/sub/below');
  const up = await below
    .locator('.prose p a')
    .evaluateAll((all) => all.map((a) => [a.pathname, a.textContent]));
  ok('from a folder', `${up}` === `/docs/ai,${ai},/docs/zebra,the links`, up);
});

test('for programs', async ({ ok }) => {
  const list = await (await get('/llms.txt')).text();
  ok('the list has the index', list.includes('(/docs/overview.md)'));
  ok(
    'Markdown of the front page',
    (await (await get('/docs', { Accept: 'text/markdown' })).text()) === list,
  );
  const plain = await (await get('/docs/sub/below.md')).text();
  ok('links work from there', plain.includes('[ai.md](/docs/ai.md)'), plain);
  const set = await (await get('/docs/frontmatter.md')).text();
  ok(
    'and below settings',
    set.startsWith('---\ntitle: From the frontmatter\n') &&
      set.includes('\n# From the text\n\nNo status here, but [a link](/docs/ai.md).'),
    set,
  );
  const deep = await (await get('/docs/deep.md')).text();
  ok('one that is too deep', deep.includes('> > DEEPTEXT'));
  const found = await (await get('/api/search?query=DEEPTEXT')).text();
  ok('and you can find it', found.includes('/docs/deep'), found.slice(0, 200));
  const links = await (await get('/docs/zebra.md')).text();
  ok('a part of a document', links.includes('(/docs/ai.md#second-part)'));
  ok('what is not there stays as it was', links.includes('[gone.md](gone.md)'));
  for (const written of [
    '(/docs/ai.md "Read this")',
    '(</docs/sub/below.md>)',
    "[below]: /docs/sub/below.md 'A title'",
    '(/docs/ai.md?plain=1)',
  ])
    ok(`${written} works too`, links.includes(written), links.slice(-260));
  for (const path of [
    '/docs/gone',
    '/docs/gone.md',
    '/docs/sub/cases',
    '/docs/sub/tools/piece',
    '/docs/locked',
    '/docs/sub/locked',
    '/docs/sub/up/ai',
    '/docs/closed/inside',
    '/docs/nothing',
    '/og/docs/gone/image.png',
  ])
    ok(`${path} is a 404`, (await get(path)).status === 404);
});

await finish();
