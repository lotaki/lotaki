// The Plugins page: what's built into the server, what each part may do, and how it's doing.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import '../../scripts/read-edition.mjs';
import { at, go, group, lineProblems, said, screens, settle, still, text } from './help.mjs';

const { enginePlugins } = await import('../../connections/example/plugins.ts');
const screen = screens();

const panel = (page) => page.locator('.dtl');
const list = (page) => group(page, 'Plugins').getByRole('button');
const part = (page, name) => page.locator('.dtv').getByRole('button', { name, exact: true });

screen('the plugins of the server', async ({ open, ok }) => {
  const page = await open('plugins', still);
  ok('nothing is open yet', /No plugin is open/.test(await text(page, '.nth')));
  ok('all of them, with how they do', (await list(page).count()) === 9 && /Stopped at a change/.test(await list(page).filter({ hasText: 'audit' }).innerText()));
  const field = page.locator('.spt input');
  await field.fill('nothing like it');
  ok('nothing found', /No plugin matches “nothing like it”/.test(await text(page, '.spt')));
  await field.fill('lotaki-em');
  ok('it finds a crate too', (await list(page).count()) === 1);
  await list(page).first().click();
  await field.fill('');
  ok('one opens', at(page) === 'plugins/embed' && /It ships with Lotaki/.test(await panel(page).innerText()), at(page));
  ok('with what it needs', /Needs\s*models\s*vector/.test(await panel(page).innerText()), await panel(page).innerText());
  await page.locator('.pgl a', { hasText: 'models' }).click();
  ok('which is a link', at(page) === 'plugins/models' && /Needed by\s*embed\s*agents/.test(await panel(page).innerText()), at(page));
  await part(page, 'What it may do').click();
  ok('its rights are in the address', at(page) === 'plugins/models/may', at(page));
  await list(page).filter({ hasText: 'watch' }).click();
  ok('another one opens at the same part', at(page) === 'plugins/watch/may', at(page));
  ok('a right you gave by name stands out', /You allowed this one by name/.test(await panel(page).locator('b.a').first().innerText()));
  ok('no line is off', !(await lineProblems(page)).length, await lineProblems(page));
  await go(page, 'plugins/nothing');
  ok('one that is not there', /There's no plugin called nothing/.test(await text(page, '.nth')));
});

screen('settings, trouble and what it did', async ({ open, ok }) => {
  const page = await open('plugins/watch/settings', still);
  const far = group(page, 'How far it may go').getByRole('button');
  ok('it starts at only telling', (await far.first().getAttribute('aria-pressed')) === 'true');
  await far.nth(1).click();
  ok('a press changes it', (await far.nth(1).getAttribute('aria-pressed')) === 'true' && /How far it may go: Ask/.test(await said(page)));
  await go(page, 'plugins/audit/settings');
  ok('one without any', /audit has nothing to set/.test(await panel(page).innerText()));
  await part(page, 'Activity').click();
  ok('it says why it stopped', /The archive said no 5 times/.test(await panel(page).innerText()));
  await page.getByRole('button', { name: 'Try it again' }).click();
  ok('and carries on', /audit tried again, and carries on/.test(await said(page)) && /Tried again, and it worked/.test(await panel(page).innerText()));
  ok('then there is nothing to press', !(await page.getByRole('button', { name: 'Try it again' }).count()) && /Nothing waits for you/.test(await panel(page).innerText()));
});

screen('the command for the next build', async ({ open, ok }) => {
  const init = () => {
    window.copied = [];
    window.mayCopy = true;
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText: (words) => (window.mayCopy ? Promise.resolve(window.copied.push(words)) : Promise.reject(new Error('no'))) },
    });
  };
  const page = await open('plugins/geo', { ...still, init });
  const command = page.locator('.pcm pre');
  ok('how to put one back', (await command.innerText()).trim() === 'lotaki build --with geo' && /You can still read its tables/.test(await panel(page).innerText()));
  const copy = page.getByRole('button', { name: 'Copy the command' });
  await copy.click();
  await settle(page, 60);
  ok('a press copies it', (await page.evaluate(() => window.copied[0])) === 'lotaki build --with geo' && /Copied/.test(await said(page)));
  await page.getByRole('link', { name: 'Add a plugin' }).click();
  ok('adding one says how', at(page) === 'plugins/add' && (await command.innerText()).trim() === 'lotaki build --with <crate>', await command.innerText());
  await page.getByLabel('Name of the crate').fill('My Crate; rm');
  ok('only what a crate can be called', (await command.innerText()).trim() === 'lotaki build --with mycraterm', await command.innerText());
  await page.evaluate(() => (window.mayCopy = false));
  await copy.click();
  await settle(page, 60);
  ok('a browser that says no', /didn't let me copy it/.test(await said(page)), await said(page));
});

test('the example server refuses by itself', async () => {
  const seen = [];
  const plugins = enginePlugins()({ need: (right) => seen.push(right), changed: () => seen.push('changed') });
  await assert.rejects(plugins.retry('nothing'), /There's no plugin called nothing/);
  await assert.rejects(plugins.retry('search'), /search hasn't stopped/);
  await assert.rejects(plugins.set('watch', 'nothing', 0), /watch has no such setting/);
  await assert.rejects(plugins.set('watch', 'most', 9), /watch has no such setting/);
  assert.deepEqual(seen, ['server', 'server', 'server', 'server']);
});
