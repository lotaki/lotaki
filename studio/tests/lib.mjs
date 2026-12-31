// What the tests share: a server for a build, a browser that writes down which code ran, and a look at the layout.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { after, before, test } from 'node:test';

export const ROOT = path.join(import.meta.dirname, '..');
export const COVER = path.join(ROOT, '.cover');

/** Starts scripts/serve.mjs on a free port. */
export async function serve(edition, folder = '.cover') {
  // Node writes down what ran when it ends by itself, so a request to stop has to be a normal end
  const politely = 'data:text/javascript,process.on("SIGTERM",()=>process.exit())';
  const server = spawn(
    process.execPath,
    ['--import', politely, 'scripts/serve.mjs', edition, '0', folder],
    { cwd: ROOT, stdio: ['ignore', 'pipe', 'inherit'] },
  );
  const said = await new Promise((done, fail) => {
    server.stdout.once('data', (words) => done(String(words)));
    server.once('exit', () => fail(new Error(`The server for ${edition} didn't start`)));
  });
  return {
    base: said.match(/http:\S+/)[0],
    stop: () => new Promise((done) => server.once('exit', done).kill()),
  };
}

/** Playwright isn't a dependency here. PLAYWRIGHT is the path of an installed one, and CHROME of a browser. */
export async function openBrowser() {
  const { chromium } = await import(process.env.PLAYWRIGHT ?? 'playwright-core');
  return chromium.launch({ executablePath: process.env.CHROME });
}

let files = 0;
/**
 * A page that notes errors and what ran. The browser forgets what ran when it goes on to another document,
 * so that's written down first. It doesn't count all of a second one. Links inside Studio stay in the document.
 */
export async function openPage(browser, base, options) {
  const context = await browser.newContext({
    viewport: { width: 1440, height: 900 },
    baseURL: base,
    ...options,
  });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message.split('\n')[0]));
  page.on('console', (m) => m.type() === 'error' && errors.push(m.text().split('\n')[0]));
  const profiler = await context.newCDPSession(page);
  await profiler.send('Profiler.enable');
  await profiler.send('Profiler.startPreciseCoverage', { callCount: true, detailed: true });
  const note = async () => {
    const { result } = await profiler.send('Profiler.takePreciseCoverage');
    mkdirSync(path.join(COVER, 'browser'), { recursive: true });
    writeFileSync(
      path.join(COVER, 'browser', `${process.pid}-${files++}.json`),
      JSON.stringify({ result: result.filter(({ url }) => url.startsWith(`${base}/_next/`)) }),
    );
  };
  for (const way of ['goto', 'reload']) {
    const go = page[way].bind(page);
    page[way] = async (...args) => {
      await note();
      return go(...args);
    };
  }
  const close = async () => {
    await note();
    await context.close();
  };
  return { page, errors, close };
}

/**
 * Waits for the page itself. The empty frame that's there before it has a heading too, and nothing in it
 * says that it's loading.
 */
export async function arrived(page) {
  await page.locator('.vw h1').first().waitFor();
  await page.locator('.wait').first().waitFor({ state: 'detached' });
}

/** Everything about the layout that has to hold on any page at any width. `touch` is with a finger. */
export const layoutProblems = (page, touch) =>
  page.evaluate((touch) => {
    const found = [];
    const wide = document.documentElement.scrollWidth - innerWidth;
    if (wide > 0) found.push(`${wide}px too wide`);
    const visible = (e) => {
      const { width, height } = e.getBoundingClientRect();
      if (!width || !height || !e.checkVisibility({ visibilityProperty: true })) return false;
      // words that are only there for a screen reader
      for (let box = e; box; box = box.parentElement)
        if (getComputedStyle(box).clipPath === 'inset(50%)') return false;
      return true;
    };
    const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (texts.nextNode()) {
      const words = texts.currentNode.data.trim();
      const e = texts.currentNode.parentElement;
      if (!words || e.closest('script,style,.sr,.skip,svg,next-route-announcer') || !visible(e)) continue;
      if (parseFloat(getComputedStyle(e).fontSize) < 13) found.push(`small text: ${words}`);
      const range = document.createRange();
      range.selectNodeContents(texts.currentNode);
      const r = range.getBoundingClientRect();
      // what's in a text field has no place of its own, and the field scrolls
      if (!r.width) continue;
      for (let box = e; box !== document.body; box = box.parentElement) {
        const { overflowX, textOverflow } = getComputedStyle(box);
        // it scrolls, or it ends in three dots on purpose
        if (/auto|scroll/.test(overflowX) || textOverflow === 'ellipsis') break;
        const b = box.getBoundingClientRect();
        // a box that only holds others together has no size
        if (b.width && (r.right > b.right + 1 || r.left < b.left - 1)) {
          found.push(`text sticks out: ${words}`);
          break;
        }
      }
    }
    if (touch)
      for (const e of document.querySelectorAll('a,button,input,summary,textarea,[role=option]')) {
        // a checkbox is as big as its label
        const { width, height } = (e.closest('label') ?? e).getBoundingClientRect();
        if (visible(e) && !e.matches('.skip') && (height < 43.5 || width < 43.5))
          found.push(`hard to touch: ${e.textContent || e.id} ${width}x${height}`);
      }
    return found;
  }, touch);

