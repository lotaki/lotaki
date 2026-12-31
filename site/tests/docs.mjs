// The docs: the documents in ../docs, in the Lotaki theme. See lib.mjs for how to run it.
import { readdirSync, readFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
import { posix } from 'node:path';
import { createElement } from 'react';
import { PAGES } from '../components/site/pages.ts';
import { GROUPS } from '../lib/docs.ts';
import {
  difference,
  finish,
  hiddenFocus,
  layoutProblems,
  pixels,
  settle,
  SITE,
  test,
  text,
  topOf,
  unfocused,
} from './lib.mjs';

// Next.js finds this without its ending, and Node doesn't
registerHooks({
  resolve: (name, from, next) => next(name === 'next/og' ? 'next/og.js' : name, from),
});
const { generateOGImage } = await import('fumadocs-ui/og');

const FOLDER = new URL('../../docs/', import.meta.url);
const FILES = readdirSync(FOLDER, { recursive: true }).filter(
  (f) => f.endsWith('.md') && !/(^|\/)tools\//.test(f),
);
const headOf = (file) => /^# .+/.exec(readFileSync(new URL(file, FOLDER), 'utf8'))[0];
const titleOf = (file) => unmarked(headOf(file).slice(2));
// `ai.rsc` and the like mean something to Next.js, so a dot before a letter is a - there
const pathOf = (file) => `/docs/${file.slice(0, -3).replace(/\.(?=\p{L})/gu, '-')}`;
/** Only what you'd say out loud, because the page and the file differ in all the rest. */
const bare = (words) => words.replace(/[^\p{L}\p{N}]+/gu, '');
const unmarked = (words) => words.replace(/[`*]/g, '');

/** Every link in a text, and what has to become of it. */
function linksIn(prose, file) {
  return [...prose.matchAll(/\[((?:[^\[\]]|\[[^\]]*\])+)\]\((?!https?:)([^)\s]+)\)/g)].map(
    ([all, words, href]) => {
      const [to, part] = href.split('#');
      const target = to ? posix.join(posix.dirname(file), to) : file;
      const page = FILES.includes(target);
      const named = /^[^\s#]+\.md(#\S*)?$/.test(unmarked(words));
      return {
        all,
        href: page && (to ? pathOf(target) : '') + (part ? `#${part}` : ''),
        words: page && named ? titleOf(target) : unmarked(words),
      };
    },
  );
}

/** The documents lib/docs.ts knows. The others are at the end, until somebody sorts them in. */
const SORTED = GROUPS.flatMap((g) => g.pages.map(([page]) => `/docs/${page}`));
const unsorted = FILES.filter((file) => !SORTED.includes(pathOf(file)));
if (unsorted.length && !process.env.PART?.match(/^[^1]/))
  console.log(`Not in lib/docs.ts yet: ${unsorted.join(', ')}`);

