// The landing page and its four sub pages. See lib.mjs for how to run it.
import { readFile } from 'node:fs/promises';
import {
  clickInBar,
  difference,
  finish,
  faint,
  focused,
  group,
  hiddenFocus,
  layoutProblems,
  pixels,
  settle,
  SITE,
  test,
  text,
  topOf,
  unfocused,
  WIDTHS,
} from './lib.mjs';

const PAGES = [
  '/',
  '/how-it-works',
  '/multi-tenancy',
  '/queries',
  '/extensions',
  '/crdt',
  '/live',
  '/auth',
  '/permissions',
  '/agents',
  '/security',
  '/plan',
];
const hasClass = (page, selector, name) =>
  page.evaluate(([s, n]) => document.querySelector(s).classList.contains(n), [selector, name]);
/** The marked item of the index that has `id`. The landing page has two indexes. */
const currentItem = (page, id) =>
  page.evaluate((id) => document.querySelector(`.story:has(${id}) .idx [aria-current]`).hash, id);
const jump = (page, selector) =>
  page.evaluate((s) => document.querySelector(s).scrollIntoView({ behavior: 'instant' }), selector);

/* ---------- layout ---------- */

for (const path of PAGES) {
  for (const width of WIDTHS)
    test(`layout ${path} at ${width}`, async ({ open, ok }) => {
      const page = await open(path, { width });
      const problems = await layoutProblems(page);
      ok('fits', !problems, problems);
      ok(
        'index beside the story',
        (await page.locator('.idx').first().isVisible()) === width > 980,
      );
      const covered = await page.evaluate(() => {
        const bad = [];
        document.querySelectorAll('main button,main a,main input,main h2,main pre').forEach((e) => {
          if (!e.offsetWidth) return;
          e.scrollIntoView({ block: 'center', behavior: 'instant' });
          const r = e.getBoundingClientRect();
          const top = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
          if (!top || (top.tagName === 'CANVAS' && !e.contains(top)))
            bad.push(e.textContent.slice(0, 24) || e.id);
        });
        return bad;
      });
      ok('no picture over the content', !covered.length, covered);
    });

  if (path !== '/')
    for (const width of [390, 1440])
      test(`every choice on ${path} at ${width}`, async ({ open, ok }) => {
        const page = await open(path, { width });
        const count = await page.locator('main button').count();
        ok('has controls', count >= 10, count);
        for (let i = 0; i < count; i++) {
          const name = await page.evaluate((i) => {
            const button = document.querySelectorAll('main button')[i];
            if (!button || button.disabled || button.matches('.mo')) return '';
            button.click();
            return button.textContent;
          }, i);
          if (!name) continue;
          const problems = await layoutProblems(page);
          ok(`fits after "${name}"`, !problems, problems);
        }
        for (const key of ['Home', 'End'])
          for (const slider of await page.locator('input[type=range]').all()) {
            await slider.focus();
            await page.keyboard.press(key);
          }
        const problems = await layoutProblems(page);
        ok('fits with sliders at the end', !problems, problems);
      });

  test(`side items on ${path}`, async ({ open, ok }) => {
    const page = await open(path);
    const items = await page.evaluate(() =>
      [...document.querySelectorAll('.idx a')].map((a) => a.hash),
    );
    ok('has them', items.length > 3, items);
    for (const id of items.toReversed()) {
      await jump(page, id);
      await settle(page, 150);
      ok(`follows to ${id}`, (await currentItem(page, id)) === id, await currentItem(page, id));
      ok(`caption for ${id}`, (await text(page, '.sd .cn')).length > 0);
    }
    for (const id of [items[1], items.at(-1), items[0]]) {
      await page.locator(`.idx a[href="${id}"]`).click();
      await settle(page, 1300);
      ok(`goes to ${id}`, Math.abs((await topOf(page, id)) - 88) < 4, await topOf(page, id));
      ok(
        `marks ${id}`,
        (await currentItem(page, id)) === id && page.url().endsWith(id),
        page.url(),
      );
    }
    await page.keyboard.press('Tab');
    ok('Tab carries on in that chapter', await focused(page, items[0]));
  });

  test(`focus ring on ${path}`, async ({ open, ok }) => {
    const { hidden, stops } = await hiddenFocus(await open(path));
    ok('always shows', !hidden.length && stops > 14, { hidden, stops });
  });
}

/* ---------- getting around ---------- */

test('moving between pages', async ({ open, ok }) => {
  const page = await open('/');
  await page.evaluate(() => (window.sameVisit = true));
  for (const [name, path, heading, nested] of [
    ['Engine', '/how-it-works', null, true],
    ['Multi-Tenancy', '/multi-tenancy', 'Native multi-tenancy', true],
    ['Pipelines', '/queries', 'Query, pipe, and compute', true],
    ['Extensions', '/extensions', 'Extend the engine', true],
    ['CRDT', '/crdt', 'Conflict-free columns', true],
    ['Live Queries', '/live', 'Every query can go live', true],
    ['Auth', '/auth', 'Auth built into your data', true],
    ['Permissions', '/permissions', 'Every rule. One check', true],
    ['Agents', '/agents', null, false],
    ['Roadmap', '/plan', null, false],
  ]) {
    await page.evaluate(() => scrollTo({ top: 1500, behavior: 'instant' }));
    if (nested) await page.locator('.bar .dd summary').click();
    await page.locator('.bar').getByRole('link', { name, exact: true }).click();
    await page.waitForURL(SITE + path);
    await settle(page, 500);
    ok(`${path} opens at its top`, (await page.evaluate(() => scrollY)) === 0);
    ok(`${path} without a reload`, await page.evaluate(() => window.sameVisit));
    ok(
      `${path} is marked`,
      (await page.locator('.bar .x[aria-current],.bar .dd summary[aria-current]').count()) === 1,
    );
    ok(`${path} has one heading`, (await page.locator('h1').count()) === 1);
    if (heading) ok(`${path} says so`, (await text(page, 'h1')).includes(heading));
    ok(`${path} draws`, difference(await pixels(page, 'main canvas'), Array(57600).fill(0)) > 5);
  }
  await page.locator('.logo').first().click();
  await page.waitForURL(`${SITE}/`);
  ok('the logo goes home', (await text(page, 'h1')).startsWith('The database for AI'));

  // hovering Platform opens the nested menu, moving into the panel keeps it open, leaving closes it
  await page.locator('.bar .dd summary').hover();
  ok('Platform opens on hover', await page.locator('.bar .dd[open]').isVisible());
  await page.locator('.bar .dd .dd-panel').hover();
  await settle(page, 220);
  ok('Platform stays open over panel', await page.locator('.bar .dd[open]').isVisible());
  await page.locator('.logo').first().hover();
  await settle(page, 240);
  ok('Platform closes on leave', (await page.locator('.bar .dd[open]').count()) === 0);
});

test('Back after a side item', async ({ open, ok }) => {
  const page = await open('/how-it-works');
  const item = page.locator('.idx a').nth(2);
  await item.scrollIntoViewIfNeeded();
  const start = await page.evaluate(() => scrollY);
  await item.click();
  await settle(page, 1200);
  const hash = await page.evaluate(() => location.hash);
  await clickInBar(page, '.bar .dd summary');
  await page.locator('.bar .dd a[href="/queries"]').click();
  await page.waitForURL('**/queries');
  await settle(page, 400);
  await page.goBack();
  await settle(page, 900);
  ok(
    'the page changes with the address',
    page.url().endsWith(`/how-it-works${hash}`) && (await page.locator('#clash').count()) === 1,
    page.url(),
  );
  ok(
    'at the chapter you left',
    Math.abs((await topOf(page, hash)) - 88) < 8,
    await topOf(page, hash),
  );
  await page.goBack();
  await settle(page, 900);
  ok(
    'Back again goes to where you were before',
    Math.abs((await page.evaluate(() => scrollY)) - start) < 8,
    [start, await page.evaluate(() => scrollY)],
  );
  await page.goForward();
  await page.goForward();
  await settle(page, 900);
  ok(
    'Forward works too',
    page.url().endsWith('/queries') && (await page.locator('#build').count()) === 1,
  );
});

test('links from other pages to a chapter', async ({ open, ok }) => {
  const page = await open('/plan#v12');
  await settle(page, 600);
  ok(
    'a hash opens its chapter',
    Math.abs((await topOf(page, '#v12')) - 88) < 4,
    await topOf(page, '#v12'),
  );
});

