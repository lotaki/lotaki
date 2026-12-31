/*
 * The tests drive the built site in Chromium. Build it and start it first, then:
 *
 *   SITE=http://localhost:3000 node tests/pages.mjs
 *   SITE=http://localhost:3000 node tests/docs.mjs
 *
 * ONLY=words runs the tests with those words in their name. PART=1/3 runs the first of three shares, so
 * three runs side by side cover everything. PLAYWRIGHT is the path to playwright-core if it isn't
 * installed here, and CHROME is the browser to use. COVER is a folder to write down in which code ran,
 * which tests/all.mjs uses.
 */
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const { chromium } = await import(process.env.PLAYWRIGHT ?? 'playwright-core');

export const SITE = process.env.SITE ?? 'http://localhost:3000';
export const WIDTHS = [360, 390, 560, 761, 981, 1100, 1281, 1440, 1920, 2560];

const launch = (...args) => chromium.launch({ executablePath: process.env.CHROME, args });
const withGpu = await launch('--use-angle=metal', '--enable-gpu');
const noWebGl = await launch('--disable-gpu', '--disable-3d-apis');

const tests = [];
/** `run` gets `open` for pages and `ok` for checks. */
export const test = (name, run) => tests.push({ name, run });

let files = 0;
/** Writes down which code ran on a page. The browser starts again when it loads another document. */
async function profile(context, page) {
  const profiler = await context.newCDPSession(page);
  await profiler.send('Profiler.enable');
  await profiler.send('Profiler.startPreciseCoverage', { callCount: true, detailed: true });
  return async () => {
    const { result } = await profiler.send('Profiler.takePreciseCoverage');
    const folder = join(process.env.COVER, 'browser');
    mkdirSync(folder, { recursive: true });
    const own = result.filter(({ url }) => url.startsWith(`${SITE}/_next/`));
    writeFileSync(
      join(folder, `${process.pid}-${files++}.json`),
      JSON.stringify({ build: process.env.SITE_BUILD, result: own }),
    );
  };
}

export async function finish() {
  const [part, of] = (process.env.PART ?? '1/1').split('/').map(Number);
  const queue = tests
    .filter((t) => !process.env.ONLY || t.name.includes(process.env.ONLY))
    .filter((_, i) => i % of === part - 1);
  let passed = 0;
  const failed = [];

  const worker = async () => {
    for (let t; (t = queue.shift());) {
      const contexts = [];
      const profiled = [];
      const ok = (what, value, saw = '') => {
        if (value) passed++;
        else failed.push(`${t.name}: ${what}  ${JSON.stringify(saw)}`);
      };
      const open = async (
        path,
        { width = 1440, height = 900, webgl = true, init, expected, ...options } = {},
      ) => {
        const phone = width < 700;
        const context = await (webgl ? withGpu : noWebGl).newContext({
          viewport: { width, height },
          hasTouch: phone,
          isMobile: phone,
          ...options,
        });
        contexts.push(context);
        // a page can take this long when the computer is busy, and that's no fault of the page
        context.setDefaultTimeout(120000);
        // something to change about the browser before the page starts
        if (init) await context.addInitScript(init);
        const page = await context.newPage();
        if (process.env.COVER) profiled.push(await profile(context, page));
        page.on('pageerror', (e) => ok('no page error', false, e.message));
        page.on('console', (m) => {
          if (!['error', 'warning'].includes(m.type())) return;
          if (expected?.test(m.text())) return;
          // notes from the graphics driver, which reading a canvas back in a test causes
          if (/GPU stall|willReadFrequently/.test(m.text())) return;
          // Next.js loads the styles of the pages you might go to next, and Chromium remarks on it
          if (/was preloaded using link preload but not used/.test(m.text())) return;
          ok('nothing in the console', false, m.text().slice(0, 300));
        });
        await page.goto(SITE + path, { waitUntil: 'load' });
        await page.waitForTimeout(500);
        return page;
      };
      try {
        await t.run({ open, ok });
      } catch (e) {
        ok('ran to the end', false, e.message.slice(0, 400));
      }
      for (const done of profiled) await done().catch(() => {});
      await Promise.all(contexts.map((c) => c.close().catch(() => {})));
    }
  };
  await Promise.all(Array.from({ length: 5 }, worker));
  await Promise.all([withGpu.close(), noWebGl.close()]);
  console.log(
    [...failed.map((f) => `FAIL ${f}`), `${passed} of ${passed + failed.length}`].join('\n'),
  );
  process.exitCode = failed.length ? 1 : 0;
}

