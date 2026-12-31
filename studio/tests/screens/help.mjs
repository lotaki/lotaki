/*
 * What the tests of the screens share. `screen(name, steps)` gives you `open` for a page and `ok` for a
 * check. One that fails doesn't stop the rest, so a run shows everything that's wrong at once.
 */
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { arrived, openBrowser, openPage, serve } from '../lib.mjs';

/** Someone who asked for less motion. New rows don't stream in either, so nothing changes by itself. */
export const still = { reducedMotion: 'reduce' };
/** One on either side of each width where something changes. */
export const WIDTHS = [360, 390, 560, 761, 981, 1100, 1281, 1440, 1920, 2560];

/** Counts what changes in the page. It's read from out here, because a test can stop the page's clock. */
const count = () => {
  window.changes = 0;
  new MutationObserver((all) => (window.changes += all.length)).observe(document, {
    subtree: true,
    childList: true,
    attributes: true,
    characterData: true,
  });
};
const changes = (page) => page.evaluate(() => window.changes).catch(() => -1);
/** Waits until the page stands still, or for a second if it never does. */
async function quiet(page) {
  let last = await changes(page);
  for (let same = 0, i = 0; same < 2 && i < 40; i++) {
    await new Promise((done) => setTimeout(done, 25));
    const now = await changes(page);
    same = now === last && now >= 0 ? same + 1 : 0;
    last = now;
  }
}
export async function settle(page, ms = 0) {
  await page.waitForTimeout(ms);
  await quiet(page);
}

/** Whatever a test does, the next thing it looks at is what came of it. */
let patched = false;
function patch(page) {
  const waits = (thing, pageOf, ...names) => {
    for (const name of names) {
      const act = thing[name];
      thing[name] = async function (...args) {
        const result = await act.apply(this, args);
        await quiet(pageOf(this));
        return result;
      };
    }
  };
  waits(page.keyboard, () => page, 'press', 'type');
  waits(page.mouse, () => page, 'click', 'up');
  waits(page, () => page, 'goBack', 'goForward', 'reload');
  if (patched) return;
  patched = true;
  waits(
    Object.getPrototypeOf(page.locator('html')),
    (locator) => locator.page(),
    ...['click', 'dblclick', 'check', 'uncheck', 'fill', 'press', 'pressSequentially', 'blur'],
  );
}

/** The apps, whose pages have two words in their address. */
const APPS = ['signing-in'];
const addressOf = (route, scope) => {
  const [first, second, ...more] = route.split('/');
  const inApp = APPS.includes(first) && second;
  const page = inApp ? `${first}/${second}` : first;
  const rest = inApp || second === undefined ? more : [second, ...more];
  return `/${page}/#${[scope, ...rest].join('/')}`;
};
/** Goes to a place such as 'tables/ticket/1042' in the tenant and the branch you're in, the way a link does. */
export async function go(page, route) {
  const scope = await page.evaluate(() => location.hash.slice(1).split('/')[0]);
  const to = addressOf(route, scope);
  await page.evaluate((to) => {
    if (!to.startsWith(`${location.pathname}#`)) return window.next.router.push(to);
    history.pushState(null, '', to);
    dispatchEvent(new HashChangeEvent('hashchange'));
  }, to);
  await page.waitForURL((url) => url.pathname + url.hash === to || url.pathname === to.split('#')[0]);
  await page.locator('.wait').first().waitFor({ state: 'detached' });
  await settle(page, 60);
}
/** Where you are, without the tenant and the branch: 'tables/ticket/1042'. */
export const at = (page) => {
  const { pathname, hash } = new URL(page.url());
  return [pathname.split('/').filter(Boolean).join('/'), ...hash.split('/').slice(1)].join('/');
};

/**
 * The next answer of the server is an error. The example's server is in the page, so it's one list method
 * that fails, once, on the list whose items have `key`.
 */
export const failNext = (page, method, key) =>
  page.evaluate(
    ([method, key]) => {
      const real = Array.prototype[method];
      Array.prototype[method] = function (...args) {
        if (!this[0] || typeof this[0] !== 'object' || !(key in this[0])) return real.apply(this, args);
        Array.prototype[method] = real;
        throw new Error('The line went dead.');
      };
    },
    [method, key],
  );