/** What every page has to show, read from the files themselves. */
const DOCS = FILES.map((file) => {
  const source = readFileSync(new URL(file, FOLDER), 'utf8');
  const prose = source.replace(/^ *```[\s\S]*?^ *```/gm, '');
  return {
    file,
    path: pathOf(file),
    title: titleOf(file),
    status: /^Status: (draft \d+), (\d+ \w+ \d{4})/m.exec(source)?.slice(1),
    // the first one is the title, and what's below it is a part
    headings: prose
      .match(/^#+(?= )/gm)
      .slice(1)
      .map((marks) => `h${Math.max(2, marks.length)}`)
      .join(),
    // a table that directly follows another is still that table
    tables: prose.match(/(^|\n)(?! *\|).*\n *\|.*\n *\|[-| :]+\|(?=\n)/g)?.length ?? 0,
    // also what's four spaces in, below a line that isn't part of a list
    code:
      (source.match(/^ *```/gm)?.length ?? 0) / 2 +
      (prose.match(/^(?!\s|[-*+] |\d+[.)] ).+\n\n {4}(?=\S)/gm)?.length ?? 0),
    opening: /^(Status: draft|Prototype for piece)/m.test(source),
    links: linksIn(prose, file),
    lines: linesOf(prose, file),
  };
});
/** There's an end to how many sheets of paper the front page can draw. */
const SHEETS = Math.min(64, DOCS.length);
/** The text of every line, the way you'd read it on the page. */
function linesOf(prose, file) {
  let words = prose.replace(/<\/?(code|a)\b[^>]*>|&#\d+;/g, '');
  for (const link of linksIn(prose, file)) words = words.replace(link.all, link.words);
  return words
    .split('\n')
    .map((line) => bare(line.replace(/^\s*\d+\.\s/, '').replace(/\]\(https?:[^)]*\)/g, '')))
    .filter(Boolean);
}
/** What lib/docs.ts says about a page, and the group it has there. */
const inGroup = (path) => GROUPS.find((g) => g.pages.some(([page]) => `/docs/${page}` === path));
const aboutOf = (path) => inGroup(path)?.pages.find(([page]) => `/docs/${page}` === path)[1] ?? '';
const rgb = (hex) => `rgb(${[1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)).join(', ')})`;
const page404 = async (path) => (await fetch(SITE + path)).status;

/* ---------- every document ---------- */

for (const doc of DOCS)
  test(`document ${doc.file}`, async ({ open, ok }) => {
    const page = await open(doc.path, { permissions: ['clipboard-read', 'clipboard-write'] });
    const saw = await page.evaluate(() => {
      const all = (s) => [...document.querySelectorAll(`#nd-page ${s}`)];
      return {
        h1: all('h1').map((h) => h.firstChild.data),
        about: all('h1 span').map((s) => s.textContent.trim()),
        headings: all('.prose :is(h2,h3,h4,h5,h6)')
          .map((h) => h.localName)
          .join(),
        tables: all('table').length,
        code: all('figure pre').length,
        status: all('[data-status]').map((s) => s.textContent),
        links: all('.prose a:not(:is(h2,h3,h4,h5,h6) > a)').map((a) => [
          a.getAttribute('href'),
          a.textContent,
        ]),
        words: document.querySelector('#nd-page').textContent,
        current: [...document.querySelectorAll('#nd-sidebar [aria-current=page]')].map(
          (a) => a.textContent,
        ),
        tab: document.title,
        group: document.querySelector('[data-page-head] > p').firstChild.nextSibling.textContent,
        color: getComputedStyle(document.querySelector('[data-page-head] [data-square]'))
          .backgroundColor,
        search: document.querySelector('meta[name="description"]')?.content ?? '',
        picture: document.querySelector('meta[property="og:image"]').content,
      };
    });
    ok('has its title once', saw.h1.join() === doc.title, saw.h1);
    const about = aboutOf(doc.path);
    ok('says what it is about', saw.about.join() === about, saw.about);
    ok('tells a search engine too', saw.search === about, saw.search);
    ok('is marked in the index', saw.current.includes(doc.title), saw.current);
    const group = inGroup(doc.path);
    ok('says which group it is in', saw.group === (group?.name ?? 'Also here'), saw.group);
    ok('in its colour', saw.color === rgb(group?.color ?? '#a6a49d'), saw.color);
    ok('has a picture to share', saw.picture.endsWith(`/og${doc.path}/image.png`), saw.picture);
    ok('names the tab', saw.tab === `${doc.title} | Lotaki`, saw.tab);
    for (const part of ['headings', 'tables', 'code'])
      ok(`all ${part}`, saw[part] === doc[part], [saw[part], doc[part]]);
    ok('its status, if it has one', saw.status.length === Number(doc.opening), saw.status);
    const words = bare(saw.words);
    const lost = doc.lines.filter((line) => !words.includes(line));
    ok('every line of the file', !lost.length, lost.slice(0, 3));
    if (doc.status)
      ok(
        'the draft and its date',
        saw.status[0].startsWith(`Status: ${doc.status.join(', ')}. `),
        saw.status,
      );
    const inside = saw.links.filter(([href]) => !/^https?:/.test(href));
    const expected = doc.links.filter((l) => l.href).map((l) => [l.href, l.words]);
    ok('every link, where it leads and its name', `${inside}` === `${expected}`, [
      inside.filter((l) => !expected.some((e) => `${e}` === `${l}`)).slice(0, 3),
      expected.filter((e) => !inside.some((l) => `${e}` === `${l}`)).slice(0, 3),
    ]);
    const copied = page.waitForRequest((r) => r.url() === `${SITE}${doc.path}.md`);
    await page.getByRole('button', { name: 'Copy Markdown' }).click();
    ok('copies itself', await copied.then(Boolean, () => false));
  });

for (const doc of DOCS)
  test(`layout of ${doc.file}`, async ({ open, ok }) => {
    for (const width of [360, 1440]) {
      const page = await open(doc.path, { width });
      const problems = await layoutProblems(page);
      if (width > 1279 && problems) delete problems.touch;
      ok(`fits at ${width}`, !problems || !Object.keys(problems).length, problems);
    }
  });

for (const [width, finger] of [
  [360],
  [767],
  [768],
  [1024],
  [1181],
  [1279],
  [1280],
  [1280, true],
  [1920],
  [2560],
  [2560, true],
])
  test(`layout at ${width}${finger ? ' with a finger' : ''}`, async ({ open, ok }) => {
    for (const path of ['/docs', '/docs/agents', '/docs/spec/dql']) {
      const page = await open(path, { width, ...(finger && { isMobile: true, hasTouch: true }) });
      const problems = (await layoutProblems(page)) ?? {};
      if (width > 1279 && !finger) delete problems.touch;
      ok(`${path} fits`, !Object.keys(problems).length, problems);
      const site = page.locator('[data-site-link]:visible');
      const menu = page.locator('#lotaki-bar [aria-controls]');
      const names = await site.allInnerTexts();
      ok(
        `${path} reaches the rest of the site`,
        PAGES.every(([, name]) => names.includes(name)) || (await menu.isVisible()),
        names,
      );
    }
  });

/* ---------- finding your way ---------- */

test('the front page lists every document', async ({ open, ok }) => {
  const page = await open('/docs');
  const [front, index] = await page.evaluate(() =>
    ['[data-shelf] a', '#nd-sidebar a[data-active]'].map((s) =>
      [...document.querySelectorAll(s)].map((a) => a.pathname),
    ),
  );
  const paths = DOCS.map((d) => d.path).sort();
  ok('once each', front.toSorted().join() === paths.join(), front);
  ok('in the same order as the index', index.join() === ['/docs', ...front].join(), index);
  for (const { path, status } of DOCS.filter((d) => d.status))
    ok(
      `${path} has its draft`,
      (await text(page, `[data-shelf] a[href="${path}"] small`)).toLowerCase() === status[0],
    );
  const abouts = await page
    .locator('[data-shelf] a')
    .evaluateAll((all) => all.map((a) => [a.pathname, a.querySelectorAll('span')[1].textContent]));
  const wrong = abouts.filter(([path, about]) => about !== aboutOf(path));
  ok('each with what it is about', !wrong.length, wrong);
  const start = await page
    .locator('[data-first-read] a')
    .evaluateAll((all) => all.map((a) => [a.pathname, a.querySelector('span').textContent]));
  const first = ['/docs/dx', '/docs/design', '/docs/project-plan'];
  ok('and where to start', `${start}` === `${first.map((p) => [p, aboutOf(p)])}`, start);
  const labels = await page.evaluate(() =>
    [...document.querySelectorAll('[data-shelf] a')]
      .filter((a) => a.querySelector('small').textContent === 'Test results')
      .map((a) => a.pathname),
  );
  ok('only prototypes are results', labels.length && labels.every((p) => /prototypes/.test(p)));
  const sheets = Number(await page.locator('[data-relief] canvas').getAttribute('data-sheets'));
  ok('a sheet of paper for each', sheets === SHEETS, sheets);
  await page.locator('[data-shelf] a').first().click();
  await page.waitForURL(`**${front[0]}`);
  ok('opens one', (await page.locator('#nd-page h1').count()) === 1);
});

test('the paper', async ({ open, ok }) => {
  // so tall that the paper stays on screen, because it isn't drawn anywhere else
  const still = await open('/docs', { reducedMotion: 'reduce', height: 9000 });
  const canvas = '[data-relief] canvas';
  const before = await pixels(still, canvas);
  await settle(still, 500);
  ok('stands still if you asked for that', difference(before, await pixels(still, canvas)) === 0);
  await still.locator('[data-shelf] a').nth(5).hover();
  await settle(still);
  ok('lifts the sheet you point at', difference(before, await pixels(still, canvas)) > 0.2);
  await still.mouse.move(5, 5);
  await settle(still);
  ok('and puts it back', difference(before, await pixels(still, canvas)) < 0.05);

  ok('has nothing to pause then', !(await still.locator('[data-relief] button').isVisible()));
  // each sheet lies within the one below it, so the later the document, the smaller what moves
  const lifted = [];
  for (let nth = 0; nth < SHEETS; nth++) {
    await still.locator('[data-shelf] a').nth(nth).hover();
    await settle(still, 120);
    lifted.push(await pixels(still, canvas));
  }
  const moves = (a, b) => a.filter((v, i) => Math.abs(v - b[i]) > 6).length;
  const moved = [0, 6, 12, 18, 23, SHEETS - 1].map((nth) => moves(before, lifted[nth]));
  ok(
    'lifts the right one',
    moved.every((n, i) => n > 0 && !(n > moved[i - 1])),
    moved,
  );
  const twice = lifted.flatMap((p, i) => (i && !moves(p, lifted[i - 1]) ? i : []));
  ok('and another one for the next', !twice.length, twice);
  await still.mouse.move(5, 5);
  await still.locator('[data-shelf] a').nth(5).focus();
  await settle(still);
  ok('also with the keyboard', difference(lifted[5], await pixels(still, canvas)) < 0.05);

  // paper is lit from one side, so look at which colours there are and not at how bright they are
  const hue = (r, g, b) => {
    const [max, min] = [Math.max(r, g, b), Math.min(r, g, b)];
    if (max - min < 36) return;
    const sixth =
      max === r
        ? (g - b) / (max - min)
        : max === g
          ? 2 + (b - r) / (max - min)
          : 4 + (r - g) / (max - min);
    return (sixth * 60 + 360) % 360;
  };
  const seen = Array.from({ length: before.length / 4 }, (_, i) =>
    hue(...before.slice(i * 4, i * 4 + 3)),
  );
  for (const { name, sheets, pages } of GROUPS) {
    const paper = sheets
      .slice(0, pages.length)
      .map((c) => hue(...rgb(c).match(/\d+/g).map(Number)));
    const near = seen.filter((h) => paper.some((p) => Math.abs(((h - p + 540) % 360) - 180) < 9));
    ok(`the paper of ${name}`, near.length > 60, near.length);
  }

  const page = await open('/docs');
  const button = page.locator('[data-relief] button');
  await button.click();
  await settle(page, 300);
  ok('says what the button does next', (await button.innerText()) === 'Play motion');
  const paused = await pixels(page, canvas);
  await settle(page, 600);
  ok('pauses', difference(paused, await pixels(page, canvas)) === 0);

  const flat = await open('/docs', { webgl: false });
  ok(
    'is there without WebGL',
    difference(await pixels(flat, canvas), new Array(57600).fill(0)) > 5,
  );
});

test('headings stop below the bar', async ({ open, ok }) => {
  for (const width of [390, 768, 900, 1279, 1440]) {
    const page = await open('/docs/project-plan', { width, reducedMotion: 'reduce' });
    const wrong = await page.evaluate(async () => {
      const found = [];
      for (const heading of document.querySelectorAll('.prose :is(h2, h3, h4)')) {
        heading.scrollIntoView();
        await new Promise(requestAnimationFrame);
        const bottom = Math.max(
          ...[...document.querySelectorAll('#lotaki-bar, [data-toc-popover]')]
            .filter((e) => e.offsetHeight)
            .map((e) => e.getBoundingClientRect().bottom),
        );
        const range = document.createRange();
        range.selectNodeContents(heading);
        const { top } = range.getBoundingClientRect();
        const end = scrollY + innerHeight >= document.documentElement.scrollHeight - 2;
        if (top < bottom || (top > bottom + 80 && !end)) found.push([heading.id, top, bottom]);
      }
      return found;
    });
    ok(`at ${width}`, !wrong.length, wrong.slice(0, 3));
  }
});

test('Back and new pages', async ({ open, ok }) => {
  const page = await open('/docs/design');
  const at = () => page.evaluate(() => [scrollY, document.activeElement.id]);
  await page.locator('.prose a[href="/docs/storage-core-plan"]').last().click();
  await page.waitForURL('**/storage-core-plan');
  await settle(page, 500);
  ok('a new document gets the focus', (await at())[1] === 'nd-page', await at());
  const ring = () => page.locator('#nd-page').evaluate((e) => getComputedStyle(e).outlineStyle);
  ok('without a ring around all of it', (await ring()) === 'none', await ring());
  await page.goBack();
  await settle(page, 700);
  const [before] = await at();
  ok('nothing has the focus after Back', await unfocused(page));
  await page.keyboard.press('Tab');
  await settle(page);
  const [after] = await at();
  ok('Tab goes on from what you see', before > 1000 && Math.abs(after - before) < 900, [
    before,
    after,
  ]);

  const other = await open('/');
  await other.locator('.bar a[href="/docs"]').first().click();
  await other.waitForURL('**/docs');
  await other.locator('#nd-sidebar a', { hasText: 'Crates' }).click();
  await other.waitForURL('**/crates');
  await other.goBack();
  await other.waitForURL('**/docs');
  await settle(other, 400);
  await other.locator('#lotaki-bar a', { hasText: 'Queries' }).click();
  await other.waitForURL('**/queries');
  await settle(other, 600);
  const id = await other.evaluate(() => document.activeElement.id);
  ok('the rest of the site still gets it after that', id === 'main', id);
});

// one after the other, because there's only one clipboard
test('copying a document', async ({ open, ok }) => {
  for (const path of ['/docs/dx', '/docs/spec/access']) {
    const page = await open(path, { permissions: ['clipboard-read', 'clipboard-write'] });
    await page.evaluate(() => navigator.clipboard.writeText(''));
    await page.getByRole('button', { name: 'Copy Markdown' }).click();
    // a busy computer takes longer to fetch it
    const read = () => page.evaluate(() => navigator.clipboard.readText());
    for (let i = 0; i < 40 && !(await read()); i++) await settle(page, 250);
    const copied = await read();
    const plain = await (await fetch(`${SITE}${path}.md`)).text();
    ok(`gives you the text of ${path}`, copied === plain, copied.slice(0, 60));
  }
});

for (const width of [390, 768, 1024, 1280, 1440])
  test(`Back in a document, then Tab, at ${width}`, async ({ open, ok }) => {
    const page = await open('/docs/building', { width });
    for (const key of ['Tab', 'Shift+Tab']) {
      // far down, with a link right behind the bar
      await page.evaluate(() => {
        const link = [...document.querySelectorAll('.prose a')].find((a) => a.offsetTop > 9000);
        scrollTo({ top: scrollY + link.getBoundingClientRect().top - 20, behavior: 'instant' });
      });
      await settle(page);
      await page.evaluate(() => window.next.router.push('/docs/crates'));
      await page.waitForURL('**/crates');
      await settle(page, 600);
      await page.goBack();
      await page.waitForURL('**/building');
      await settle(page, 900);
      // numbers everything on the page you can reach, and 0 is the first one you can see
      const before = await page.evaluate(() => {
        const bars = [...document.querySelectorAll('#lotaki-bar, [data-toc-popover]')];
        const bottom = Math.max(...bars.map((b) => b.getBoundingClientRect().bottom));
        const all = [
          ...document.querySelectorAll('#nd-page :is(a[href], button, [tabindex="0"])'),
        ].filter((e) => e.checkVisibility());
        const first = all.findIndex((e) => e.getBoundingClientRect().top >= bottom);
        all.forEach((e, i) => (e.dataset.nth = i - first));
        return scrollY;
      });
      ok('Back takes you where you were', before > 5000, before);
      const nth = () => page.evaluate(() => document.activeElement.dataset.nth);
      await page.keyboard.press(key);
      const expected = key === 'Tab' ? '0' : '-1';
      ok(`${key} goes on from there`, (await nth()) === expected, await nth());
      await page.keyboard.press('Tab');
      ok(`and so does the next Tab`, Number(await nth()) === Number(expected) + 1, await nth());
    }
  });

test('the pictures you share', async ({ ok }) => {
  const logo = readFileSync(new URL('../app/icon.svg', import.meta.url), 'base64');
  const picture = (props) => createElement('img', { ...props, width: 64, height: 64, alt: '' });
  for (const { path, title } of DOCS) {
    const expected = generateOGImage({
      title,
      description: aboutOf(path) || undefined,
      site: 'Lotaki',
      icon: picture({ src: `data:image/svg+xml;base64,${logo}` }),
      primaryColor: 'rgba(43, 138, 152, 0.45)',
      primaryTextColor: '#86d3c6',
    });
    const [drawn, there] = await Promise.all(
      [expected, await fetch(`${SITE}/og${path}/image.png`)].map(async (r) =>
        Buffer.from(await r.arrayBuffer()),
      ),
    );
    ok(`has the title of ${path}, what it is about and the logo`, drawn.equals(there));
  }
});

for (const [path, width, place] of [
  ['/docs/building', 390, 0.6],
  ['/docs/building', 768, 0.6],
  ['/docs/spec/dql', 1024, 0.85],
  ['/docs/spec/dql', 1440, 0.85],
  ['/docs/spec/dql', 2560, 0.85],
])
  test(`Shift+Tab after Back stays there: ${path} at ${width}`, async ({ open, ok }) => {
    const page = await open(path, { width, height: 800, reducedMotion: 'reduce' });
    await page.evaluate((part) => {
      const top = part * (document.documentElement.scrollHeight - innerHeight);
      scrollTo({ top, behavior: 'instant' });
    }, place);
    await settle(page, 300);
    await page.evaluate(() => window.next.router.push('/docs/crates'));
    await page.waitForURL('**/crates');
    await settle(page, 600);
    await page.goBack();
    await page.waitForURL(`**${path}`);
    await settle(page, 900);
    // the last control above the window, and how far away it is
    const [before, away] = await page.evaluate(() => {
      const all = [...document.querySelectorAll('#nd-page :is(a[href], button, [tabindex="0"])')];
      const seen = all.filter((e) => e.checkVisibility());
      const bars = [...document.querySelectorAll('#lotaki-bar, [data-toc-popover]')];
      const bar = Math.max(...bars.map((b) => b.getBoundingClientRect().bottom));
      const nth = seen.findIndex((e) => e.getBoundingClientRect().top >= bar);
      seen[nth - 1].dataset.expected = '';
      return [scrollY, Math.max(0, bar - seen[nth - 1].getBoundingClientRect().top)];
    });
    await page.keyboard.press('Shift+Tab');
    await settle(page, 300);
    const [after, reached, visible] = await page.evaluate(() => {
      const e = document.activeElement;
      const { top, bottom } = e.getBoundingClientRect();
      const bars = [...document.querySelectorAll('#lotaki-bar, [data-toc-popover]')];
      const bar = Math.max(...bars.map((b) => b.getBoundingClientRect().bottom));
      return [scrollY, 'expected' in e.dataset, bottom > bar && top < innerHeight];
    });
    ok('reaches the one before', reached);
    ok('where you see it', visible);
    ok('and goes no further than that', Math.abs(after - before) <= away + 500, [
      before,
      after,
      away,
    ]);
  });

test('the index of a page', async ({ open, ok }) => {
  const page = await open('/docs/design');
  const items = page.locator('#nd-toc a');
  ok(
    'lists its headings',
    (await items.count()) === DOCS.find((d) => d.file === 'design.md').headings.split(',').length,
  );
  await items.nth(5).click();
  await settle(page, 700);
  ok('marks where you are', (await items.nth(5).getAttribute('data-active')) === 'true');
  const [name, hash] = await items.nth(5).evaluate((a) => [a.textContent, a.hash]);
  await page.keyboard.press('Tab');
  const next = await page.evaluate(() => document.activeElement.hash);
  ok(`Tab goes on from "${name}"`, next === hash, next);
  await page.goBack();
  await settle(page, 500);
  ok('Back lets go of it', await unfocused(page));

  for (const width of [360, 900]) {
    const small = await open('/docs/spec/dql', { width });
    await small.locator('[data-toc-popover] button').first().click();
    await settle(small, 500);
    ok(`opens at ${width}`, await small.locator('[data-toc-popover] a').nth(3).isVisible());
    const problems = await layoutProblems(small);
    ok('and is easy to touch', !problems, problems);
  }
});

test('the menu on a phone', async ({ open, ok }) => {
  const page = await open('/docs/dx', { width: 390 });
  const button = page.locator('#lotaki-bar [aria-controls]');
  const drawer = page.locator('#nd-sidebar-mobile');
  await button.click();
  await settle(page, 400);
  ok('opens', await drawer.isVisible());
  const problems = await layoutProblems(page);
  ok('its targets are big enough', !problems?.touch, problems);
  const names = await drawer.locator('a').allInnerTexts();
  ok(
    'has the site',
    ['How it works', 'Queries', 'Agents', 'Docs'].every((n) => names.includes(n)),
    names,
  );
  ok(
    'has the documents',
    DOCS.every((d) => names.some((n) => n.trim() === d.title)),
    names,
  );
  await page.keyboard.press('Escape');
  await settle(page, 400);
  ok('Escape closes it', !(await drawer.isVisible()));
  await button.click();
  await settle(page, 400);
  await drawer.getByText('Crates', { exact: true }).click();
  await page.waitForURL('**/docs/crates');
  await settle(page, 600);
  ok('closes when you pick something', !(await drawer.isVisible()));
});

/** Opens the search. A busy computer may still be starting the page, and then a click does nothing. */
async function searchFrom(page, button) {
  const dialog = page.getByRole('dialog');
  for (let i = 0; i < 40 && !(await dialog.isVisible()); i++) {
    // when it opens just before the click, it's in the way of the button
    await button.click({ timeout: 2000 }).catch(() => {});
    await settle(page, 400);
  }
  return dialog;
}

test('search', async ({ open, ok }) => {
  const page = await open('/docs');
  const dialog = await searchFrom(page, page.locator('#lotaki-bar [data-search-full]'));
  const answered = page.waitForResponse((r) => r.url().includes('query=tombstone'));
  await dialog.getByRole('combobox').or(dialog.locator('input')).first().fill('tombstone');
  await answered;
  await settle(page, 500);
  const none = await page.getByRole('dialog').innerText();
  const inDocs = DOCS.some((d) => /tombstone/i.test(readFileSync(new URL(d.file, FOLDER), 'utf8')));
  ok('answers from the documents', inDocs === !none.includes('No results'), none.slice(0, 200));
  for (const [word, title] of [
    ['fjall', 'Cheap branches: results'],
    ['approvals', 'Agents that run inside Lotaki'],
  ]) {
    const found = await (await fetch(`${SITE}/api/search?query=${word}`)).json();
    const names = found
      .filter((f) => f.type === 'page')
      .map((f) => f.content.replace(/<[^>]+>/g, ''));
    ok(`finds ${word}`, names.includes(title), names);
  }
});

for (const [width, finger] of [[360], [900], [1440, true]])
  test(`search is easy to touch at ${width}`, async ({ open, ok }) => {
    const page = await open('/docs/dx', {
      width,
      ...(finger && { isMobile: true, hasTouch: true }),
    });
    const button = page
      .locator('#lotaki-bar :is([data-search-full], [data-search]):visible')
      .first();
    const dialog = await searchFrom(page, button);
    await dialog.locator('input').fill('query');
    await dialog.locator('[role=option]').nth(3).waitFor();
    const small = await dialog.evaluate((all) =>
      [...all.querySelectorAll('button, input, a, [role=option]')]
        .filter((e) => e.checkVisibility())
        .map((e) => [e.tagName, e.getBoundingClientRect()])
        .filter(([, { width, height }]) => width < 43.5 || height < 43.5)
        .map(([name, { width, height }]) => `${name} ${width | 0}x${height | 0}`),
    );
    ok('everything is big enough', !small.length, [...new Set(small)]);
    const problems = (await layoutProblems(page)) ?? {};
    // a result is one line, and opening it shows the rest
    delete problems.cut;
    // a mouse doesn't need as much room on the page behind it
    if (width > 1279) delete problems.touch;
    ok('and fits', !Object.keys(problems).length, problems);
  });

test('dark and light', async ({ open, ok }) => {
  const page = await open('/docs/dx');
  const colors = () =>
    page.evaluate(() => {
      const over = (s) => getComputedStyle(document.querySelector(s));
      return [over('body').backgroundColor, over('#nd-page h1').color];
    });
  const dark = await colors();
  ok('starts dark', dark[0] === 'rgb(29, 29, 28)', dark);
  await page.locator('[data-theme-toggle]').click();
  await settle(page, 500);
  const light = await colors();
  ok('turns light', light[0] === 'rgb(243, 240, 231)' && light[1] === 'rgb(27, 25, 23)', light);
  await page.reload();
  await settle(page, 500);
  ok('stays light', (await colors()).join() === light.join());
  await page.evaluate(() => window.next.router.push('/'));
  await page.waitForURL((u) => u.pathname === '/');
  await settle(page, 600);
  ok(
    'the rest of the site is dark anyway',
    (await page.evaluate(
      () => getComputedStyle(document.querySelector('.site')).backgroundColor,
    )) === 'rgb(29, 29, 28)',
  );
});

test('contrast', async ({ open, ok }) => {
  for (const light of [false, true]) {
    const page = await open('/docs/agents');
    if (light) await page.locator('[data-theme-toggle]').click();
    await settle(page, 500);
    const weak = await page.evaluate(() => {
      const g = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext(
        '2d',
        { willReadFrequently: true },
      );
      const parts = (color) => {
        g.clearRect(0, 0, 1, 1);
        g.fillStyle = color;
        g.fillRect(0, 0, 1, 1);
        return [...g.getImageData(0, 0, 1, 1).data];
      };
      const lum = ([r, g, b]) =>
        [r, g, b]
          .map((v) => (v /= 255) && (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4))
          .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
      const behind = (e) => {
        for (; e; e = e.parentElement) {
          const c = parts(getComputedStyle(e).backgroundColor);
          if (c[3] > 250) return c;
        }
        return parts(getComputedStyle(document.body).backgroundColor);
      };
      const bad = new Set();
      const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      while (walker.nextNode()) {
        const e = walker.currentNode.parentElement;
        if (
          !walker.currentNode.data.trim() ||
          e.closest('script,style') ||
          !e.checkVisibility({ opacityProperty: true })
        )
          continue;
        const [a, b] = [lum(parts(getComputedStyle(e).color)), lum(behind(e))].sort(
          (x, y) => y - x,
        );
        if ((a + 0.05) / (b + 0.05) < 4.5) bad.add(walker.currentNode.data.trim().slice(0, 30));
      }
      return [...bad];
    });
    ok(light ? 'light' : 'dark', !weak.length, weak.slice(0, 8));
  }
});

test('the keyboard', async ({ open, ok }) => {
  for (const path of ['/docs', '/docs/scale']) {
    const { hidden, stops } = await hiddenFocus(await open(path));
    ok(`${path} always shows the focus`, !hidden.length && stops > 30, { hidden, stops });
  }
});

/* ---------- for programs ---------- */

test('the plain versions', async ({ ok }) => {
  const list = await (await fetch(`${SITE}/llms.txt`)).text();
  const everything = await (await fetch(`${SITE}/llms-full.txt`)).text();
  const front = await fetch(`${SITE}/docs`, { headers: { Accept: 'text/markdown' } });
  ok('the front page is the list', (await front.text()) === list, front.status);
  for (const doc of DOCS) {
    const source = readFileSync(new URL(doc.file, FOLDER), 'utf8');
    const plain = await (await fetch(`${SITE}${doc.path}.md`)).text();
    const asked = await fetch(`${SITE}${doc.path}`, { headers: { Accept: 'text/markdown' } });
    ok(`${doc.file} comes when you ask for Markdown`, (await asked.text()) === plain);
    ok(`${doc.file} is in the full text`, everything.includes(plain.trim()));
    const lost = [...plain.matchAll(/\]\((\/docs\/[^)#]+)\.md/g)]
      .map((m) => m[1])
      .filter((path) => !DOCS.some((d) => d.path === path));
    ok(`${doc.file} links to what's there`, !lost.length, lost);
    ok(
      `${doc.file} starts with its title`,
      plain.startsWith(`${headOf(doc.file)}\n`),
      plain.slice(0, 80),
    );
    ok(`${doc.file} has it once`, plain.split(`${headOf(doc.file)}\n`).length === 2);
    ok(`${doc.file} is all there`, plain.length > source.length * 0.95, [
      plain.length,
      source.length,
    ]);
    ok(`${doc.file} is listed`, list.includes(`[${doc.title}](${doc.path}.md)`));
    ok(`${doc.file} has a picture`, (await page404(`/og${doc.path}/image.png`)) === 200);
  }
  ok('no page for what is not there', (await page404('/docs/nothing')) === 404);
  ok('no picture either', (await page404('/pictures/none.png')) === 404);
  ok('the starter pages are gone', (await page404('/docs/test')) === 404);
});

test('what the front page says', async ({ open, ok }) => {
  const page = await open('/docs');
  const words = await page.evaluate(() => `${document.title} ${document.body.innerText}`);
  ok('no dashes', !/[\u2013\u2014]/.test(words));
  ok('says it is in design', /in design/i.test(words) && /before any of it is built/.test(words));
  ok('has a title', (await page.title()) === 'The Lotaki documents | Lotaki', await page.title());
  ok('starts below the bar', (await topOf(page, '#nd-page h1')) > 78);
});

await finish();