export const text = (page, selector) => page.locator(selector).first().innerText();
export const group = (page, name) => page.getByRole('group', { name, exact: true });
/** Clicks where it is now. Playwright's own click scrolls the page first when something is in the sticky bar. */
export async function clickInBar(page, selector) {
  const { x, y, width, height } = await page.locator(selector).first().boundingBox();
  await page.mouse.click(x + width / 2, y + height / 2);
}
export const settle = (page, ms = 200) => page.waitForTimeout(ms);
/** Distance of an element from the top of the window. */
export const topOf = (page, selector) =>
  page.evaluate((s) => Math.round(document.querySelector(s).getBoundingClientRect().top), selector);
export const focused = (page, selector) =>
  page.evaluate((s) => !!document.activeElement.closest(s), selector);

/** Nothing on the page has the focus. */
export const unfocused = (page) => page.evaluate(() => document.activeElement === document.body);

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

/**
 * What's wrong with the layout, or null: sideways scroll, text under 13 px, targets under `least` px, and
 * text that's cut off or runs out of its box.
 */
export const layoutProblems = (page, least = 44) =>
  page.evaluate((least) => {
    const found = { wide: [], small: [], touch: [], cut: [], out: [] };
    const wide = document.documentElement.scrollWidth - innerWidth;
    if (wide > 0) found.wide.push(wide);
    const visible = (e) => {
      const r = e.getBoundingClientRect();
      return (
        // a name that's only there for a screen reader is one pixel
        r.width > 1 &&
        r.height > 1 &&
        getComputedStyle(e).visibility !== 'hidden' &&
        e.checkVisibility()
      );
    };
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const words = walker.currentNode.data.trim();
      const e = walker.currentNode.parentElement;
      if (
        !words ||
        e.closest(
          // the closed index of a page names where you are on one line, and opens to the whole of it
          '[data-toc-popover-trigger],script,style,.sr,.skip,.sr-only,[href="#nd-page"],[data-status-hidden],svg,textarea,next-route-announcer',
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
        scrolls = /auto|scroll/.test(overflowX + overflowY);
        const b = box.getBoundingClientRect();
        if (!scrolls && (r.right > b.right + 1 || r.left < b.left - 1 || r.bottom > b.bottom + 2))
          found.cut.push(words.slice(0, 30));
      }
      const parent = e.parentElement.closest('li,td,button,p,div,a');
      if (!parent || scrolls) continue;
      const padding = parseFloat(getComputedStyle(parent).paddingRight) || 0;
      if (r.right > parent.getBoundingClientRect().right - padding + 2)
        found.out.push(words.slice(0, 30));
    }
    document.querySelectorAll('a,button,input,summary,textarea').forEach((e) => {
      if (!visible(e) || e.matches('.skip,[href="#nd-page"],[inert] *')) return;
      // a link in the text of a document is as tall as its line, and a heading has a line to itself
      if (e.matches('.prose a:not(:is(h1,h2,h3,h4,h5,h6) > a)')) return;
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
 * The texts in `root` with less than 4.5 to 1 between them and the boxes they're in, see-through and faded ones
 * included. It can't see a gradient or a picture as a background, or something next to the text that lies under it.
 */
export const faint = (page, root = 'body') =>
  page.evaluate((root) => {
    const g = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext(
      '2d',
      { willReadFrequently: true },
    );
    const parts = (color) => {
      g.clearRect(0, 0, 1, 1);
      g.fillStyle = color;
      g.fillRect(0, 0, 1, 1);
      const [r, green, b, a] = g.getImageData(0, 0, 1, 1).data;
      return [r, green, b, a / 255];
    };
    const over = (top, under) => {
      const below = under[3] * (1 - top[3]);
      const alpha = top[3] + below;
      return [0, 1, 2]
        .map((i) => (alpha ? (top[i] * top[3] + under[i] * below) / alpha : 0))
        .concat(alpha);
    };
    const light = (color) =>
      color
        .slice(0, 3)
        .map((v) => (v /= 255) && (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4))
        .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
    const bad = new Set();
    for (const from of document.querySelectorAll(root)) {
      const walker = document.createTreeWalker(from, NodeFilter.SHOW_TEXT);
      while (walker.nextNode()) {
        const said = walker.currentNode.data.trim();
        const e = walker.currentNode.parentElement;
        if (!said || e.closest('script,style') || !e.checkVisibility({ opacityProperty: true }))
          continue;
        // a dot of the text and a dot next to it, from the inside out: opacity fades a box with all that's in it
        let dots = [parts(getComputedStyle(e).color), [0, 0, 0, 0]];
        for (let up = e; up; up = up.parentElement) {
          const { backgroundColor, opacity } = getComputedStyle(up);
          dots = dots.map((dot) => {
            const [r, green, b, a] = over(dot, parts(backgroundColor));
            return [r, green, b, a * opacity];
          });
        }
        const [a, b] = dots.map((dot) => light(over(dot, [255, 255, 255, 1])));
        if ((Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05) < 4.5) bad.add(said.slice(0, 30));
      }
    }
    return [...bad];
  }, root);