for (const [width, id] of [
  [1440, '#undo'],
  [1440, '#recall'],
  [1000, '#agents'],
  [390, '#recall'],
  [390, '#query'],
])
  test(`a reload keeps ${id} at ${width}`, async ({ open, ok }) => {
    const page = await open('/', { width });
    await page.evaluate((id) => {
      const { top } = document.querySelector(id).getBoundingClientRect();
      scrollTo({ top: scrollY + top - 150, behavior: 'instant' });
    }, id);
    for (let i = 0; i < 2; i++) {
      await settle(page, 300);
      await page.reload();
      await settle(page, 1000);
      ok('in place', Math.abs((await topOf(page, id)) - 150) < 8, await topOf(page, id));
    }
  });

test('every link goes somewhere', async ({ open, ok }) => {
  const seen = new Map();
  for (const path of PAGES) {
    const page = await open(path);
    const links = await page.evaluate(() =>
      [...document.querySelectorAll('a[href]')].map((a) => a.href),
    );
    for (const link of new Set(links)) {
      if (!link.startsWith(SITE)) {
        ok(`${path} only leaves for GitHub`, link === 'https://github.com/lotaki/lotaki', link);
        continue;
      }
      const [target, id] = link.split('#');
      if (!seen.has(target)) {
        const reply = await page.request.get(target);
        seen.set(target, reply.ok() ? await reply.text() : '');
      }
      ok(
        `${path} to ${link}`,
        seen.get(target) && (!id || seen.get(target).includes(`id="${id}"`)),
        link,
      );
    }
  }
});

test('phone menu', async ({ open, ok }) => {
  const page = await open('/', { width: 390 });
  await page.getByLabel('Menu').click();
  const link = page.locator('.mn a', { hasText: 'Agents' });
  ok('opens', await link.isVisible());
  await page.keyboard.press('Escape');
  ok('Escape closes it', !(await link.isVisible()) && (await focused(page, '.mn summary')));
  await page.getByLabel('Menu').click();
  await link.click();
  await page.waitForURL('**/agents');
  await settle(page);
  ok('closes when you pick', !(await page.locator('.mn a').first().isVisible()));
  await page.getByLabel('Menu').click();
  await page.goBack();
  await settle(page, 400);
  ok('and when you go Back', !(await page.locator('.mn a').first().isVisible()));
});

test('skip link', async ({ open, ok }) => {
  const page = await open('/queries');
  await page.keyboard.press('Tab');
  ok('is first', await focused(page, '.skip'));
  await page.keyboard.press('Enter');
  await page.keyboard.press('Tab');
  ok('goes past the menu', await focused(page, 'main'));
});

test('the docs keep their own look', async ({ open, ok }) => {
  const looks = (page) =>
    page.evaluate(() =>
      [...document.querySelectorAll('body *')]
        .filter((e) => e.offsetWidth && !e.closest('next-route-announcer'))
        .slice(0, 160)
        .map((e) => {
          const s = getComputedStyle(e);
          return [
            e.tagName,
            s.fontSize,
            s.color,
            s.padding,
            s.margin,
            s.backgroundColor,
            s.boxSizing,
          ].join();
        }),
    );
  const direct = await open('/docs');
  const visited = await open('/');
  // go there the way a link would, so the site's styles stay loaded
  await visited.evaluate(() => window.next.router.push('/docs'));
  await visited.waitForURL('**/docs');
  await settle(visited, 800);
  const [a, b] = [await looks(direct), await looks(visited)];
  ok(
    'the same after visiting the site',
    a.join('\n') === b.join('\n'),
    a.filter((x, i) => x !== b[i]).slice(0, 3),
  );
});

/* ---------- words ---------- */

test('what the pages say', async ({ open, ok }) => {
  for (const path of PAGES) {
    const page = await open(path);
    const words = await page.evaluate(() => `${document.title} ${document.body.innerText}`);
    ok(`${path} has no dashes`, !/[\u2013\u2014]/.test(words));
    ok(`${path} uses the right name`, !/LotakiDB/i.test(words) && /Lotaki/.test(words));
    ok(
      `${path} is marketing-ready`,
      !/\b(in (active |early )?development|in design|no release to install yet|made-up (data|tickets)|still to prove|before any of it is built|plenty could go wrong|if it runs long)\b/i.test(
        words,
      ),
    );
    ok(
      `${path} has a title of its own`,
      path === '/' || !/^Lotaki$/.test(await page.title()),
      await page.title(),
    );
  }
});

/* ---------- landing page ---------- */

test('every icon has a drawing', async ({ ok }) => {
  const read = (path) => readFile(new URL(path, import.meta.url), 'utf8');
  const [names] = (await read('../components/site/icon.tsx')).match(/type IconName =[^;]+;/);
  const drawn = new Set(
    [...(await read('../public/icons.svg')).matchAll(/<symbol id="([^"]+)"/g)].map((m) => m[1]),
  );
  const wanted = [...names.matchAll(/'([^']+)'/g)].map((m) => m[1]);
  const missing = wanted.filter((name) => !drawn.has(name));
  ok('all of them', wanted.length > 50 && !missing.length, missing);
});

test('the contrast check itself', async ({ open, ok }) => {
  const page = await open('/', { reducedMotion: 'reduce' });
  await page.evaluate(() => {
    const box = (style, inside) => `<div style="${style}">${inside}</div>`;
    const text = (color, word) => `<i style="color: ${color}">${word}</i>`;
    const cases = document.createElement('div');
    cases.id = 'cases';
    cases.innerHTML = [
      box('background: #fff', text('#777', 'gray') + text('#767676', 'darker gray')),
      // 4.17 to 1 and 5.4 to 1, because the box fades with its text
      box('background: #fff', box('background: #111; opacity: 0.55', text('#fff', 'faded panel'))),
      box(
        'background: #1d1d1c',
        box('background: #ebe8df; opacity: 0.55', text('#141414', 'faded button')),
      ),
      box(
        'background: #fff',
        box('background: #00000080', text('#333', 'on a shade') + text('#000', 'black on a shade')),
      ),
      box(
        'background: #161616',
        box('opacity: 0.7', box('opacity: 0.6', text('#ddd', 'faded twice'))),
      ),
      box('background: #fff', box('opacity: 0', text('#fff', 'not to be seen'))),
      box('background: #161616', text('#ffffff66', 'see-through words')),
    ].join('');
    document.body.append(cases);
  });
  const weak = await faint(page, '#cases');
  ok(
    'finds the weak ones only',
    weak.join() === 'gray,faded panel,on a shade,faded twice,see-through words',
    weak,
  );
});

