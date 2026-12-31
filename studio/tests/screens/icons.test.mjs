// The icons whose lines move: what's going on, which colour, and nothing moves when you'd rather not.
import assert from 'node:assert/strict';
import { holdBack, studios } from '../lib.mjs';
import { go, screens } from './help.mjs';

const screen = screens();
const { look } = studios('@studio-test/outside');

/** What the lines of an icon are doing. */
const lines = (icon) =>
  icon.evaluate((svg) => {
    const line = getComputedStyle(svg.lastElementChild);
    return {
      moves: svg.dataset.moves,
      layers: svg.childElementCount,
      color: line.color,
      runs: line.animationName,
      takes: line.animationDuration,
      dashes: line.strokeDasharray,
      shown: line.display !== 'none',
    };
  });
/** What a named colour is in the theme you have. */
const named = (page, name) =>
  page.evaluate((name) => {
    const one = document.querySelector('.studio').appendChild(document.createElement('i'));
    one.style.color = `var(${name})`;
    const { color } = getComputedStyle(one);
    one.remove();
    return color;
  }, name);

look('an icon moves the way you say, in your colour', '@studio-test/outside', '/boxes/#Acme', async (ui) => {
  const icons = ui.page.locator('#icons svg');
  const [plain, own, both] = await Promise.all([0, 1, 2].map((i) => lines(icons.nth(i))));
  assert.deepEqual([plain.moves, plain.layers, plain.runs], [undefined, 1, 'none']);
  assert.deepEqual([own.moves, own.layers, own.runs, own.takes, own.color], ['shimmer', 2, 'shimmer', '3s', 'rgb(255, 99, 71)']);
  // the colour of a mood, with another way to move
  assert.deepEqual([both.moves, both.runs, both.color], ['pulse', 'pulse', await named(ui.page, '--clay')]);
  // the page has a box that crashes on purpose
}, { expected: /Crashed on purpose/ });

screen('icons say what is going on', async ({ open, ok }) => {
  const page = await open('tables/ticket/1042');
  const [good, bad] = await Promise.all(['--water', '--clay'].map((name) => named(page, name)));
  const live = page.getByRole('button', { name: 'Live', exact: true }).locator('svg');
  const on = await lines(live);
  ok('live', on.moves === 'pulse' && on.runs === 'pulse' && on.color === good, on);
  await page.getByRole('button', { name: 'Live', exact: true }).click();
  ok('not live', (await lines(live)).moves === undefined, await lines(live));

  await page.locator('.rvf').getByRole('button', { name: /change Draft/ }).click();
  await page.locator('.rv .ed').fill('Hello');
  await page.keyboard.press('Enter');
  const said = page.locator('.said svg');
  await said.waitFor();
  const done = await lines(said);
  ok('done', done.moves === 'draw' && done.color === good, done);

  await go(page, 'tables/invoice/INV-2207');
  await page.locator('.rvf').getByRole('button', { name: /change Amount/ }).click();
  await page.locator('.rv .ed').fill('a lot');
  await page.keyboard.press('Enter');
  await page.locator('.said', { hasText: 'Type an amount' }).waitFor();
  const wrong = await lines(said);
  ok('it went wrong', wrong.moves === 'shake' && wrong.color === bad, wrong);
  ok('and the icon itself shakes', (await said.evaluate((e) => getComputedStyle(e).animationName)) === 'shake');
});

/** Looks at an icon that says something is on its way. */
const whileLoading = (name, does, options) =>
  look(name, '@studio-test/outside', '/boxes/#Acme', async (ui) => {
    does(await lines(ui.page.locator('#icons svg').nth(3)), await named(ui.page, '--water'));
  }, { expected: /Crashed on purpose/, ...options });

whileLoading('something on its way', (icon, good) => {
  assert.deepEqual([icon.moves, icon.runs, icon.color], ['run', 'run', good]);
  assert.match(icon.dashes, /^0\.\d+/);
});
whileLoading('the same without motion', (icon) => {
  assert.deepEqual([icon.runs, icon.dashes, icon.shown], ['none', 'none', true]);
}, { reducedMotion: 'reduce' });

look('an answer that failed', '@studio-test/outside', '/slow/#Acme', async (ui) => {
  await ui.page.locator('#place').waitFor();
  assert.equal(await ui.page.locator('.emp.wait .shb').count(), 3);
  await ui.page.evaluate(() => window.letGo());
  await ui.says(ui.page.locator('#answer'), 'Hello from Acme');
  assert.equal(await ui.page.locator('.wait').count(), 0);
  assert.equal((await lines(ui.page.locator('.emp svg').first())).moves, 'shake');
}, { first: (ui) => ui.page.addInitScript(holdBack) });

screen('icons that keep still', async ({ open, ok }) => {
  const page = await open('tables');
  const live = page.getByRole('button', { name: 'Live', exact: true }).locator('svg');
  await page.getByRole('button', { name: 'Pause motion' }).click();
  const paused = await lines(live);
  ok('paused, only the icon is left', paused.runs === 'none' && !paused.shown, paused);
  await page.getByRole('button', { name: /motion/ }).click();
  ok('and on again', (await lines(live)).runs === 'pulse');
});