/** The words on a page that are hard to read: less than 4.5 to 1 against what's behind them. */
export const weakWords = (page) =>
  page.evaluate(() => {
    const canvas = Object.assign(document.createElement('canvas'), { width: 1, height: 1 });
    const g = canvas.getContext('2d', { willReadFrequently: true });
    // the browser turns any way to write a colour into numbers
    const numbers = (color) => {
      g.clearRect(0, 0, 1, 1);
      g.fillStyle = color;
      g.fillRect(0, 0, 1, 1);
      const [r, gr, b, a] = g.getImageData(0, 0, 1, 1).data;
      return [r, gr, b, a / 255];
    };
    const over = (top, under) => under.map((v, i) => top[i] * top[3] + v * (1 - top[3]));
    const bright = (color) =>
      color
        .map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4))
        .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
    const found = [];
    const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (texts.nextNode()) {
      const words = texts.currentNode.data.trim();
      const e = texts.currentNode.parentElement;
      const shown = e.checkVisibility({ visibilityProperty: true, opacityProperty: true });
      // what you can't use may be faint
      if (!words || !shown || e.closest('script,style,.sr,.skip,svg,:disabled,[aria-disabled=true]')) continue;
      if (e.getBoundingClientRect().width < 2) continue;
      const ink = numbers(getComputedStyle(e).color);
      // the words of a field that has a coloured copy under it
      if (!ink[3]) continue;
      const boxes = [];
      for (let box = e; box; box = box.parentElement) {
        const { backgroundColor, opacity } = getComputedStyle(box);
        ink[3] *= opacity;
        boxes.unshift(numbers(backgroundColor));
      }
      const back = boxes.reduce((under, top) => over(top, under), [255, 255, 255]);
      const [dark, light] = [bright(over(ink, back)), bright(back)].sort((a, b) => a - b);
      const ratio = (light + 0.05) / (dark + 0.05);
      if (ratio < 4.5) found.push(`${words.slice(0, 40)}: ${ratio.toFixed(1)}`);
    }
    return found;
  });

/** Waits until the page is drawn again. At another width Studio only knows how much room there is by then. */
export const drawn = (page) =>
  page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));

/**
 * For the start of a page. Acme's answers from the test server come after 700 ms, and with this they come
 * when the test asks for them.
 */
export const holdBack = () => {
  const real = window.setTimeout;
  let held = [];
  window.setTimeout = (does, ms, ...rest) => (held && ms === 700 ? held.push(does) : real(does, ms, ...rest));
  window.letGo = () => {
    held.forEach((does) => does());
    held = null;
  };
};

/** A phone: narrow, and with a finger where a mouse would be. */
export const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
/** The widths where something changes, and the ones on either side. */
const WIDTHS = [360, 390, 760, 761, 980, 981, 1280, 1440, 2560];

/**
 * Starts a browser and a server for each of these editions, for the tests in one file. `pnpm test` builds
 * them first. It gives you two ways to write a test.
 */
export function studios(...editions) {
  const servers = {};
  let browser;
  before(async () => {
    browser = await openBrowser();
    await Promise.all(editions.map(async (name) => (servers[name] = await serve(name))));
  });
  after(async () => {
    await browser?.close();
    await Promise.all(Object.values(servers).map((server) => server.stop()));
  });

  /**
   * A test with a page of its own, starting at the address `at`. Any error the browser reports fails it,
   * except those in `expected`. `kept` is what the browser kept from an earlier visit, by name, and `first`
   * runs before the page opens.
   */
  const look = (name, edition, at, steps, { expected, kept = {}, first, ...options } = {}) =>
    test(name, async () => {
      const { base } = servers[edition];
      const localStorage = Object.entries(kept).map(([name, value]) => ({ name, value }));
      const storageState = { cookies: [], origins: [{ origin: base, localStorage }] };
      const { page, errors, close } = await openPage(browser, base, { storageState, ...options });
      page.setDefaultTimeout(15000);
      const ui = {
        page,
        // the one of the page itself. While it's on its way its name is there already
        heading: page.locator('h1:not(.wait h1)'),
        menu: page.getByRole('navigation', { name: 'Studio' }),
        said: page.locator('.said'),
        button: (words) => page.getByRole('button', { name: words }),
        link: (words) => page.getByRole('link', { name: words }),
        field: page.getByRole('searchbox'),
        /** Waits until something says these words. */
        says: (what, words) => what.filter({ hasText: words }).first().waitFor(),
        at: () => page.evaluate(() => location.pathname + location.hash),
        focus: () =>
          page.evaluate(() => document.activeElement.id || document.activeElement.textContent),
        /** Opens the list of tenants or another scope, by its tip or the word under its name. */
        scope: (word) => page.locator('.scp summary', { hasText: word }),
      };
      try {
        await first?.(ui);
        await page.goto(at);
        await steps(ui);
        assert.deepEqual(errors.filter((e) => !expected?.test(e)), []);
      } finally {
        await close();
      }
    });

  /**
   * Runs `check(ui, note, width)` at every width, once with a mouse and once with a finger, and expects no
   * problem with the layout whenever it calls `note(what)`.
   */
  const atEveryWidth = (edition, at, check = (_, note, width) => note(width), options = {}) => {
    for (const touch of [false, true])
      look(`${options.name ?? at}, with ${touch ? 'a finger' : 'a mouse'}`, edition, at, async (ui) => {
        const { page } = ui;
        const found = [];
        const note = async (what) => {
          for (const problem of await layoutProblems(page, touch)) found.push(`${what}: ${problem}`);
        };
        await arrived(page);
        for (const width of WIDTHS) {
          await page.setViewportSize({ width, height: 900 });
          await drawn(page);
          await check(ui, note, `${width} px`);
        }
        assert.deepEqual(found, []);
      }, { ...options, hasTouch: touch, isMobile: touch });
  };
  return { look, atEveryWidth };
}