test('the ticket desk', async ({ open, ok }) => {
  // without motion it doesn't run by itself, so it's the same however long the page takes
  const page = await open('/', { reducedMotion: 'reduce' });
  const slider = page.locator('#log-position');
  const status = group(page, 'Ticket status').getByRole('button');
  const records = group(page, 'Change log records').getByRole('button');
  const queries = group(page, 'Query').getByRole('button');
  const tickets = group(page, 'Tickets').getByRole('button');

  await slider.focus();
  const before = await text(page, 'label[for=log-position]');
  // where each colour starts and ends, as a number of rows
  const shares = () =>
    page.locator('.cols i').evaluate((e) => {
      const ends = [...getComputedStyle(e).backgroundImage.matchAll(/([\d.]+)%/g)].map(
        (m) => +m[1],
      );
      const rows = document.querySelectorAll('.tk > button').length;
      return [0, 2, 4, 6].map((i) => Math.round(((ends[i + 1] - ends[i]) * rows) / 100));
    });
  const readable = async (when) => {
    const weak = await faint(page, '.home, .app, .cap');
    ok(`you can read it all ${when}`, !weak.length, weak);
  };
  await readable('now');
  ok('the heading shows the shares', (await shares()).join() === '1,2,1,5', await shares());
  await status.nth(3).click();
  ok('and follows', (await shares()).join() === '1,1,1,6', await shares());
  ok('a change adds a record', (await text(page, 'label[for=log-position]')) !== before);
  ok('the row changes', /Solved/.test(await tickets.first().innerText()));
  ok('the log says who', /You/.test(await records.first().innerText()));
  ok('and so does the row', /You/.test(await tickets.first().innerText()));
  ok('only the last one', (await page.locator('.tk .cell b').count()) === 1);
  const foot = () => text(page, '.ftr');
  ok(
    'the bar below too',
    /^9 rows\s*You set Status of 1042 to Solved\s*Live$/.test(await foot()),
    await foot(),
  );
  ok('it counts its records', /^5 records/.test(await text(page, '.ins h2 span')));

  await slider.focus();
  for (let i = 0; i < 3; i++) await page.keyboard.press('ArrowLeft');
  ok('the arrow keys go back', await hasClass(page, '.app', 'past'));
  ok('the row goes back too', !/Solved/.test(await tickets.first().innerText()));
  ok('the past is read-only', await status.first().isDisabled());
  ok(
    'and says so, with the change of then',
    /^9 rows\s*Mika set Status of 1039 to In progress\s*Read-only$/.test(await foot()),
    await foot(),
  );
  const names = await page.locator('.tk .cell b').allInnerTexts();
  ok('the name in the row is of then', names.join() === 'Mika', names);
  ok('on the right row', /1039/.test(await text(page, '.tk .hot')));
  ok('the shares are of then', (await shares()).join() === '0,1,3,5', await shares());
  await readable('looking back');
  ok('with fewer records', /^3 records/.test(await text(page, '.ins h2 span')));
  const menu = () => text(page, '.side .on');
  ok('the menu says where you are', /^Tables/.test(await menu()), await menu());
  await queries.nth(1).click();
  ok('also in a query', /^Queries/.test(await menu()), await menu());
  const then = await tickets.count();
  ok('no rows, no shares', !then && !(await page.locator('.cols i').count()), then);
  await page.getByRole('button', { name: 'Back to now' }).click();
  ok('a query answers for its moment', then !== (await tickets.count()), then);
  ok(
    'back to now',
    !(await hasClass(page, '.app', 'past')) && (await focused(page, '#log-position')),
  );
  ok('only of the rows you see', (await shares()).join() === '1,0,0,0', await shares());
  await queries.nth(2).click();
  ok('the search finds two', (await tickets.count()) === 2);
  await tickets.nth(1).click();
  ok('a ticket can be picked', (await tickets.nth(1).getAttribute('aria-pressed')) === 'true');
  await records.nth(3).click();
  ok('a record takes you there', await hasClass(page, '.app', 'past'));
  await slider.focus();
  await page.keyboard.press('Home');
  ok('nothing changed before the first', !(await page.locator('.tk .cell b').count()));
  ok('so nobody did it', /^2 rows\s*Read-only$/.test(await foot()), await foot());
});

test('the front page at every size', async ({ open, ok }) => {
  for (const width of [360, 390, 530, 700, 770, 850, 900, 1000, 1240, 1262, 1440, 2560]) {
    const page = await open('/', { width, reducedMotion: 'reduce' });
    const saw = await page.evaluate(() => {
      const all = (selector) =>
        [...document.querySelectorAll(selector)].filter((e) => e.checkVisibility());
      const box = (selector) => document.querySelector(selector).getBoundingClientRect();
      const range = document.createRange();
      range.selectNodeContents(document.querySelector('h1').firstChild);
      const rows = all('.tk > button');
      return {
        lines: range.getClientRects().length,
        rows: rows.map((e) => e.offsetHeight),
        cut: all('.tk *, .cols *, .side *, .qs *, .ftr, .ftr *')
          .filter(
            (e) =>
              e instanceof HTMLElement &&
              e.scrollWidth > e.clientWidth + 1 &&
              getComputedStyle(e).display !== 'inline',
          )
          .map((e) => e.textContent),
        inside: rows.every((row) => {
          const { top, bottom } = row.getBoundingClientRect();
          return [...row.children].every((e) => {
            const r = e.getBoundingClientRect();
            return !r.height || (r.top >= top - 1 && r.bottom <= bottom + 1);
          });
        }),
        beside: box('.ins').left >= box('.mid').right,
        below: box('.ins').top >= box('.mid').bottom,
        wide: [box('.ins').width, box('.mid').width],
        menu: all('.side').length === 1,
        bar: document.querySelector('.ftr').offsetHeight,
      };
    });
    ok(
      `${width}: the title`,
      saw.lines === ([360, 390, 770, 850].includes(width) ? 2 : 1),
      saw.lines,
    );
    ok(
      `${width}: nine rows you can press`,
      saw.rows.length === 9 && Math.min(...saw.rows) >= 44,
      saw.rows,
    );
    ok(`${width}: none too high`, Math.max(...saw.rows) < 82, saw.rows);
    ok(`${width}: nothing sticks out of a row`, saw.inside);
    ok(`${width}: all the words fit`, !saw.cut.length, saw.cut);
    ok(
      `${width}: the ticket is next to the table`,
      width > 760 ? saw.beside : saw.below && saw.wide[0] === saw.wide[1],
      saw.wide,
    );
    ok(`${width}: the menu, if there's room`, saw.menu === width > 1260);
    ok(`${width}: one line at the bottom`, saw.bar < 44, saw.bar);
    // a query with two rows doesn't stretch them
    await group(page, 'Query').getByRole('button').nth(2).click();
    const tall = await page
      .locator('.tk > button')
      .first()
      .evaluate((e) => e.offsetHeight);
    ok(`${width}: two rows are as high as nine`, tall < 82, tall);
  }
});

test('a long log', async ({ open, ok }) => {
  const page = await open('/');
  const position = async () => +(await text(page, 'label[for=log-position] b')).replace(/\D/g, '');
  const status = group(page, 'Ticket status').getByRole('button');
  for (let i = 0; i < 45; i++) await status.nth(i % 4).click();
  const slider = page.locator('#log-position');
  await slider.focus();
  ok('keeps forty records', (await slider.getAttribute('max')) === '40');
  await page.keyboard.press('Home');
  const oldest = await position();
  const versions = (await group(page, 'Tickets').locator('button > em').allInnerTexts()).map(
    (v) => +v.replace(/\D/g, ''),
  );
  ok('rows keep their versions', Math.max(...versions) === oldest, [oldest, versions]);
  // 4 at first, and 45 changes, of which the last 40 can still be taken back
  const made = await text(page, '.ins h2 span');
  ok('and how many records they took', /^9 records/.test(made), made);
  await page.keyboard.press('ArrowRight');
  const step = (await position()) - oldest;
  ok('positions stay in order', step > 0 && step < 4, step);
});

test('the desk runs by itself until you touch it', async ({ open, ok }) => {
  const page = await open('/');
  const position = () => text(page, 'label[for=log-position] b');
  const first = await position();
  const said = () => page.locator('.ins [role=status]').textContent();
  await settle(page, 4200);
  ok('it runs', (await position()) !== first);
  ok('without talking over a screen reader', (await said()) === '');
  await group(page, 'Change log records').getByRole('button').last().focus();
  const touched = await position();
  await page.evaluate(() => scrollTo(0, 500));
  await settle(page, 4200);
  ok('it stops', (await position()) === touched);
  await page.locator('#log-position').focus();
  await page.keyboard.press('Home');
  const once = await said();
  await page.keyboard.press('ArrowRight');
  ok('looking back is announced once', /read-only/.test(once) && (await said()) === once, once);
  await group(page, 'Change log records').getByRole('button').last().focus();
  ok('focus stays', await focused(page, '.lg'));
  ok('the page stays', (await page.evaluate(() => scrollY)) === 500);
});

test('the desk goes back by itself', async ({ open, ok }) => {
  // the same, twelve times as fast
  const page = await open('/', {
    init: () => {
      const real = window.setInterval;
      window.setInterval = (run, ms) => real(run, ms / 12);
    },
  });
  await page.waitForFunction(() => document.querySelector('.app').classList.contains('past'));
  await page.waitForFunction(() => !document.querySelector('.app').classList.contains('past'));
  ok('and then forward again', true);
});

