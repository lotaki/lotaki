// The Tables screen: its addresses, and what another tenant has.
import assert from 'node:assert/strict';
import { studios } from '../lib.mjs';
import { settle } from './help.mjs';

const { look, atEveryWidth } = studios('standard');

look('a page has its own address, and back and forward work', 'standard', '/', async (ui) => {
  const { page } = ui;
  await ui.says(ui.heading, 'Tables. 30 tables in Acme.');
  assert.equal(await page.title(), 'Tables | Lotaki Studio');
  const list = page.getByRole('group', { name: 'Tables' });
  await list.getByRole('button', { name: /^Invoices/ }).click();
  await ui.says(page.locator('.grd td'), 'Overdue');
  await list.getByRole('button', { name: /^Tickets/ }).click();
  await page.getByRole('gridcell', { name: '1042', exact: true }).click();
  const row = page.getByRole('region', { name: 'Ticket 1042' });
  await row.waitFor();
  assert.equal(await ui.at(), '/tables/#Acme/ticket/1042');
  // the same place again isn't another step back
  await ui.menu.getByRole('link', { name: 'Tables' }).waitFor();
  await ui.menu.getByRole('link', { name: 'Keys' }).click();
  await ui.says(ui.heading, 'Keys.');
  assert.equal(await page.title(), 'Keys | Lotaki Studio');
  assert.equal(await ui.focus(), 'main');
  await page.goBack();
  await row.waitFor();
  await page.goForward();
  await ui.says(ui.heading, 'Keys.');
  // a click with a key held is the browser's, so it opens a tab
  const [tab] = await Promise.all([
    page.context().waitForEvent('page'),
    ui.link('Settings').click({ modifiers: ['ControlOrMeta'] }),
  ]);
  await tab.waitForURL('**/settings/#Acme');
  await ui.says(ui.heading, 'Keys.');
});

look('an address can lead nowhere, and Studio says why', 'standard', '/tables/#Umbrella', async (ui) => {
  const { page } = ui;
  await ui.says(ui.heading, 'Not yours to open.');
  await ui.says(page.locator('.crash'), 'for the tenant Umbrella');
  await page.goto('/tables/#Acme/nothing');
  await ui.says(page.locator('.emp'), "There's no table called nothing here.");
  await page.goto('/tables/#Acme/%E0%A4%A');
  await ui.says(page.locator('.emp'), "There's no table called %E0%A4%A here.");
  await page.goto('/tables/#Initech');
  await ui.says(page.locator('.emp'), 'Nothing in Initech yet.');
});

look('another tenant has other rows and other rights', 'standard', '/tables/#Acme/customer', async (ui) => {
  const { page } = ui;
  const list = ui.scope('Tenant');
  await list.click();
  await ui.button(/^Acme$/).click();
  assert.equal(await ui.at(), '/tables/#Acme/customer');
  await list.click();
  await page.keyboard.press('Escape');
  assert.equal(await page.locator('.scp[open]').count(), 0);
  // with nothing open, Escape does nothing
  await page.keyboard.press('Escape');
  await list.click();
  await page.locator('.gf .lsn').click();
  assert.equal(await page.locator('.scp[open]').count(), 0);
  await list.click();
  await ui.button('Globex').click();
  await ui.says(ui.heading, 'in Globex');
  // its first table opens in a tab, and the address says so. The one you had open in Acme stays there
  await page.waitForURL('**/tables/#Globex/ticket');
  // the menu leaves out what you may not open
  assert.equal(await ui.menu.getByRole('link', { name: 'Keys' }).count(), 0);
});

/** The list of tables comes and goes with the width, which takes it a moment. */
const settled = async ({ page }, note, width) => {
  await settle(page, 100);
  await note(width);
};
atEveryWidth('standard', '/tables/#Acme/customer', settled);
atEveryWidth('standard', '/tables/#Initech', settled);