/** What you change in an agent isn't saved until you let it: `await (await holdSaves(page))()`. With `no` the server refuses it. */
export async function holdSaves(page) {
  await page.evaluate(() => {
    const { then } = Promise.prototype;
    const { promise, resolve } = Promise.withResolvers();
    window.letItSave = resolve;
    // the example's server answers at once, so what waits is the line of changes in front of it
    Promise.prototype.then = function (next, ...rest) {
      if (!/\.change\(/.test(next)) return then.call(this, next, ...rest);
      return then.call(then.call(promise, () => this), next, ...rest);
    };
  });
  return async (no) => {
    // saving starts with a look for the agent
    if (no) await failNext(page, 'find', 'reads');
    await page.evaluate(() => window.letItSave());
  };
}

/** Call it once in a file. It starts a server and a browser for the tests in it. */
export function screens(edition = 'standard') {
  let browser;
  let server;
  before(async () => {
    [browser, server] = await Promise.all([openBrowser(), serve(edition)]);
  });
  after(async () => {
    await browser?.close();
    await server?.stop();
  });

  return (name, steps) =>
    test(name, async () => {
      const failed = [];
      const pages = [];
      const ok = (what, value, saw) => {
        if (!value) failed.push(saw === undefined ? what : `${what}: ${JSON.stringify(saw)}`);
      };
      /** `scope` is the tenant, with @ and a branch after it if you like. */
      const open = async (route, { width = 1440, height = 900, scope = 'Acme', init, ...options } = {}) => {
        const phone = width < 700;
        const opened = await openPage(browser, server.base, {
          viewport: { width, height },
          hasTouch: phone,
          isMobile: phone,
          ...options,
        });
        pages.push(opened);
        const { page } = opened;
        patch(page);
        page.setDefaultTimeout(12000);
        page.on('console', (m) => {
          // the graphics driver has something to say about a test that reads a picture back
          if (m.type() !== 'warning' || /GPU stall|willReadFrequently|using link preload/.test(m.text())) return;
          ok('a warning', false, m.text().slice(0, 300));
        });
        await page.addInitScript(count);
        if (init) await page.addInitScript(init);
        await page.goto(addressOf(route, scope));
        await arrived(page);
        await settle(page, 100);
        return page;
      };
      try {
        await steps({ open, ok });
      } catch (e) {
        failed.push(`it stopped: ${e.message.slice(0, 600)}\n${e.stack.split('\n').find((l) => /\.test\.mjs/.test(l)) ?? ''}`);
      }
      for (const { errors, close } of pages) {
        failed.push(...errors);
        await close().catch((e) => failed.push(e.message));
      }
      assert.deepEqual(failed, []);
    });
}

/* ---------- looking and picking ---------- */

export const text = (page, selector) => page.locator(selector).first().innerText();
export const group = (page, name) => page.getByRole('group', { name, exact: true });
export const focused = (page, selector) =>
  page.evaluate((s) => !!document.activeElement.closest(s), selector);
export const active = (page) =>
  page.evaluate(() => {
    const e = document.activeElement;
    return (e.getAttribute('aria-label') ?? e.innerText).trim();
  });
/** Picks from a list by value, and searches for it first when the list is long. */
export async function choose(button, value) {
  const page = button.page();
  if ((await button.getAttribute('aria-expanded')) !== 'true') await button.click();
  const option = page.locator(`.pkr [data-value="${value}"]`);
  if (!(await option.count())) await page.locator('.pkr input').fill(value);
  await option.click();
}
/** What Studio said last, in the corner. */
/** Clicks twice before the server has answered. The second one says it's part of a double click, as a browser does. */
export const twice = (button) =>
  button.evaluate((e) => {
    for (const detail of [1, 2]) e.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, detail }));
  });
export const said = (page) => page.locator('.said').innerText();

/** A small copy of the first visible canvas in `selector`, to compare with another. */
export const pixels = (page, selector) =>
  page.evaluate((s) => {
    const canvas = [...document.querySelectorAll(s)].find((c) => c.offsetWidth);
    const small = document.createElement('canvas');
    small.width = 160;
    small.height = 90;
    const g = small.getContext('2d');
    g.drawImage(canvas, 0, 0, 160, 90);
    return [...g.getImageData(0, 0, 160, 90).data];
  }, selector);
export const difference = (a, b) => a.reduce((sum, v, i) => sum + Math.abs(v - b[i]), 0) / a.length;

/* ---------- the layout ---------- */

/**
 * What's wrong with the layout, or null: sideways scroll, text under 13 px, targets under `least` px, and
 * text that's cut off or runs out of its box.
 */
