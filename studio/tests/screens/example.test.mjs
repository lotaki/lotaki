// The example edition: what a variant can do without touching anything outside its folder.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { COVER, studios } from '../lib.mjs';
import { settle } from './help.mjs';

const { look, atEveryWidth } = studios('example');

look('it adds a page with data of its own', 'example', '/note/#Acme', async (ui) => {
  const { page } = ui;
  await ui.says(page.locator('.logo'), 'Example Studio');
  assert.equal(await page.title(), 'Example page | Example Studio');
  await page.getByLabel('A note for this tenant').fill('Call them back');
  await ui.button('Save').click();
  await ui.says(ui.said, 'The note is saved.');
  // another tenant has another note
  await ui.scope('Tenant').click();
  await ui.button('Globex').click();
  await ui.says(ui.scope('Tenant'), 'Globex');
  assert.equal(await page.getByLabel('A note for this tenant').inputValue(), '');
  await page.goBack();
  await page.locator('#note[value="Call them back"]').waitFor();
  await page.keyboard.press('Control+k');
  await ui.field.fill('clear');
  await ui.button(/Clear the example note/).click();
  await ui.says(ui.said, 'The note is empty.');
  await page.locator('#note[value=""]').waitFor();
});

look('it adds a box to the tables, and shows dates its own way', 'example', '/tables/#Acme/customer', async (ui) => {
  const { page } = ui;
  const box = page.getByRole('region', { name: 'Example panel' });
  await page.locator('.kdp summary').click();
  await ui.says(box, 'is sealed.');
  await page.keyboard.press('Escape');
  await page.locator('td code', { hasText: /^\d{4}/ }).first().waitFor();
  assert.match(await page.locator('td code', { hasText: /^\d{4}/ }).first().textContent(), /^\d{4}-\d\d-\d\d$/);
  await page.goto('/tables/#Acme/manual');
  await page.locator('.kdp summary').click();
  await ui.says(box, 'none of them is sealed.');
  await page.keyboard.press('Escape');
  // with the plugin off, the box goes and the dates are as they were
  await ui.link('Settings').click();
  await ui.link('Pages').click();
  await page.getByRole('checkbox', { name: 'Example' }).uncheck();
  await ui.menu.getByRole('link', { name: 'Tables' }).click();
  await ui.says(page.locator('td'), /^\d+ [A-Z][a-z]+( \d{4})?$/);
  assert.equal(await box.count(), 0);
});

test('the standard build has none of its code', () => {
  const codeIn = (edition) => {
    const folder = path.join(COVER, edition, '_next/static/chunks');
    return readdirSync(folder)
      .filter((f) => f.endsWith('.js'))
      .map((f) => readFileSync(path.join(folder, f), 'utf8'))
      .join('\n');
  };
  for (const words of ['The example edition added this box', 'A note for this tenant', 'clear-note']) {
    assert.ok(codeIn('example').includes(words), words);
    assert.ok(!codeIn('standard').includes(words), words);
  }
});

atEveryWidth('example', '/note/#Acme');
atEveryWidth('example', '/tables/#Acme/ticket', async ({ page }, note, width) => {
  // the list of tables comes and goes with the width, which takes it a moment
  await settle(page, 100);
  await note(width);
});
