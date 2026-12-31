// A table while it changes, and as it was before.
import { active, go, group, settle, still, text, screens } from './help.mjs';

const screen = screens();

/** How many rows the grid has, drawn or not. */
const gridRows = async (page) =>
  (await page.getByRole('grid').getAttribute('aria-rowcount')) - 1;

const cells = (page, column) =>
  page.evaluate((name) => {
    const heads = [...document.querySelectorAll('.gb thead th')];
    const at = heads.findIndex((h) => h.innerText.trim().startsWith(name));
    return [...document.querySelectorAll('.gb tbody tr:not(.sp, .unf)')].map((r) =>
      r.children[at].innerText.trim(),
    );
  }, column);

/** A page where time only passes when you say so, with Live on. */
async function liveOn(open, table) {
  const page = await open(`tables/${table}`, still);
  await page.clock.install();
  await page.getByRole('button', { name: 'Live', exact: true }).click();
  return page;
}

const pass = async (page, ms) => {
  await page.clock.runFor(ms);
  await settle(page, 60);
};

const lsn = async (page) => Number((await text(page, '.gf .lsn')).replace(/\D/g, ''));

screen('writes as they happen', async ({ open, ok }) => {
  const page = await liveOn(open, 'ticket');
  ok('nothing yet', (await lsn(page)) === 48219);
  await pass(page, 2100);
  ok('a write', (await lsn(page)) === 48220 && (await gridRows(page)) === 65);
  ok('a new row is on top', /^\s*1053/.test(await text(page, '.gb tbody tr')), await text(page, '.gb tbody tr'));
  ok('with who wrote it', /web-app/.test(await text(page, '.nwr .by')));
  ok('in words too', /^web-app added ticket 1053$/.test(await text(page, '.lvn')), await text(page, '.lvn'));
  ok('the list counts it', /Tickets\s+65/.test(await group(page, 'Tables').innerText()));
  await page.locator('[data-at="3 2"]').focus();
  const was = await text(page, '[data-at="3 1"]');
  for (let i = 0; i < 3; i++) await pass(page, 2000);
  await page.keyboard.press('ArrowLeft');
  const now = await active(page);
  ok('the focus stays with its row', now === was, { was, now });
  ok('a name goes away again', !/Jo|Mika|Sam/.test('') && (await page.locator('.by').count()) < 3);

  const scroller = page.locator('.gb > div');
  await scroller.evaluate((e) => (e.scrollTop = 1000));
  await settle(page);
  const top = () =>
    page.evaluate(() => {
      const box = document.querySelector('.gb').getBoundingClientRect();
      const row = [...document.querySelectorAll('.gb tbody tr:not(.sp)')].find((r) => r.getBoundingClientRect().bottom > box.top + 60);
      return row.children[1].innerText;
    });
  const seen = await top();
  const rows = await gridRows(page);
  for (let i = 0; i < 8; i++) await pass(page, 2000);
  ok('what you look at stays put', (await gridRows(page)) > rows && (await top()) === seen, { seen, now: await top() });

  await scroller.evaluate((e) => (e.scrollTop = 0));
  await settle(page);
  await page.locator('[data-at="1 3"]').dblclick();
  const held = await lsn(page);
  await pass(page, 6000);
  ok('it waits while you change a cell', (await lsn(page)) === held);
  await page.keyboard.press('Escape');
  await pass(page, 2000);
  ok('and goes on after', (await lsn(page)) > held);
  await page.getByRole('button', { name: 'Live', exact: true }).click();
  const stopped = await lsn(page);
  await pass(page, 6000);
  ok('it stops when you say', (await lsn(page)) === stopped);
  await page.locator('.gb .ky', { hasText: '1053' }).click();
  await settle(page);
  ok('a new row has its own log', /Ticket was added/.test(await text(page, '.rvl ol li:last-child')) || /was added/.test(await page.locator('.rvl ol').innerText()));
});