export const layoutProblems = (page, least = page.viewportSize().width < 700 ? 44 : 34) =>
  page.evaluate((least) => {
    const found = { wide: [], small: [], touch: [], cut: [], out: [] };
    const wide = document.documentElement.scrollWidth - innerWidth;
    if (wide > 0) found.wide.push(wide);
    const visible = (e) => {
      const r = e.getBoundingClientRect();
      // words that are only there for a screen reader
      for (let box = e; box; box = box.parentElement)
        if (getComputedStyle(box).clipPath === 'inset(50%)') return false;
      return (
        // a name that's only there for a screen reader is one pixel
        r.width > 1 && r.height > 1 && !e.closest('.slim .rail :is(h2, small, em)') && getComputedStyle(e).visibility !== 'hidden' && e.checkVisibility()
      );
    };
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const words = walker.currentNode.data.trim();
      const e = walker.currentNode.parentElement;
      if (
        !words ||
        e.closest(
          'script,style,.sr,.skip,svg,textarea,next-route-announcer',
        ) ||
        !visible(e)
      )
        continue;
      if (parseFloat(getComputedStyle(e).fontSize) < 13) found.small.push(words.slice(0, 30));
      // a cell in a grid or an answer cuts long text, and opening its row shows all of it
      if (e.closest('pre, [role=grid] td, .qan td')) continue;
      const range = document.createRange();
      range.selectNodeContents(walker.currentNode);
      const r = range.getBoundingClientRect();
      let scrolls = false;
      for (let box = e; box && box !== document.body && !scrolls; box = box.parentElement) {
        const { overflowX, overflowY } = getComputedStyle(box);
        if (overflowX === 'visible') continue;
        // you move the map with the mouse, so what's outside of it isn't lost
        scrolls = /auto|scroll/.test(overflowX + overflowY) || box.matches('.smw');
        const b = box.getBoundingClientRect();
        if (!scrolls && (r.right > b.right + 1 || r.left < b.left - 1 || r.bottom > b.bottom + 2))
          found.cut.push(words.slice(0, 30));
      }
      let parent = e.parentElement.closest('li,td,button,p,div,a');
      // a box that only holds others together has no size
      while (parent && !parent.offsetWidth) parent = parent.parentElement;
      if (!parent || scrolls) continue;
      const padding = parseFloat(getComputedStyle(parent).paddingRight) || 0;
      if (r.right > parent.getBoundingClientRect().right - padding + 2)
        found.out.push(words.slice(0, 30));
    }
    document.querySelectorAll('a,button,input,summary,textarea').forEach((e) => {
      if (!visible(e) || e.matches('.skip')) return;
      let { width, height } = (e.closest('label') ?? e).getBoundingClientRect();
      // the checkboxes in this table have a bigger target around them
      if (e.closest('.wt')) [width, height] = [width + 26, height + 26];
      if (width < least - 0.5 || height < least - 0.5)
        found.touch.push(
          `${(e.textContent || e.id).trim().slice(0, 24)} ${width | 0}x${height | 0}`,
        );
    });
    const problems = Object.entries(found).filter(([, list]) => list.length);
    return problems.length
      ? Object.fromEntries(problems.map(([k, list]) => [k, [...new Set(list)].slice(0, 5)]))
      : null;
  }, least);

/** Presses Tab through the page and returns what had no visible focus ring. */
export async function hiddenFocus(page, presses = 90) {
  const hidden = [];
  let stops = 0;
  for (; stops < presses; stops++) {
    await page.keyboard.press('Tab');
    const [end, name] = await page.evaluate(() => {
      const e = document.activeElement;
      if (e === document.body) return [true];
      const { outlineStyle, outlineWidth } = getComputedStyle(e);
      const shows = outlineStyle !== 'none' && parseFloat(outlineWidth) >= 2 && e.offsetWidth > 0;
      return [false, shows ? '' : (e.textContent || e.id).trim().slice(0, 30)];
    });
    if (end) break;
    if (name) hidden.push(name);
  }
  return { hidden, stops };
}
/**
 * What's wrong with the lines on the screen: one between two pixels, two right next to each other, and one
 * that stops a few pixels before or after the line it should meet.
 */