test('power cut, branch and undo', async ({ open, ok }) => {
  const page = await open('/');
  await group(page, 'Compare under AI agent load').getByRole('button').nth(1).click();
  ok('shift switches to Lotaki', /One atomic engine/.test(await text(page, '#shift .surf')));
  const cut = page.locator('#write .cut button');
  await cut.nth(3).click();
  ok(
    'after the flush it is saved',
    /48,220/.test(await text(page, '#write .sts')) &&
      /No answer/.test(await text(page, '#write .sts')),
  );
  await cut.nth(1).click();
  ok(
    'before the flush nothing is',
    /48,219/.test(await text(page, '#write .sts')) &&
      /Nothing was half done/.test(await text(page, '#write [role=status]')),
  );

  await cut.nth(4).click();
  ok('after the answer you know it', /Told it saved/.test(await text(page, '#write .sts')));

  const branch = page.locator('#branch');
  await branch.getByRole('button', { name: 'Merge the branch' }).click();
  ok(
    'a clash asks you',
    (await branch.locator('.pk button').count()) === 2 && (await focused(page, '.pk')),
  );
  await branch.getByRole('button', { name: 'Take $510.00' }).click();
  await settle(page, 60);
  ok(
    'your pick is merged',
    /\$510/.test(await text(page, '#branch [role=status]')) &&
      /\$510/.test(await text(page, '#branch tr:last-child td:nth-child(2)')),
  );
  ok(
    'focus moves on',
    /Start over/.test(await page.evaluate(() => document.activeElement.textContent)),
  );
  await branch.getByRole('button', { name: 'Start over' }).click();
  ok('it starts over', /stores three/.test(await text(page, '#branch [role=status]')));

  await page.getByRole('button', { name: 'Undo the run' }).click();
  ok(
    'undo keeps what a person did',
    /Four rows are back/.test(await text(page, '#undo [role=status]')) &&
      /Left alone/.test(await text(page, '#undo table')),
  );
});

test('endings, rules and budget', async ({ open, ok }) => {
  const page = await open('/');
  const endings = group(page, 'How the query ends').getByRole('button');
  for (let i = 0; i < 5; i++) {
    await endings.nth(i).click();
    ok(`ending ${i} answers`, (await text(page, '#query .res')).length > 0);
  }
  const tries = group(page, 'Things the agent tries').getByRole('button');
  for (let i = 0; i < 5; i++) {
    await tries.nth(i).click();
    ok(`try ${i} points at one rule`, (await page.locator('.rul .hit').count()) === 1);
  }
  await page.locator('#recall-budget').focus();
  await page.keyboard.press('End');
  ok(
    'a big budget keeps all',
    !/Left out/.test(await text(page, '.pcs')) && /2_000/.test(await text(page, '#recall pre')),
  );
  await page.keyboard.press('Home');
  ok('a small one keeps one', /240 of 250/.test(await text(page, '#recall output')));
  await group(page, 'Where it runs').getByRole('button').nth(1).click();
  ok(
    'a server is connected to',
    /connect/.test(await group(page, 'Opening the database in Rust').innerText()),
  );
});

test('a live list only gains a row', async ({ open, ok }) => {
  const page = await open('/');
  await group(page, 'How the query ends').getByRole('button').nth(3).click();
  await page.locator('#query .res').scrollIntoViewIfNeeded();
  const seen = new Set();
  for (let i = 0; i < 14; i++) {
    seen.add(await page.locator('#query .res li').count());
    await settle(page, 250);
  }
  ok('three or four', [...seen].sort().join() === '3,4', [...seen]);
});

test('saving tickets quickly', async ({ open, ok }) => {
  const page = await open('/');
  const save = page.getByRole('button', { name: 'Save a ticket' });
  const count = async () => +(await page.getByText(/"refund" finds/).innerText()).match(/\d+/)[0];
  const start = await count();
  for (let i = 0; i < 5; i++) await save.click();
  ok('five saves, five more', (await count()) === start + 5, await count());
  await settle(page, 6600);
  ok(
    'still there once indexed',
    (await count()) === start + 5 && !/Just saved/.test(await text(page, '.found')),
  );
  await save.click();
  ok('and one more', (await count()) === start + 6);
});

test('the error and the phases', async ({ open, ok }) => {
  const page = await open('/');
  const error = page.getByRole('group', { name: 'A query and its answer' });
  const lines = (await error.innerText()).split('\n');
  const [word, marks] = ['statsu ==', '^^^^^^'].map((s) =>
    lines.find((l) => l.includes(s)).indexOf(s),
  );
  ok('the marks sit under the word', word === marks, [word, marks]);
  await page.getByRole('button', { name: 'Take the suggestion' }).click();
  ok('the suggestion works', /1 row/.test(await error.innerText()));
});

test('Security', async ({ open, ok }) => {
  const page = await open('/security');
  const isolation = group(page, 'Isolation checks').getByRole('button');
  for (let i = 0; i < 4; i++) {
    await isolation.nth(i).click();
    ok(`isolation check ${i} responds`, (await text(page, '#isolation [role=status]')).length > 0);
  }
  const scopes = group(page, 'Who is asking').getByRole('button');
  for (let i = 0; i < 3; i++) {
    await scopes.nth(i).click();
    ok(`scope ${i} updates rows`, (await page.locator('#rules tbody tr').count()) >= 1);
  }
  await page.locator('#erasure .ft button').click();
  ok('erasure destroys key', /Receipt/.test(await text(page, '#erasure [role=status]')));
  await page.locator('#erasure .ft button').click();
  ok('erasure resets', /key/i.test(await text(page, '#erasure [role=status]')));
  const log = group(page, 'Audit filter').getByRole('button');
  await log.nth(1).click();
  ok('audit filter shows denied', /Denied|Blocked/i.test(await text(page, '#audit table')));
});

test('Extensions', async ({ open, ok }) => {
  const page = await open('/extensions');
  const tabs = group(page, 'Extension category').getByRole('button');
  await tabs.nth(1).click();
  ok('optional shows lotaki-auth', /lotaki-auth/.test(await text(page, '#catalog table')));
  await tabs.nth(2).click();
  ok('planned shows WASM runtime', /WASM runtime/.test(await text(page, '#catalog table')));
  const points = group(page, 'Extension points').getByRole('button');
  for (let i = 0; i < 5; i++) {
    await points.nth(i).click();
    ok(`point ${i} updates code`, (await text(page, '#surface pre')).length > 0);
  }
  const steps = group(page, 'Anomaly watch steps').getByRole('button');
  await steps.nth(3).click();
  ok('watch step 4 locks session', /temporary core limit/.test(await text(page, '#spotlight [role=status]')));
});

test('CRDT, Live, Auth, Permissions', async ({ open, ok }) => {
  const crdt = await open('/crdt');
  await group(crdt, 'Mergeable column kinds').getByRole('button').nth(5).click();
  ok('CRDT shows RichText', /RichText/.test(await text(crdt, '#types pre')));
  await group(crdt, 'Mixed column scenario').getByRole('button').nth(1).click();
  ok('CRDT mix switches scenario', /RichText/.test(await text(crdt, '#mix table')));
  await group(crdt, 'Offline scenarios').getByRole('button').nth(2).click();
  ok('CRDT offline verifies rules', /author/.test(await text(crdt, '#offline [role=status]')));

  const live = await open('/live');
  await group(live, 'Live stream events').getByRole('button').nth(4).click();
  ok('Live shows resume token', /Live::Caught/.test(await text(live, '#stream pre')));
  await group(live, 'Live update strategies').getByRole('button').nth(2).click();
  ok('Live explains fan-out', /fingerprint/.test(await text(live, '#strategies [role=status]')));
  await group(live, 'Live query SDK').getByRole('button').nth(2).click();
  ok('Live shows Python async for', /async for/.test(await text(live, '#clients pre')));

  const auth = await open('/auth');
  await group(auth, 'Sign-in methods').getByRole('button').nth(3).click();
  ok('Auth shows lotaki dev', /lotaki dev/.test(await text(auth, '#methods pre')));
  await group(auth, 'Org auth capabilities').getByRole('button').nth(1).click();
  ok('Auth explains impersonation', /passwords/.test(await text(auth, '#orgs [role=status]')));

  const perms = await open('/permissions');
  await group(perms, 'Access models').getByRole('button').nth(4).click();
  ok('Permissions shows quotas & four-eyes', /approved by 2/.test(await text(perms, '#models pre')));
  await group(perms, 'Permission diagnostics').getByRole('button').nth(2).click();
  ok('Permissions explains unknown', /unknown/.test(await text(perms, '#explain pre')));
  await group(perms, 'Advanced permission guard').getByRole('button').nth(1).click();
  ok('Permissions explains totals-only', /10 distinct/.test(await text(perms, '#masking pre')));

  const tenancy = await open('/multi-tenancy');
  await group(tenancy, 'Multi-tenancy architecture').getByRole('button').nth(0).click();
  ok('Tenancy compares shared tables', /Missed WHERE/.test(await text(tenancy, '#fit table')));
  await group(tenancy, 'Multi-tenancy mechanics').getByRole('button').nth(4).click();
  ok('Tenancy explains live moves', /Flip 1 owner/.test(await text(tenancy, '#mechanics pre')));
  await group(tenancy, 'Multi-tenancy use cases').getByRole('button').nth(1).click();
  ok(
    'Tenancy maps AI agent budgets',
    /tenant_budget_usd/.test(await text(tenancy, '#use-cases pre')),
  );
});

