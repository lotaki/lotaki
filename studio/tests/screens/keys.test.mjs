// The Keys screen.
import assert from 'node:assert/strict';
import { studios } from '../lib.mjs';

const { look, atEveryWidth } = studios('standard');

look('a tenant without keys', 'standard', '/keys/#Initech', async (ui) => {
  await ui.says(ui.page.locator('.emp'), 'Nothing can connect yet.');
});

look('an address you may not open is refused in words', 'standard', '/keys/#Globex', async (ui) => {
  await ui.says(ui.page.locator('.crash'), "You can't open this in Globex.");
});

look('a key can be revoked and brought back, and Studio says so for a while', 'standard', '/keys/#Acme', async (ui) => {
  const { page } = ui;
  const row = page.getByRole('row', { name: /billing/ });
  await row.getByRole('button', { name: 'Revoke billing' }).click();
  await ui.says(ui.said, 'billing is revoked.');
  await ui.says(row, 'Revoked');
  await row.getByRole('button', { name: 'Undo billing' }).click();
  await ui.says(ui.said, 'billing works again.');
  await page.waitForFunction(() => !document.querySelector('[role=status]').textContent, null, { timeout: 8000 });
});

look('a page is only fetched when you open it', 'standard', '/tables/#Acme', async (ui) => {
  const { page } = ui;
  await page.getByRole('grid').waitFor();
  const got = [];
  page.on('response', async (r) => r.url().endsWith('.js') && got.push(await r.text()));
  const loaded = await page.evaluate(() =>
    Promise.all(
      performance.getEntriesByType('resource').filter((r) => /\.js$/.test(r.name)).map((r) => fetch(r.name).then((f) => f.text())),
    ),
  );
  // these are only in the page. Its name and the words after it are there from the start
  const words = 'Nothing can connect yet.';
  assert.equal(loaded.some((code) => code.includes(words)), false);
  got.length = 0;
  await ui.link('Keys').click();
  await ui.says(ui.heading, 'Keys.');
  assert.equal(got.some((code) => code.includes(words)), true);
});

atEveryWidth('standard', '/keys/#Acme');
atEveryWidth('standard', '/keys/#Globex');