export const lineProblems = (page) =>
  page.evaluate(() => {
  const off = (n) => Math.abs(n - Math.round(n)) > 0.02;
  const seen = (color) => !/^(transparent|rgba\(.*, 0\))$/.test(color);
  const lines = [];
  const wrong = [];
  const nameOf = (el) => `${el.localName}.${[...el.classList].join('.')}`;
  const add = (el, x, y, w, h) => {
    // what a scrolled or folded part hides isn't on the screen
    let [l, t, r, b] = [Math.max(x, 0), Math.max(y, 0), Math.min(x + w, innerWidth), Math.min(y + h, innerHeight)];
    for (let p = el.parentElement; p; p = p.parentElement) {
      const s = getComputedStyle(p);
      if (s.overflowX === 'visible' && s.overflowY === 'visible') continue;
      const box = p.getBoundingClientRect();
      [l, t, r, b] = [Math.max(l, box.left), Math.max(t, box.top), Math.min(r, box.right), Math.min(b, box.bottom)];
    }
    if (r - l < 0.5 || b - t < 0.5) return;
    const flat = w > h;
    // in a part you scrolled, a line can be anywhere next to the ones around it
    const scroller = el.closest('.sbx > div, .scx > div');
    if (scroller?.scrollTop > 0 && flat) return;
    lines.push({ of: nameOf(el), flat, at: flat ? y : x, from: flat ? l : t, to: flat ? r : b, in: scroller });
  };
  for (const el of document.querySelectorAll('body *')) {
    // the short lines you widen a column with stand on their own
    if (el.closest('svg, .rz') || !el.checkVisibility({ opacityProperty: true, visibilityProperty: true })) continue;
    const s = getComputedStyle(el);
    const { left, top, right, bottom, width, height } = el.getBoundingClientRect();
    if (!width || !height || s.display === 'inline') continue;
    const has = (side) => parseFloat(s[`border${side}Width`]) > 0 && s[`border${side}Style`] !== 'none' && seen(s[`border${side}Color`]);
    const sides = ['Top', 'Right', 'Bottom', 'Left'].filter(has);
    if (parseFloat(s.borderTopLeftRadius) > 0) {
      // a box of its own. Its words make it wider or narrower, and its height is on whole pixels
      if (sides.length === 4 && [top, bottom].some(off)) wrong.push(`${nameOf(el)} is between two pixels: ${top} to ${bottom}`);
    } else {
      if (sides.includes('Top')) add(el, left, top, width, 1);
      if (sides.includes('Bottom')) add(el, left, bottom - 1, width, 1);
      if (sides.includes('Left')) add(el, left, top, 1, height);
      if (sides.includes('Right')) add(el, right - 1, top, 1, height);
    }
    if ((width === 1 || height === 1) && seen(s.backgroundColor)) add(el, left, top, width, height);
    for (const part of ['::before', '::after']) {
      const p = getComputedStyle(el, part);
      const [w, h] = [parseFloat(p.width), parseFloat(p.height)];
      if (p.content === 'none' || p.position !== 'absolute' || (w !== 1 && h !== 1) || !seen(p.backgroundColor) || p.opacity === '0') continue;
      add(el, left + parseFloat(s.borderLeftWidth) + parseFloat(p.left), top + parseFloat(s.borderTopWidth) + parseFloat(p.top), w, h);
    }
  }
  // pieces that go on in each other are one line, such as the cells of a table
  const runs = [];
  for (const line of lines.toSorted((a, b) => a.at - b.at || a.from - b.from)) {
    const last = runs.findLast((r) => r.flat === line.flat && Math.abs(r.at - line.at) < 0.02 && line.from <= r.to + 0.6);
    if (last) {
      // two owners for the same pixels make them brighter
      if (line.from < last.to - 2 && line.of !== last.of) wrong.push(`${line.of} is on top of ${last.of} at ${line.at}`);
      last.to = Math.max(last.to, line.to);
    } else runs.push({ ...line });
  }
  for (const r of runs) {
    if (off(r.at)) wrong.push(`${r.of} is between two pixels: ${r.at}`);
    for (const o of runs) {
      const near = Math.abs(o.at - r.at);
      if (o.flat === r.flat) {
        if (o.at > r.at && near < 4 && Math.min(o.to, r.to) - Math.max(o.from, r.from) > 2)
          wrong.push(`${o.of} is ${near} from ${r.of} at ${r.at}`);
        // two that go on in each other have to be at the same height
        if (o.at > r.at && near < 8 && (Math.abs(o.from - r.to) < 3 || Math.abs(r.from - o.to) < 3))
          wrong.push(`${o.of} goes on ${near} lower than ${r.of} at ${r.at}`);
        continue;
      }
      // where one ends near the other, it has to touch it and not go past it
      if (o.at < r.from - 6 || o.at > r.to + 6) continue;
      for (const [end, gap] of [['starts', r.from - (o.at + 1)], ['ends', o.at - r.to]]) {
        const reaches = r.at >= o.from - 1.02 && r.at <= o.to + 0.02;
        if (reaches && Math.abs(gap) < 8 && Math.abs(gap) > 0.02 && gap !== -1)
          wrong.push(`${r.of} ${end} ${gap} from ${o.of}: ${r.flat ? 'across' : 'down'} at ${r.at}`);
      }
    }
  }
  return [...new Set(wrong)];
  });