/* ---------- sub pages ---------- */

test('How it works', async ({ open, ok }) => {
  const page = await open('/how-it-works');
  const pick = (name, i) => group(page, name).getByRole('button').nth(i).click();
  await pick('Engine layers', 0);
  ok('layer 5 shows products', /lotaki-server/.test(await text(page, '#architecture pre')));
  await pick('Engine layers', 3);
  ok('layer 2 shows storage', /lotaki-store/.test(await text(page, '#architecture pre')));
  await pick('Alternatives', 1);
  ok('compares managed postgres', /Managed Postgres/.test(await text(page, '#compare table')));
  await pick('Alternatives', 3);
  ok('compares SurrealDB', /Multi-model Rust/.test(await text(page, '#compare table')));
  await pick('What they both do', 1);
  ok('an old form is refused', /Refused/.test(await text(page, '#clash .res')));
  const cut = group(page, 'What goes wrong').getByRole('button').nth(1);
  await pick('When you get an answer', 0);
  ok('disk survives a power cut', /Nothing lost/.test(await cut.innerText()));
  await pick('What goes wrong', 2);
  ok(
    'a dead disk loses what was only there',
    /backed up/.test(
      (await text(page, '.sd .cn:visible')) + (await page.locator('.cn').allInnerTexts()),
    ),
  );
  await pick('When you get an answer', 1);
  ok('soon can lose 50 ms', /50 ms/.test(await cut.innerText()));
  const count = await text(page, '#search [role=status]');
  await page.locator('#search').getByRole('button', { name: 'Save a ticket' }).click();
  ok('a saved ticket is found at once', (await text(page, '#search [role=status]')) !== count);
  for (let i = 0; i < 4; i++)
    await page.locator('#search').getByRole('button', { name: 'Save a ticket' }).click();
  ok('the fifth has a name of its own', /payment 2/.test(await text(page, '#search')));
  const index = page.getByRole('button', { name: 'Save the index' });
  await index.click();
  ok('then the index has it', (await index.isDisabled()) && (await focused(page, '#search .ft')));
  await page.locator('#row-version').focus();
  await page.keyboard.press('Home');
  ok('the past is a draft', /Draft/.test(await text(page, '#past table')));
  await page.keyboard.press('End');
  ok('the newest is on top', !/Draft/.test(await text(page, '#past table')));
  await page.keyboard.press('Home');
  await page.getByRole('button', { name: 'Make it private' }).click();
  ok('hiding a row hides its past', /Not found/.test(await text(page, '#past table')));
});