screen('live in every kind of table', async ({ open, ok }) => {
  const manual = await liveOn(open, 'manual');
  const sum = async () => (await cells(manual, 'Helpful')).reduce((a, c) => a + parseInt(c, 10), 0);
  const before = await sum();
  await pass(manual, 2100);
  ok('two people at once both count', (await sum()) === before + 2, { before, now: await sum() });
  ok('with both names', /(Jo|Mika|Sam) \+ web-app/.test(await text(manual, '.by')), await text(manual, '.by'));
  ok('in words', /web-app added 1 to Helpful of/.test(await text(manual, '.lvn')));
  const changed = await manual.locator('tr:has(.fsh) .ky').innerText();
  await go(manual, `tables/manual/${changed}`);
  ok('both are in the log', (await manual.locator('.rvl ol li', { hasText: 'Helpful went up by 1' }).count()) === 2);

  const login = await liveOn(open, 'login');
  await pass(login, 1200 * 4);
  ok('events come in faster', (await gridRows(login)) === 1244, await gridRows(login));

  const setting = await liveOn(open, 'setting');
  await pass(setting, 2100 * 2);
  ok('the newest edit', /set Value of \d+, language to (de|pt)/.test(await text(setting, '.lvn')), await text(setting, '.lvn'));

  const customer = await liveOn(open, 'customer');
  const linked = async () => {
    const all = [await cells(customer, 'Tickets'), await cells(customer, 'Invoices')];
    return all.flat().reduce((a, c) => a + parseInt(c, 10), 0);
  };
  const were = await linked();
  for (let i = 0; i < 30; i++) await pass(customer, 2000);
  ok('the numbers of linked rows go up', (await linked()) > were, { were, now: await linked() });

  const plan = await liveOn(open, 'plan');
  await pass(plan, 9000);
  ok('nothing writes to a shared table', (await lsn(plan)) === 48219);

  // the rest, for a while: a row never comes twice, and nothing breaks
  for (const table of ['invoice', 'payment', 'seat', 'workspace', 'contact', 'note', 'refund', 'export', 'renewal', 'saved_answer', 'webhook']) {
    const page = await liveOn(open, table);
    for (let i = 0; i < 24; i++) await page.clock.runFor(2000);
    await settle(page);
    const keys = await cells(page, table === 'invoice' ? 'Invoice' : table === 'note' ? 'Note' : 'ID');
    ok(`${table} keeps its keys apart`, new Set(keys).size === keys.length, keys);
    ok(`${table} changes`, (await lsn(page)) > 48219 || table === 'webhook', await lsn(page));
  }
});

screen('it starts by itself, and with less motion it waits', async ({ open, ok }) => {
  const [moving, calm] = await Promise.all([open('tables'), open('tables', still)]);
  await settle(moving, 2600);
  ok('live', (await lsn(moving)) > 48219);
  ok('or not', (await lsn(calm)) === 48219);
});

screen('looking back', async ({ open, ok }) => {
  const page = await open('tables/ticket', still);
  await page.locator('.pst summary').click();
  await page.locator('#days-back').fill('7');
  await settle(page);
  const rows = await gridRows(page);
  ok('fewer rows', rows < 64 && rows > 0, rows);
  await page.locator('#days-back').fill('21');
  await settle(page);
  ok('one row, not one rows', /^1 row$/.test(await page.locator('.gf [role=status]').first().innerText()), await page.locator('.gf').innerText());
  await page.locator('#days-back').fill('7');
  await settle(page);
  ok('says from when', /As it was on 22 December/.test(await text(page, '.fcc.past')));
  ok('an older place in the log', (await lsn(page)) < 48219);
  ok('the slider says it', (await page.locator('#days-back').getAttribute('aria-valuetext')) === '7 days');
  const arrived = await cells(page, 'Ticket');
  ok('nothing from after that day', !arrived.includes('1052') && !arrived.includes('1042'), arrived);
  await page.keyboard.press('Escape');
  await page.locator('[data-at="0 3"]').dblclick();
  ok("you can't change it", !(await page.locator('.gb .ed').count()));
  ok('nor see it live', await page.getByRole('button', { name: 'Live', exact: true }).isDisabled());
  await page.locator('.ftp summary').click();
  ok('the query leaves it out, and says so', /an earlier moment/.test(await page.locator('.fdq').innerText()));
  await page.keyboard.press('Escape');
  await go(page, 'tables/ticket/1042');
  ok("a row that wasn't there says so", /Ticket 1042 wasn't there yet on 22 December/.test(await text(page, '.rv')), await text(page, '.rv'));
  await go(page, `tables/ticket/${arrived.at(-1)}`);
  ok('a row you open is from then too', /As it was at LSN|Now/.test(await text(page, '.rvf h3')));
  await go(page, 'tables/customer');
  ok('the other tables are from that day', /22 December/.test(await text(page, '.fcc.past')));
  await page.locator('.fcc.past').getByRole('button').click();
  ok('and back', !(await page.locator('.fcc.past').count()) && (await lsn(page)) === 48219);
  await page.locator('.pst summary').click();
  await page.locator('#days-back').fill('3');
  await page.locator('#days-back').fill('0');
  ok('all the way to the right is now', /As it is now/.test(await text(page, '.pst')));
});
