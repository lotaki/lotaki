// What stands there while a page is on its way: grey shapes in the boxes of the page itself, and one light.
import assert from 'node:assert/strict';
import { layoutProblems, studios } from '../lib.mjs';
import { go, screens, settle } from './help.mjs';

const screen = screens();
const { look } = studios('standard');

/** Holds back the files the page asks for from now on, until you let them go. The ones in `known` may pass. */
async function hold(page, known = new Set()) {
  const held = [];
  let isOpen = false;
  await page.route('**/*.js', (route) => {
    if (isOpen || known.has(new URL(route.request().url()).pathname)) return route.fallback();
    held.push(route);
  });
  return async () => {
    isOpen = true;
    await Promise.all(held.map((route) => route.fallback()));
    await page.locator('.wait').first().waitFor({ state: 'detached' });
    await settle(page, 100);
  };
}
/** Opens an address anew and stops where Studio doesn't know yet who you are. */
async function opening(page, address) {
  const at = new URL(address, page.url()).href;
  const html = await (await page.request.get(at)).text();
  const letGo = await hold(page, new Set([...html.matchAll(/"(\/[^"]+\.js)"/g)].map((m) => m[1])));
  await page.goto('about:blank');
  await page.goto(at, { waitUntil: 'commit' });
  await page.locator('.opn .wait').waitFor({ state: 'attached' });
  return letGo;
}
/** Goes to another page of the menu, whose file is held back. */
async function toHeld(page, id, rest = '', scope = 'Acme') {
  const letGo = await hold(page);
  await page.evaluate((to) => window.next.router.push(to), `/${id}/#${scope}${rest}`);
  await page.locator('.wait').first().waitFor({ state: 'attached' });
  return letGo;
}

/** Where the boxes of a page are, in whole pixels, for the ones that are there. */
const boxes = (page, names) =>
  page.evaluate(
    (names) =>
      Object.fromEntries(
        names.map((name) => {
          const r = document.querySelector(`.vw ${name}`)?.getBoundingClientRect();
          return [name, r && [r.x, r.y, r.width].map(Math.round).join(' ')];
        }),
      ),
    names,
  );
const EDITOR = ['.edh', '.edc', '.edb > .tls', '.edm', '.sts'];
const SPLIT = ['.hd1', '.spl', '.spt > .bx', '.spl > .win'];

screen('nothing jumps when a page is there', async ({ open, ok }) => {
  for (const [id, rest, names] of [
    ['tables', '', EDITOR],
    ['queries', '', EDITOR],
    ['functions', '', EDITOR],
    ['schema', '', EDITOR],
    ['agents', '/triage', EDITOR],
    ['agents', '', ['.hd1']],
    ['people', '', SPLIT],
    ['plugins', '', SPLIT],
    ['jobs', '', SPLIT],
    ['branches', '', SPLIT],
    ['signing-in/accounts', '', SPLIT],
    ['signing-in/invitations', '', SPLIT],
    ['signing-in/connections', '', SPLIT],
    ['signing-in/sessions', '', ['.hd1', '.win']],
    ['approvals', '', SPLIT],
    ['runs', '', SPLIT],
    ['settings', '', ['.hd1', '.sdk > .tls']],
    ['backups', '', ['.hd1', '.win']],
  ]) {
    const page = await open('keys');
    const letGo = await toHeld(page, id, rest);
    const [before, title] = [await boxes(page, names), await page.locator('.wait h1').textContent()];
    ok(`${id} says its name`, title.toLowerCase().startsWith(`${id.split('/').pop()}.`), title);
    ok(`${id}${rest} fits while it loads`, !(await layoutProblems(page)).length, await layoutProblems(page));
    await letGo();
    const after = await boxes(page, names);
    ok(`${id}${rest} stays where it was`, names.every((n) => before[n] && before[n] === after[n]), { before, after });
  }
});

screen('nor in a small window, where the words under the name take a line or two', async ({ open, ok }) => {
  for (const [width, height] of [[390, 844], [760, 1024], [981, 800]]) {
    for (const [id, under, scope] of [
      ['tables', '.tls'],
      ['queries', '.tls'],
      ['functions', '.tls'],
      ['schema', '.tls'],
      ['agents', ''],
      ['people', '.spt > .bx'],
      ['plugins', '.spt > .bx'],
      ['approvals', '.spt > .bx'],
      ['runs', '.spt > .bx'],
      ['settings', '.sdk > .tls'],
      ['backups', '.win'],
      ['keys', '.win'],
      ['branches', '.spt > .bx'],
      ['jobs', '.spt > .bx'],
      ['jobs', '.spt > .bx', 'Acme@new-pricing'],
      ['signing-in/accounts', '.spt > .bx'],
      ['signing-in/invitations', '.spt > .bx'],
      ['signing-in/connections', '.spt > .bx'],
      ['signing-in/sessions', '.win'],
      ['signing-in/ways', ''],
      ['signing-in/attempts', '.win'],
      ['signing-in/helping', '.win'],
    ]) {
      const page = await open(id === 'jobs' ? 'keys' : 'jobs', { width, height, ...(scope && { scope }) });
      const letGo = await toHeld(page, id, '', scope);
      const where = async () => {
        const heading = await page.locator('.vw h1').evaluate((e) => {
          const { x, y, height } = e.getBoundingClientRect();
          return [x, y, height].map(Math.round).join(' ');
        });
        // an editor with enough room has its name in its own line, and this one is for a screen reader
        const isSeen = width < 761 || under !== '.tls';
        return JSON.stringify([isSeen && heading, under && (await boxes(page, [under]))]);
      };
      const before = await where();
      const lead = await page.locator('.wait h1 > span').textContent();
      await letGo();
      ok(`${id} at ${width}`, before === (await where()), [before, await where()]);
      const words = await page.locator('.vw h1 > span').textContent();
      // in a branch Jobs says something else
      ok(`${id} has its words`, !!words.trim() && (!lead.trim() || lead === words || !!scope), [lead, words]);
    }
  }
});

screen('the list of an editor is as wide as you made it, or folded', async ({ open, ok }) => {
  const page = await open('keys', {
    init: () => localStorage.setItem('lotaki-studio-list-width', '310'),
  });
  let letGo = await toHeld(page, 'tables');
  ok('as wide', (await page.locator('.wait .edc').boundingBox()).width === 311);
  await letGo();
  await page.evaluate(() => localStorage.setItem('lotaki-studio-list-folded', 'yes'));
  await go(page, 'keys');
  letGo = await toHeld(page, 'queries');
  ok('folded', !(await page.locator('.wait .tls').isVisible()));
  await letGo();
});

/** What the shapes are doing: how they move, and when they started. */
const moves = (page) =>
  page.evaluate(() =>
    [...document.querySelectorAll('.wait .shb')]
      .filter((e) => e.checkVisibility())
      .map((e) => ({
        runs: getComputedStyle(e).animationName,
        since: e.getAnimations().find((a) => a.animationName === 'glint')?.startTime,
        fixed: getComputedStyle(e).backgroundAttachment,
      })),
  );
const all = (shapes, test) => shapes.length > 9 && shapes.every(test);

screen('one light goes over all of them', async ({ open, ok }) => {
  const page = await open('keys');
  const letGo = await toHeld(page, 'people');
  const shapes = await moves(page);
  ok('in step, and measured from the window', all(shapes, (s) => s.since === 0 && s.fixed === 'fixed'), shapes[0]);
  ok('they come up a moment later', all(shapes, (s) => s.runs === 'glint, tip'), shapes[0]);
  ok('a screen reader hears it', /^Loading/.test(await page.locator('.wait').textContent()));
  await letGo();
  ok('and then they are gone', !(await page.locator('.shb').count()));
});

screen('without motion they keep still', async ({ open, ok }) => {
  const page = await open('keys', { reducedMotion: 'reduce' });
  const letGo = await toHeld(page, 'people');
  const shapes = await moves(page);
  ok('nothing moves', all(shapes, (s) => s.runs === 'none' && s.since === undefined), shapes[0]);
  await letGo();
});

screen('one that takes over from another is there at once', async ({ open, ok }) => {
  const page = await open('tables');
  await page.evaluate(() => {
    window.seen = [];
    new MutationObserver((all) => {
      for (const { addedNodes } of all)
        for (const e of addedNodes)
          if (e.querySelectorAll)
            for (const box of [e, ...e.querySelectorAll('.wait')])
              if (box.matches('.wait')) window.seen.push(box.className);
    }).observe(document.querySelector('.studio'), { subtree: true, childList: true });
  });
  // the file of the page isn't there yet, and then its answer isn't
  await go(page, 'schema');
  const seen = await page.evaluate(() => window.seen);
  ok('the second one', seen.length > 1 && !seen[0].includes('now') && seen[1].includes('now'), seen);
});

screen('Studio while it finds out who you are', async ({ open, ok }) => {
  const page = await open('keys');
  let letGo = await opening(page, '/agents/#Acme/triage');
  ok('the menu is as wide as it will be', (await page.locator('.rail').boundingBox()).width === 272);
  ok('its name is there', (await page.locator('.logo').textContent()) === 'Lotaki Studio');
  await page.locator('.opn.fills .edr').waitFor();
  ok('and it fits', !(await layoutProblems(page)).length, await layoutProblems(page));
  await letGo();
  ok('and then it is the builder', await page.locator('.edr .tab').first().isVisible());

  await page.evaluate(() => {
    localStorage.setItem('lotaki-studio-slim', 'slim');
    localStorage.setItem('lotaki-studio-motion', 'still');
  });
  letGo = await opening(page, '/tables/#Acme');
  const width = async () => (await page.locator('.rail').boundingBox()).width;
  const before = await width();
  ok('a folded menu is folded', before < 80, before);
  ok('and what you paused stays paused', all(await moves(page), (s) => s.runs === 'none'));
  await letGo();
  ok('and it stays that wide', (await width()) === before, [before, await width()]);

  // an app and its pages have an address of their own, and the one of the app is its first page
  for (const address of ['/signing-in/invitations/#Acme', '/signing-in/#Acme']) {
    letGo = await opening(page, address);
    const name = await page.locator('.opn h1').textContent();
    ok(`${address} says its name`, name.startsWith(address === '/signing-in/#Acme' ? 'Accounts.' : 'Invitations.'), name);
    await letGo();
    ok('and that is where you are', (await page.locator('.vw h1').textContent()).startsWith(name));
  }

  letGo = await opening(page, '/#Acme');
  ok('and without a page it is the first one', /Agents|Tables/.test(await page.locator('.opn h1').textContent()));
  await letGo();
});

screen('what you see before any of the code is there', async ({ open, ok }) => {
  const page = await open('keys');
  const firstOf = async (address, { reducedMotion = null, ...keeps } = {}) => {
    await page.emulateMedia({ reducedMotion });
    await page.evaluate((keeps) => {
      localStorage.clear();
      for (const [name, words] of Object.entries(keeps)) localStorage.setItem(`lotaki-studio-${name}`, words);
    }, keeps);
    // not even the files the page itself names
    const letGo = await hold(page);
    await page.goto('about:blank');
    await page.goto(new URL(address, home).href, { waitUntil: 'commit' });
    await page.locator('.stage .wait').waitFor({ state: 'attached' });
    await page.waitForFunction(() => document.querySelector('.studio ~ script'));
    return letGo;
  };
  const home = page.url();
  const looks = () =>
    page.evaluate(() => {
      const wide = (name) => Math.round(document.querySelector(name)?.getBoundingClientRect().width ?? -1);
      const shell = document.querySelector('.app-shell');
      return { menu: wide('.rail'), list: wide('.edb > .tls'), still: shell.classList.contains('still') };
    });
  /** Where everything in the menu is: its bar, the logo, the switcher, the search and each page. */
  const menu = () =>
    page.evaluate(() =>
      ['.rh', '.rh svg', '.scp :is(.shf, summary)', '.rn > .shi, .rn .fnd', '.rn nav .shi, .rn li a'].map((name) =>
        [...document.querySelectorAll(name)]
          // the logo is a button when the menu is folded, and a phone has no list of pages
          .filter((e) => e.checkVisibility() && !e.matches('.scp svg, svg.i') && e.getBoundingClientRect().width > 19)
          .map((e) => {
            const { x, y, width, height } = e.getBoundingClientRect();
            return [x, y, width, height].map(Math.round).join(' ');
          }),
      ),
    );
  for (const [what, keeps, expected] of [
    ['nothing chosen', {}, { menu: 272, list: 240, still: false }],
    ['a folded menu', { slim: 'slim' }, { menu: 65, list: 240, still: false }],
    ['a wide list', { 'list-width': '310' }, { menu: 272, list: 310, still: false }],
    ['a folded list', { 'list-folded': 'yes' }, { menu: 272, list: 0, still: false }],
    ['paused', { motion: 'still' }, { menu: 272, list: 240, still: true }],
    ['less motion', { reducedMotion: 'reduce' }, { menu: 272, list: 240, still: true }],
  ]) {
    const letGo = await firstOf('/tables/#Acme', keeps);
    const before = await looks();
    assert.deepEqual(before, expected, what);
    await letGo();
    ok(`${what}: the same when it's there`, JSON.stringify(await looks()) === JSON.stringify(before), [before, await looks()]);
  }
  for (const [width, slim] of [[1440, ''], [1440, 'slim'], [900, ''], [760, 'slim'], [390, '']]) {
    await page.setViewportSize({ width, height: 844 });
    const letGo = await firstOf('/people/#Acme', { slim });
    const before = await menu();
    await letGo();
    const after = await menu();
    // a phone has the switcher in its bar, and that only comes when it's known what's in it
    if (width < 761) after[2] = before[2];
    ok(`the menu at ${width} ${slim}`, JSON.stringify(before) === JSON.stringify(after), [before, after]);
  }
  // an app has a menu of its own from the start
  for (const [width, slim] of [[1440, ''], [1440, 'slim'], [900, '']]) {
    await page.setViewportSize({ width, height: 844 });
    const letGo = await firstOf('/signing-in/sessions/#Acme', { slim });
    const before = await menu();
    await letGo();
    ok(`the menu of an app at ${width} ${slim}`, before[4].length === 7 && JSON.stringify(before) === JSON.stringify(await menu()), [before, await menu()]);
  }
  await page.setViewportSize({ width: 1440, height: 900 });
  const shapes = () => page.locator('.wait h1').isVisible();
  let letGo = await firstOf('/agents/#Acme');
  ok('the cards of all agents', await shapes());
  await letGo();
  letGo = await firstOf('/agents/#Acme/triage');
  ok("one agent isn't cards first", !(await shapes()));
  await letGo();
  ok('it is the builder', await page.locator('.edr .tab').first().isVisible());
});

screen('the same on a phone', async ({ open, ok }) => {
  const page = await open('keys', { width: 390, height: 844 });
  for (const id of ['tables', 'people', 'settings', 'jobs']) {
    const letGo = await opening(page, `/${id}/#Acme`);
    ok(`${id} has its heading`, await page.locator('.opn h1').isVisible());
    ok(`${id} fits`, !(await layoutProblems(page)).length, await layoutProblems(page));
    const place = async () => {
      const { x, y } = await page.locator('.vw h1').boundingBox();
      return `${x} ${y}`;
    };
    const before = await place();
    await letGo();
    ok(`${id} starts in the same place`, before === (await place()), [before, await place()]);
  }
});

look('an address that leads nowhere has a shape too, and then says so', 'standard', '/keys/#Acme', async ({ page }) => {
  const letGo = await opening(page, '/nowhere/#Acme');
  assert.ok(await page.locator('.opn .wait h1').isVisible());
  await letGo();
  assert.match(await page.locator('h1').textContent(), /Nothing here/);
}, { expected: /404/ });