test('Queries', async ({ open, ok }) => {
  const page = await open('/queries');
  const step = page.locator('.qsteps input[type=checkbox]');
  const rows = page.locator('.qres li');
  const code = () => text(page, '.qcode pre');
  const languages = group(page, 'Language').getByRole('button');
  const live = page.getByRole('button', { name: 'Live', exact: true });
  ok('two steps leave four', (await rows.count()) === 4);
  await step.nth(0).uncheck();
  ok('fewer steps, more rows', (await rows.count()) === 5);
  await step.nth(1).uncheck();
  ok(
    'sorting by match needs a match',
    (await step.nth(3).isDisabled()) && (await rows.count()) === 8,
  );
  await step.nth(2).check();
  ok(
    'the customer comes along',
    /Northwind/.test(await text(page, '.qres')) && /\.with\(/.test(await code()),
  );
  await languages.nth(2).click();
  ok('Python', /db\.ticket/.test(await code()) && /\.with_\(/.test(await code()), await code());
  await languages.nth(3).click();
  ok('DQL', /^source ticket\n\| with customer\n\| limit 8/.test(await code()), await code());
  ok('no made up live syntax in DQL', await live.isDisabled());
  await languages.nth(4).click();
  ok('SQL', /^SELECT t\.\*, c\.name/.test(await code()) && /LIMIT 8;/.test(await code()), await code());
  ok('no made up live syntax in SQL', await live.isDisabled());
  await languages.nth(0).click();
  await step.nth(1).check();
  ok('best match first', /\.sort\(\|_\| score\(\)\.desc\(\)\)/.test(await code()), await code());
  await live.click();
  await settle(page, 2900);
  ok(
    'a live query gains a row',
    (await page.locator('.qres .nw').count()) === 1 && /live/.test(await code()),
  );
  await group(page, 'Pipeline use cases').getByRole('button').nth(1).click();
  ok('pipelines show time-series rollups', /timeBucket/.test(await text(page, '#pipelines pre')));
  await group(page, 'Function language').getByRole('button').nth(1).click();
  ok('functions show Python action', /@action/.test(await text(page, '#functions pre')));
  await group(page, 'Function type').getByRole('button').nth(1).click();
  ok('functions show Python procedure', /@procedure/.test(await text(page, '#functions pre')));
  await page.locator('#wrong .fxr button').click();
  ok('the suggestion fixes it', /4 rows/.test(await text(page, '#wrong pre')));
  await page.getByRole('link', { name: 'Build one' }).click();
  await settle(page, 900);
  ok('Build one goes to the steps', await focused(page, '#build'));
});

test('Agents', async ({ open, ok }) => {
  const page = await open('/agents');
  await page.locator('#memory-day').focus();
  await page.keyboard.press('Home');
  ok('two facts on day one', (await page.locator('#memory li').count()) === 2);
  await page.keyboard.press('End');
  ok('old beliefs are kept', (await page.locator('#memory .old').count()) === 2);
  const propose = page.locator('#propose .ft button');
  await propose.last().click();
  ok(
    'a changed proposal is shown again',
    /INV-2255/.test(await text(page, '#propose table')) &&
      /four/.test(await propose.first().innerText()),
  );
  await propose.first().click();
  ok('then approved', /Refunded/.test(await text(page, '#propose table')));
  await propose.first().click();
  await propose.last().click();
  await propose.last().click();
  ok('or sent back', /Sent back/.test(await text(page, '#propose [role=status]')));

  const may = page.locator('label.sw input');
  for (const box of await may.all()) await box.uncheck();
  ok('an agent that may do nothing', /Nothing\. It can connect/.test(await text(page, '.tools')));
  await may.first().check();
  ok('and one that may', !/Nothing\./.test(await text(page, '.tools')));
});

test('Agents, killed at once', async ({ open, ok }) => {
  // no step gets done, however long a busy computer takes to press the button
  const page = await open('/agents', {
    init: () => {
      const { setInterval } = window;
      window.setInterval = (run, ms, ...more) =>
        ms === 1300 ? undefined : setInterval(run, ms, ...more);
    },
  });
  await page.locator('#running .ft button').evaluate((button) => button.click());
  await jump(page, '#running');
  await page.locator('#running .ft button').evaluate((button) => button.click());
  const says = await text(page, '#running [role=status]');
  ok('nothing was saved yet', /before it had saved anything/.test(says), says);
});

/** For a run that takes a step when the test says so, however busy the computer is. */
const byHand = () => {
  const { setInterval, clearInterval } = window;
  window.setInterval = (run, ms, ...more) => {
    if (ms !== 1300) return setInterval(run, ms, ...more);
    window.nextStep = run;
    return 'by hand';
  };
  window.clearInterval = (id) => {
    if (id === 'by hand') window.nextStep = undefined;
    else clearInterval(id);
  };
};

test('Agents, killed halfway', async ({ open, ok }) => {
  const page = await open('/agents', { init: byHand });
  const press = page.locator('#running .ft button');
  const says = () => text(page, '#running [role=status]');
  const saved = page.locator('#running li em.k');
  const small = page.locator('#running li small');
  const going = () => page.evaluate(() => !!window.nextStep);
  const step = async () => {
    const before = await saved.count();
    await page.waitForFunction(() => window.nextStep);
    await page.evaluate(() => window.nextStep());
    await saved.nth(before).waitFor();
  };

  await jump(page, '#running');
  await step();
  await step();
  await press.click();
  ok('the steps are still there', /first 2 steps are rows/.test(await says()), await says());
  ok('and nothing moves', (await saved.count()) === 2 && !(await going()));
  await press.click();
  await step();
  ok('another process has it', /another process/.test(await small.innerText()));
  await press.click();
  await press.click();
  await step();
  ok('every process is noted', (await small.count()) === 2);
  await step();
  ok('it carries on until a person is needed', /waiting for Mika/.test(await says()), await says());
  ok('and stops there', (await saved.count()) === 5 && !(await going()), await saved.count());
});

test('The roadmap', async ({ open, ok }) => {
  const page = await open('/plan');
  const options = page.locator('#yours button');
  const included = page.locator('.yp li.in');
  ok('four releases', (await page.locator('.yp li').count()) === 4);
  await options.nth(0).click();
  ok('SaaS app ships in v1.0', (await included.count()) === 1 && /v1\.0/.test(await text(page, '.yh')));
  await options.filter({ hasText: 'HA cluster' }).click();
  ok('HA cluster ships in v1.1', (await included.count()) === 2 && /v1\.1/.test(await text(page, '.yh')));
  await options.filter({ hasText: 'SQL tooling' }).click();
  ok('SQL ships in v1.2', (await included.count()) === 3 && /v1\.2/.test(await text(page, '.yh')));
  await options.filter({ hasText: 'Global multi-node' }).click();
  ok('global scale ships in v2.0', (await included.count()) === 4 && /v2\.0/.test(await text(page, '.yh')));
  await page.locator('#v12').getByRole('button', { name: 'Enterprise & Platform' }).click();
  ok('v1.2 tab switches to enterprise', /SAML/.test(await text(page, '#v12 table')));
});

test('the same link twice', async ({ open, ok }) => {
  for (const reducedMotion of ['reduce', 'no-preference']) {
    const page = await open('/plan', { reducedMotion });
    const item = page.locator('.idx a[href="#v20"]');
    await item.click();
    await settle(page, 1200);
    const there = await page.evaluate(() => scrollY);
    await page.mouse.wheel(0, -900);
    await settle(page, 300);
    ok('scrolled away', (await page.evaluate(() => scrollY)) < there - 500);
    await item.click();
    await settle(page, 1200);
    ok(
      `goes there again, ${reducedMotion}`,
      Math.abs((await page.evaluate(() => scrollY)) - there) < 8,
      [there, await page.evaluate(() => scrollY)],
    );
  }
});

test('the focus after a new page', async ({ open, ok }) => {
  const page = await open('/');
  const link = page.locator('footer').getByRole('link', { name: 'Roadmap' }).first();
  await link.focus();
  await page.keyboard.press('Enter');
  await page.waitForURL('**/plan');
  await settle(page, 500);
  ok('is at the top of it', await page.evaluate(() => document.activeElement.id === 'main'));
  await page.locator('.fin a[href="/#stack"]').or(page.locator('a[href="/#stack"]')).first().click();
  await page.waitForURL('**/#stack');
  await settle(page, 700);
  ok('or at the part you asked for', await focused(page, '#stack'));
});

/** The first control that should get the focus when you come back to this place, and the one before it. */
const markView = (page) =>
  page.evaluate(() => {
    const bar = document.querySelector('.bar').getBoundingClientRect().bottom;
    const all = [
      ...document.querySelectorAll(
        '.site :is(a[href], button, input, select, summary, [tabindex="0"])',
      ),
    ].filter(
      (e) => !e.disabled && e.tabIndex >= 0 && e.checkVisibility({ visibilityProperty: true }),
    );
    const at = all.findIndex(
      (e) => !e.closest('.bar, .sd') && e.getBoundingClientRect().top >= bar,
    );
    window.expected = [all[at], all[at - 1]];
  });

for (const [width, height] of [
  [1440, 900],
  [390, 800],
])
  test(`Back, then Tab, at ${width}`, async ({ open, ok }) => {
    await Promise.all(
      [
        '/',
        '/how-it-works',
        '/queries',
        '/extensions',
        '/crdt',
        '/live',
        '/auth',
        '/permissions',
        '/agents',
        '/security',
        '/plan',
      ].map(async (path) => {
        const page = await open(path, { width, height, reducedMotion: 'reduce' });
        const other = path === '/plan' ? '/queries' : '/plan';
        const end = await page.evaluate(() => document.body.scrollHeight - innerHeight);
        const places = [0, 0.13, 0.29, 0.41, 0.53, 0.67, 0.79, 0.9, 1].map((n) =>
          Math.round(end * n),
        );
        // three that used to jump, in the gaps between chapters
        if (width === 1440) places.push({ '/agents': 4818, '/plan': 2697, '/': 3980 }[path] ?? 700);
        for (const [i, place] of places.entries()) {
          await page.evaluate((y) => scrollTo(0, y), place);
          await settle(page, 120);
          const at = await page.evaluate(() => scrollY);
          await page.evaluate(
            (to) => document.querySelector(`footer a[href="${to}"]`).click(),
            other,
          );
          await page.waitForURL(`**${other}`);
          await page.waitForFunction(() => document.activeElement.id === 'main');
          await page.goBack();
          await page.waitForURL(`**${path}`);
          await settle(page, 250);
          const back = await page.evaluate(() => scrollY);
          await markView(page);
          const shift = i % 3 === 2;
          await page.keyboard.press(shift ? 'Shift+Tab' : 'Tab');
          await settle(page, 60);
          const [right, seen] = await page.evaluate((n) => {
            const e = document.activeElement;
            return [e === window.expected[n], e.outerHTML.slice(0, 90)];
          }, Number(shift));
          ok(`${path} at ${at}`, Math.abs(back - at) < 8 && right, [at, back, shift, seen]);
        }
      }),
    );
  });

test('Back within a page, then Tab', async ({ open, ok }) => {
  const page = await open('/plan', { reducedMotion: 'reduce' });
  await page.evaluate(() => scrollTo(0, 992));
  await settle(page, 200);
  await page.evaluate(() => document.querySelector('.sd a[href="#v20"]').click());
  await settle(page, 400);
  ok('a side item takes the focus', await focused(page, '#v20'));
  await page.keyboard.press('Tab');
  ok(
    'and Tab goes into it',
    await page.evaluate(() => !!document.activeElement.closest('#v20')),
  );
  await page.goBack();
  await settle(page, 400);
  ok('Back lets go of the focus', await unfocused(page));
  const at = await page.evaluate(() => scrollY);
  await markView(page);
  await page.keyboard.press('Tab');
  await settle(page, 100);
  ok(
    'Tab starts where Back took you',
    Math.abs(at - 992) < 8 &&
      (await page.evaluate(() => document.activeElement === window.expected[0])),
    [at, await page.evaluate(() => scrollY)],
  );
  await page.goForward();
  await settle(page, 400);
  await page.locator('#v20 h2').click();
  await page.keyboard.press('Tab');
  ok(
    'a click comes first',
    await page.evaluate(() => !!document.activeElement.closest('#v20')),
  );
});

test('a click after Back', async ({ open, ok }) => {
  const page = await open('/agents', { reducedMotion: 'reduce' });
  await clickInBar(page, '.bar .x[href="/plan"]');
  await page.waitForURL('**/plan');
  await settle(page, 400);
  await page.goBack();
  await page.waitForURL('**/agents');
  await settle(page, 400);
  await page.evaluate(() => scrollTo(0, document.body.scrollHeight));
  await settle(page, 200);
  await page.locator('footer p').last().click();
  await page.keyboard.press('Shift+Tab');
  ok(
    'Tab starts from the click',
    await page.evaluate(() => {
      const links = [...document.querySelectorAll('.site a[href]')];
      const words = [...document.querySelectorAll('footer p')].at(-1);
      const before = links.filter(
        (a) => a.compareDocumentPosition(words) & Node.DOCUMENT_POSITION_FOLLOWING,
      );
      return document.activeElement === before.at(-1);
    }),
    await page.evaluate(() => document.activeElement.outerHTML.slice(0, 90)),
  );
});

test('a new page after Back', async ({ open, ok }) => {
  const page = await open('/agents');
  await clickInBar(page, '.bar .x[href="/plan"]');
  await page.waitForURL('**/plan');
  await settle(page, 400);
  await page.goBack();
  await page.waitForURL('**/agents');
  await settle(page, 400);
  ok('nothing has the focus after Back', await unfocused(page));
  await clickInBar(page, '.bar .dd summary');
  await page.locator('.bar .dd a[href="/queries"]').click();
  await page.waitForURL('**/queries');
  await settle(page, 500);
  ok('a new page still gets it', await focused(page, '#main'));
  await page.evaluate(() => scrollTo(0, 900));
  await page.evaluate(() =>
    document
      .querySelector('.bar .x[href="/agents"]')
      .dispatchEvent(
        new MouseEvent('click', { bubbles: true, cancelable: true, shiftKey: true, metaKey: true }),
      ),
  );
  await settle(page, 200);
  ok('opening it in a new tab leaves this one alone', (await page.evaluate(() => scrollY)) === 900);
});

test('a link to the page you are on', async ({ open, ok }) => {
  const atTop = (page) =>
    page.evaluate(() => scrollY === 0 && document.activeElement.id === 'main');
  for (const [path, link] of [
    ['/plan', 'footer a[href="/plan"]'],
    ['/plan#v12', 'footer a[href="/plan"]'],
    ['/', 'footer a.logo'],
    ['/', '.bar a.logo'],
    ['/agents', '.bar a.x[href="/agents"]'],
  ]) {
    const page = await open(path);
    await page.evaluate(() => scrollTo(0, 1500));
    await settle(page, 200);
    await page.locator(link).first().click();
    await settle(page, 700);
    ok(`${link} on ${path} goes to the top`, await atTop(page), await page.evaluate(() => scrollY));
  }
  const phone = await open('/plan', { width: 390, height: 800 });
  await phone.locator('.mn summary').click();
  await phone.locator('.mn a[href="/plan"]').click();
  await settle(phone, 400);
  ok('and from the menu on a phone', await atTop(phone));
});

test('leaving while it scrolls', async ({ open, ok }) => {
  const page = await open('/how-it-works');
  const slow = await page.context().newCDPSession(page);
  await slow.send('Emulation.setCPUThrottlingRate', { rate: 4 });
  // a page error fails the test by itself
  for (const to of ['/plan', '/agents', '/queries', '/how-it-works', '/plan', '/agents']) {
    await page.evaluate(() => scrollTo(0, 2500));
    await settle(page, 150);
    await page.evaluate((path) => document.querySelector(`footer a[href="${path}"]`).click(), to);
    await page.waitForURL(`**${to}`);
    await settle(page, 250);
  }
  ok('gets there', page.url().endsWith('/agents'));
});

test('the run on the agents page', async ({ open, ok }) => {
  const saved = (page) => page.locator('#running .k').count();
  const show = (page) => page.locator('#running .ft').scrollIntoViewIfNeeded();
  const still = await open('/agents', { reducedMotion: 'reduce' });
  await show(still);
  await settle(still, 1800);
  ok('waits when motion is off', (await saved(still)) === 0, await saved(still));
  // it's stopped as soon as the first step is there, before the next one can be
  const stopped = still.evaluate(
    () =>
      new Promise((done) => {
        const chapter = document.querySelector('#running');
        new MutationObserver((_, watch) => {
          if (!chapter.querySelector('.k')) return;
          watch.disconnect();
          chapter.querySelector('.ft button').click();
          done();
        }).observe(chapter, { subtree: true, childList: true, attributes: true });
      }),
  );
  await still.getByRole('button', { name: 'Run it', exact: true }).click();
  await stopped;
  ok('and runs when you ask', (await saved(still)) === 1, await saved(still));
  const kept = await still.locator('#running .ft p').innerText();
  ok('what it saved is still there', kept.includes('The first step is a row'), kept);

  const page = await open('/agents');
  await show(page);
  await settle(page, 1700);
  const live = () => page.locator('#running .ft p').getAttribute('aria-live');
  ok('starts by itself, quietly', (await saved(page)) > 0 && (await live()) === 'off');
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await settle(page, 200);
  const before = await saved(page);
  await settle(page, 1700);
  ok('stops when the setting changes', (await saved(page)) === before);
  const press = page.locator('#running .ft button');
  await press.click();
  ok('is announced once you take over', (await live()) === 'polite');
});

test('facts from the plan', async ({ open, ok }) => {
  const plan = await open('/plan');
  const words = (await plan.locator('#v20').innerText()).replace(/\s+/g, ' ');
  ok('v2.0 includes WASM plugins', /WebAssembly/.test(words), words.slice(0, 200));
  const how = await open('/how-it-works');
  await how
    .locator('#clash')
    .getByRole('button', { name: /view count/ })
    .click();
  const log = await text(how, '#clash ol');
  ok('two writes, two positions', /48,220/.test(log) && /48,221/.test(log), log);
});

test('the system setting while the page is open', async ({ open, ok }) => {
  const page = await open('/');
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await settle(page, 300);
  ok('stops the motion', await page.locator('.site.off').count());
});

test('pictures are let go', async ({ open, ok }) => {
  const page = await open('/');
  for (const to of ['/plan', '/agents', '/', '/plan', '/agents', '/']) {
    await page.evaluate((path) => document.querySelector(`footer a[href="${path}"]`).click(), to);
    await settle(page, 700);
  }
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('HeapProfiler.collectGarbage');
  const { result } = await cdp.send('Runtime.evaluate', {
    expression: 'HTMLCanvasElement.prototype',
  });
  const { objects } = await cdp.send('Runtime.queryObjects', {
    prototypeObjectId: result.objectId,
  });
  const { result: counts } = await cdp.send('Runtime.callFunctionOn', {
    objectId: objects.objectId,
    functionDeclaration:
      'function () { return [this.length, this.filter((c) => c.isConnected).length] }',
    returnByValue: true,
  });
  const [kept, shown] = counts.value;
  // the next page's pictures and the ones used for drawing are allowed, whole pages of them aren't
  ok('not many more than are on the page', kept <= shown * 2 + 4, counts.value);
});

/* ---------- the paper ---------- */

for (const width of [360, 1000, 1440, 2560])
  test(`the reliefs follow the page at ${width}`, async ({ open, ok }) => {
    // with motion off, a relief only changes when its data does
    const page = await open('/', { width, height: 1000, reducedMotion: 'reduce' });
    const see = async (id) => {
      await page.evaluate((id) => {
        const box = document.querySelector(id ? `#${id}` : '.hill').getBoundingClientRect();
        scrollTo({ top: scrollY + box.top - 90, behavior: 'instant' });
      }, id);
      await settle(page, 350);
      return pixels(page, id ? `#${id} .mc canvas, .story:has(#${id}) .sd canvas` : '.hill canvas');
    };
    const changes = async (what, id, act, least = 1.5) => {
      const before = await see(id);
      await act();
      const d = difference(before, await see(id));
      ok(what, d > least, d);
      return before;
    };
    const click = (selector, i = 0) => page.locator(selector).nth(i).click();
    const now = await changes(
      'going back lifts the sheets',
      '',
      async () => {
        await page.locator('#log-position').focus();
        await page.keyboard.press('Home');
      },
      10,
    );
    await page.keyboard.press('End');
    ok('coming back puts them back', difference(now, await see('')) < 0.5);
    await changes('your change adds a sheet', '', () => click('.ins .sg button', 0));
    await changes('a flushed write lands', 'write', () => click('.cut button', 3));
    await changes('a merge moves the branch over', 'branch', async () => {
      await click('#branch .ft button');
      await click('.pk button');
    });
    await changes('undo turns the run to outlines', 'undo', () => click('#undo .ft button'));
    await changes('.first() slides out one', 'query', () => click('#query .sg button', 1));
    await changes('an allowed write lands', 'agents', () => click('#agents .try button', 1), 0.6);
    await changes('a bigger budget fits more', 'recall', async () => {
      await page.locator('#recall-budget').focus();
      await page.keyboard.press('End');
    });
    const cut = await page.evaluate(
      () =>
        [...document.querySelectorAll('.mc canvas, .sd canvas')].filter((c) => {
          if (!c.offsetWidth) return false;
          const { width: w, height: h } = c;
          return [
            [0, 0, w, 1],
            [0, h - 1, w, 1],
            [0, 0, 1, h],
            [w - 1, 0, 1, h],
          ].some((side) =>
            c
              .getContext('2d')
              .getImageData(...side)
              .data.some((v, i) => i % 4 === 3 && v > 8),
          );
        }).length,
    );
    ok('none is cut off', cut === 0, cut);
  });

test('pausing', async ({ open, ok }) => {
  const page = await open('/how-it-works');
  await settle(page, 1500);
  const canvas = 'main canvas';
  const moves = async () => {
    const before = await pixels(page, canvas);
    await settle(page, 700);
    return difference(before, await pixels(page, canvas)) > 0;
  };
  ok('moves at first', await moves());
  await page.getByRole('button', { name: 'Pause motion' }).first().click();
  ok('stops', !(await moves()));
  await page.locator('.bar .x', { hasText: 'Agents' }).click();
  await page.waitForURL('**/agents');
  await settle(page, 1200);
  ok('stays paused on the next page', !(await moves()));
  await page.getByRole('button', { name: 'Play motion' }).first().click();
  ok('starts again', await moves());
});

test('a pause keeps new rows visible', async ({ open, ok }) => {
  const page = await open('/');
  await page.getByRole('button', { name: 'Pause motion' }).first().click();
  await page.getByRole('button', { name: 'Save a ticket' }).click();
  ok(
    'it shows',
    (await page.locator('.found .nw').evaluate((e) => getComputedStyle(e).opacity)) === '1',
  );
});

test('less motion', async ({ open, ok }) => {
  const page = await open('/', { reducedMotion: 'reduce' });
  ok('no pause button', !(await page.locator('.mo').first().isVisible()));
  const [a, desk] = [
    await pixels(page, '.hill canvas'),
    await text(page, 'label[for=log-position]'),
  ];
  await settle(page, 4000);
  ok('stands still', difference(a, await pixels(page, '.hill canvas')) === 0 && a.some(Boolean));
  ok('the desk waits for you', (await text(page, 'label[for=log-position]')) === desk);
  await page.locator('.idx a').nth(3).click();
  await settle(page, 150);
  ok('a side item jumps there', Math.abs((await topOf(page, '#query')) - 88) < 900);
});

test('without WebGL', async ({ open, ok }) => {
  const page = await open('/', { webgl: false });
  const before = await pixels(page, '.hill canvas');
  ok('the paper is painted flat', before.filter((v, i) => i % 4 === 3 && v > 200).length > 2000);
  await page.locator('#log-position').focus();
  await page.keyboard.press('Home');
  await settle(page, 1500);
  ok('and follows the log', difference(before, await pixels(page, '.hill canvas')) > 10);
});

test('without JavaScript', async ({ open, ok }) => {
  for (const path of PAGES) {
    const page = await open(path, { javaScriptEnabled: false });
    const words = await page.locator('main').innerText();
    ok(`${path} can still be read`, words.length > 150, words.length);
  }
});

test('without WebGL, sheets that are only outlined or gone', async ({ open, ok }) => {
  const page = await open('/agents', { webgl: false, reducedMotion: 'reduce' });
  await jump(page, '#propose');
  await settle(page, 400);
  const waiting = await pixels(page, '.sd canvas');
  await page.locator('#propose .ft button').last().click();
  await page.locator('#propose .ft button').last().click();
  await settle(page, 400);
  const gone = await pixels(page, '.sd canvas');
  ok('the proposal is gone', difference(waiting, gone) > 1);
  await jump(page, '#running');
  await settle(page, 400);
  ok('steps still to come have an outline', difference(gone, await pixels(page, '.sd canvas')) > 1);
});

/** Browsers that can only do part of what the relief needs. Each of them still has to show it. */
const HALF_BROKEN = {
  'no float textures': () => {
    WebGL2RenderingContext.prototype.getExtension = () => null;
  },
  'only half float textures': () => {
    const real = WebGL2RenderingContext.prototype.getExtension;
    WebGL2RenderingContext.prototype.getExtension = function (name) {
      return /half_float/.test(name) ? real.call(this, 'EXT_color_buffer_float') : null;
    };
  },
  'a shader that fails': () => {
    WebGL2RenderingContext.prototype.getProgramParameter = () => false;
  },
  'nowhere to draw the hill': () => {
    WebGL2RenderingContext.prototype.checkFramebufferStatus = () => 0;
  },
};
for (const [name, init] of Object.entries(HALF_BROKEN))
  test(`half of WebGL: ${name}`, async ({ open, ok }) => {
    const page = await open('/', { init });
    const saw = await pixels(page, '.hill canvas');
    ok('the paper is there', saw.filter((v, i) => i % 4 === 3 && v > 200).length > 2000);
  });

test('WebGL that goes away', async ({ open, ok }) => {
  const page = await open('/', {
    init: () => {
      const real = HTMLCanvasElement.prototype.getContext;
      HTMLCanvasElement.prototype.getContext = function (...asked) {
        const made = real.apply(this, asked);
        if (asked[0] === 'webgl2') window.gpu = made;
        return made;
      };
    },
  });
  await page.evaluate(() => window.gpu.getExtension('WEBGL_lose_context').loseContext());
  // what was drawn before would stay on the canvas
  await page
    .locator('.hill canvas')
    .evaluate((c) => c.getContext('2d').clearRect(0, 0, c.width, c.height));
  await settle(page, 600);
  const saw = await pixels(page, '.hill canvas');
  ok('the paper is drawn without it', saw.filter((v, i) => i % 4 === 3 && v > 200).length > 2000);
});

test('a slow computer', async ({ open, ok }) => {
  const page = await open('/', {
    init: () => {
      window.requestAnimationFrame = (run) => setTimeout(() => run(performance.now()), 80);
      // it can be smaller before a busy computer gets to look, so this keeps every size
      window.widths = [];
      new MutationObserver(() => {
        const { width } = document.querySelector('.hill canvas') ?? {};
        if (width && width !== window.widths.at(-1)) window.widths.push(width);
      }).observe(document, { subtree: true, childList: true, attributeFilter: ['width'] });
    },
  });
  await page.waitForFunction(() => window.widths.some((w, i) => w < window.widths[i - 1]));
  const widths = await page.evaluate(() => window.widths);
  ok('gets a picture that is less work', widths.at(-1) < Math.max(...widths), widths);
});

test('a computer that was asleep', async ({ open, ok }) => {
  const page = await open('/', {
    init: () => {
      window.requestAnimationFrame = (run) => setTimeout(() => run(performance.now()), 450);
    },
  });
  const before = await pixels(page, '.hill canvas');
  await settle(page, 1400);
  ok('nothing jumps', difference(before, await pixels(page, '.hill canvas')) === 0);
});

test('a finger on a picture', async ({ open, ok }) => {
  const page = await open('/agents', { hasTouch: true });
  const picture = page.locator('canvas[data-sheets]').first();
  await picture.dispatchEvent('pointerleave', { pointerType: 'touch' });
  await picture.dispatchEvent('pointerout', { pointerType: 'touch' });
  // the paper lets a finger through to what's under it, so this is about the place
  await picture.tap({ force: true });
  await settle(page, 400);
  ok('the picture is still there', (await pixels(page, 'canvas[data-sheets]')).some(Boolean));
});

test('the system setting for motion, there and back', async ({ open, ok }) => {
  const page = await open('/');
  const moves = async () => {
    const before = await pixels(page, '.hill canvas');
    await settle(page, 900);
    return difference(before, await pixels(page, '.hill canvas')) > 0;
  };
  ok('the paper moves', await moves());
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await settle(page, 500);
  ok('it stands still', !(await moves()));
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await settle(page, 500);
  ok('and moves again', await moves());
});

test('a window that changes size', async ({ open, ok }) => {
  const page = await open('/', { reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 1100, height: 800 });
  await settle(page, 400);
  const saw = await pixels(page, '.hill canvas');
  ok('the paper is drawn again', saw.some(Boolean));
});

test('the focus in odd cases', async ({ open, ok }) => {
  const page = await open('/');
  await page.evaluate(() => window.next.router.push('/queries#not-there'));
  await page.waitForURL('**/queries#not-there');
  await settle(page, 600);
  ok('a part that is not there', await focused(page, '#main'));

  await page.goBack();
  await page.waitForURL((u) => u.pathname === '/');
  await settle(page, 600);
  await page.evaluate(() => {
    scrollTo(0, document.documentElement.scrollHeight);
    document.querySelectorAll('footer a, footer button').forEach((e) => e.remove());
    document.querySelectorAll('main :is(a, button, input, pre)').forEach((e) => (e.tabIndex = -1));
  });
  await page.keyboard.press('Tab');
  ok(
    'nothing further down to go to',
    !(await page.evaluate(() => document.activeElement.closest('main'))),
  );

  const phone = await open('/', { width: 390 });
  await phone.locator('.mn summary').focus();
  await phone.keyboard.press('Escape');
  ok('Escape with the menu closed', await focused(phone, '.mn summary'));
});

await finish();
