// The filter of a table, and its menus.
import { active, at, choose, focused, go, settle, still, text, screens } from './help.mjs';

const screen = screens();

/** How many rows the grid has, drawn or not. */
const gridRows = async (page) =>
  (await page.getByRole('grid').getAttribute('aria-rowcount')) - 1;

/** Ticks a choice in the menu of its column, and says what the choice looked like. */
async function tick(page, column, choice) {
  await page.getByRole('button', { name: `Filter by ${column}` }).click();
  const item = page.getByRole('menuitemcheckbox', { name: new RegExp(`^${choice}\\s*\\d`) });
  await item.click();
  const said = await item.innerText();
  await page.keyboard.press('Escape');
  return said;
}

const panel = (page) => page.locator('.fpn');

/** Fills in one condition, the first unless you say which, and gives the number of rows that match. */
async function where(page, path, op, values = [], at = 0) {
  const row = panel(page).locator('.fru').nth(at);
  await choose(row.locator('.slt').first(), path);
  await choose(row.locator('.slt').nth(1), op);
  const fields = row.locator('.fvs > :is(input, .slt)');
  for (const [i, v] of values.entries()) {
    const choice = row.locator('.fch', { hasText: v });
    if (await choice.count()) await choice.first().click();
    else if ((await fields.nth(i).evaluate((e) => e.tagName)) === 'BUTTON')
      await choose(fields.nth(i), v);
    else await fields.nth(i).fill(v);
  }
  return gridRows(page);
}

const withPanel = async (open, table) => {
  const page = await open(`tables/${table}`, still);
  await page.locator('.ftp summary').click();
  await panel(page).getByRole('button', { name: 'Add a condition' }).click();
  return page;
};

/** How the conditions in the filter, or in its group, go together. */
const goTogether = (box, how) =>
  choose(box.getByRole('button', { name: 'How these go together' }).first(), how);

const query = (page) => page.locator('.fdq pre').innerText();

const cells = (page, column) =>
  page.evaluate((name) => {
    const heads = [...document.querySelectorAll('.gb thead th')];
    const at = heads.findIndex((h) => h.innerText.trim().startsWith(name));
    return [...document.querySelectorAll('.gb tbody tr:not(.sp, .unf)')].map((r) =>
      r.children[at].innerText.trim(),
    );
  }, column);

const lsn = async (page) => Number((await text(page, '.gf .lsn')).replace(/\D/g, ''));

const editor = (page) => page.getByLabel('The query');

const answer = (page) => text(page, '.pnh [role=status]');

screen('a condition on every kind of column', async ({ open, ok }) => {
  const page = await withPanel(open, 'invoice');
  ok('an unfinished one changes nothing', (await gridRows(page)) === 96);
  ok('and is not counted', (await page.locator('.ftp summary').innerText()).trim() === '');
  ok('it has the focus', await focused(page, '[data-rule] .slt'));
  const n = (...rule) => where(page, ...rule);
  const over = await n('amount', 'over', ['900']);
  ok('over', over > 0 && over < 96, over);
  ok('the button says how many there are', /1/.test(await page.locator('.ftp summary').innerText()));
  ok('at most is the rest', over + (await n('amount', 'most', ['900'])) === 96);
  const least = await n('amount', 'least', ['1240']);
  ok('at least and under', least + (await n('amount', 'under', ['1240'])) === 96, least);
  ok('at least has the value too', least > (await n('amount', 'over', ['1240'])));
  const is = await n('amount', 'is', ['1240']);
  ok('is and is not', is > 0 && is + (await n('amount', 'not', ['1240'])) === 96, is);
  await n('amount', 'is', ['100']);
  const between = await n('amount', 'between', ['', '500']);
  ok('half of a between is not a condition yet', between === 96, between);
  const some = await n('amount', 'between', ['100', '500']);
  const amounts = (await cells(page, 'Amount')).map((a) => Number(a.replace(/[$,]/g, '')));
  ok('between', some < 96 && amounts.every((a) => a >= 100 && a <= 500), amounts);
  ok(
    'the query says the same',
    (await query(page)) === 'source invoice\n| where (amount >= 100 and amount <= 500)',
    await query(page),
  );

  const any = await n('status', 'in', ['Overdue', 'Paid twice']);
  ok('any of', any + (await n('status', 'out', ['Overdue', 'Paid twice'])) === 96, any);
  ok(
    'choices are written the way the schema does',
    (await query(page)) === 'source invoice\n| where status not_in ("overdue", "paid_twice")',
    await query(page),
  );
  const week = await n('issued', 'last', []);
  ok('the last days start at 7', week === 14, week);
  ok('and today is one of them', (await n('issued', 'last', ['1'])) === 2);
  ok('in the query it is a day', /issued > "2026-12-28"/.test(await query(page)), await query(page));
  const after = await n('issued', 'after', ['2026-12-20']);
  const on = await n('issued', 'is', ['2026-12-20']);
  const before = await n('issued', 'before', ['2026-12-20']);
  ok('days', on === 2 && after + on + before === 96, { after, on, before });
  ok('or a stretch of them', (await n('issued', 'between', ['2026-12-20', '2026-12-21'])) === 4);
  const link = await n('customer', 'is', ['14']);
  ok('a link', link > 0 && (await cells(page, 'Customer')).every((c) => c === 'Northwind'), link);
  ok('and the other ones', link + (await n('customer', 'not', ['14'])) === 96);
  ok('an ID', (await n('key', 'is', ['INV-2207'])) === 1);
  ok('in quotes', (await query(page)) === 'source invoice\n| where id == "INV-2207"', await query(page));
  await n('key', 'ends', ['07']);
  ok('its end', (await cells(page, 'Invoice')).every((c) => /07$/.test(c)));
  ok('sealed ones are not in the list', !/Card/.test(await panel(page).innerText()));

  const tickets = await withPanel(open, 'ticket');
  const t = (...rule) => where(tickets, ...rule);
  const none = await t('topic', 'empty');
  ok('empty', none > 0 && none + (await t('topic', 'filled')) === 64, none);
  ok('null in the query', /topic is not null/.test(await query(tickets)));
  const billing = await t('topic', 'in', ['billing']);
  const others = await t('topic', 'out', ['billing']);
  ok('a comparison leaves out the empty ones, like DQL', billing + others + none === 64, {
    billing,
    others,
    none,
  });
  const text = await t('subject', 'has', ['CARD']);
  ok('words, whatever the capitals', text > 0 && (await cells(tickets, 'Subject')).every((c) => /card/i.test(c)));
  ok('the start', (await t('subject', 'starts', ['change'])) === text);
  ok('exactly', (await t('subject', 'is', ['change'])) === 0);
  const id = await t('key', 'is', ['1042']);
  ok('a number has no quotes', id === 1 && /id == 1042/.test(await query(tickets)));

  const manuals = await withPanel(open, 'manual');
  ok('a set', (await where(manuals, 'tags', 'has', ['refunds'])) === 1);
  ok('is an expression', (await query(manuals)) === 'source manual\n| where `"refunds" in tags`');
  ok('a counter', (await where(manuals, 'helpful', 'over', ['0'])) === 9);
});

screen('a list to pick from', async ({ open, ok }) => {
  const page = await withPanel(open, 'ticket');
  const list = page.locator('.pkr');
  const options = list.getByRole('option');
  const spot = () => list.locator('.at > span').innerText();
  const button = (i) => panel(page).locator('.fru > .slt, .fvs > .slt').nth(i);
  const press = async (...keys) => {
    for (const key of keys) await page.keyboard.press(key);
    await settle(page, 80);
  };
  await button(0).click();
  ok('the search field has the focus', await focused(page, '.pks'));
  ok('it is at the one you have', (await spot()) === 'Subject', await spot());
  ok('columns have groups', (await list.locator('h3').allInnerTexts()).join() === 'Tickets,The customer it links to,Rows that link to it', await list.locator('h3').allInnerTexts());
  await page.keyboard.type('plan');
  ok('finds', (await options.count()) === 1 && /1 of/.test(await list.getByRole('status').innerText()), await options.allInnerTexts());
  await press('Enter');
  ok("Enter picks, and it's closed", !(await list.count()) && /Customer's plan/.test(await button(0).innerText()));
  ok('the focus is on the button', (await focused(page, '.fru > .slt')) === true);

  await press('ArrowDown');
  await page.keyboard.type('zzz');
  ok('nothing', /Nothing matches "zzz"/.test(await list.innerText()));
  await press('Enter');
  ok('and nothing to pick', (await list.count()) === 1);
  await press('Escape');
  ok('Escape only closes the list', !(await list.count()) && (await panel(page).count()) === 1);
  await choose(button(0), 'customer');

  await button(2).click();
  ok('a page of 30', (await options.count()) === 30);
  ok('says how many there are', /30 of 42/.test(await list.getByRole('status').innerText()), await list.getByRole('status').innerText());
  await list.locator('.pkl > div').evaluate((e) => (e.scrollTop = e.scrollHeight));
  await settle(page);
  ok('scrolling gets the next', (await options.count()) === 42);
  await press('Escape');
  await button(2).click();
  for (let i = 0; i < 5; i++) await press('PageDown');
  ok('so do the keys', (await options.count()) === 42);
  const seen = () =>
    list.locator('.at').evaluate((e) => {
      const { top, bottom } = e.getBoundingClientRect();
      const box = e.closest('.pkl').getBoundingClientRect();
      return top >= box.top - 1 && bottom <= box.bottom + 1;
    });
  ok('and it stays in view', await seen());
  await press('PageUp', 'ArrowUp', 'ArrowDown');
  ok('both ways', await seen());
  await page.keyboard.type('14');
  ok('you can look for the key', /Northwind/.test(await options.first().innerText()));
  await press('Enter');
  ok('it is in the condition', (await gridRows(page)) === 5 && /Northwind/.test(await button(2).innerText()));

  // a short list has no field, and letters jump
  await button(1).click();
  ok('no field for a few', !(await list.locator('input').count()) && (await focused(page, '.pkl')));
  await press('i');
  const first = await spot();
  await press('i');
  ok('a letter goes to the next', first !== (await spot()), { first, now: await spot() });
  await press('x');
  ok('one that starts nothing goes to the top', (await spot()) === 'is', await spot());
  await press('ArrowDown', 'Space');
  ok('Space picks', /isn't/.test(await button(1).innerText()), await button(1).innerText());
  await button(1).click();
  await button(1).click();
  ok('its button closes it', !(await list.count()));
  await button(1).click();
  await panel(page).getByRole('button', { name: 'Add a group' }).click();
  ok('so does a press next to it', !(await list.count()));
  await press('Shift+Tab', 'ArrowUp');
  const inside = async () => {
    const box = await list.boundingBox();
    return box.x >= 0 && box.y >= 0 && box.x + box.width <= 1440 && box.y + box.height <= 900;
  };
  await page.keyboard.press('Escape');
  await button(0).focus();
  await press('ArrowUp');
  ok('the up arrow opens it too', (await list.count()) === 1);
  await press('Tab');
  ok('Tab goes on', !(await list.count()) && !(await focused(page, '.gb')));

  // near the bottom it opens upwards
  await page.keyboard.press('Escape');
  await settle(page);
  await page.locator('[data-at="11 3"]').dblclick();
  await settle(page);
  ok('near the bottom it opens upwards', await inside(), await list.boundingBox());
  await page.locator('.gf .lsn').click();
  ok('and closing it changes nothing', !(await page.locator('.gb .ed').count()) && (await lsn(page)) === 48219);
  await page.locator('[data-at="1 3"]').dblclick();
  await settle(page);
  await press('Enter');
  ok('nor does picking the same', !(await page.locator('.gb .ed').count()) && (await lsn(page)) === 48219);
});

screen('conditions on linked rows, and groups', async ({ open, ok }) => {
  const page = await withPanel(open, 'invoice');
  const total = async () => gridRows(page);
  const big = await where(page, 'amount', 'over', ['500']);
  await panel(page).getByRole('button', { name: 'Add a group' }).click();
  const inside = panel(page).locator('.frw.grp');
  ok('a group starts with a condition', await focused(page, '.frw.grp [data-rule] .slt'));
  ok('that does nothing yet', (await total()) === big);
  const business = await where(page, 'customer>plan', 'in', ['Business'], 1);
  ok('the plan of the customer', business > 0 && business < big, business);
  ok(
    'is left out of the query, which says so',
    (await query(page)) === 'source invoice\n| where amount > 500' &&
      /isn't settled yet: Customer's plan/.test(await page.locator('.fdq').innerText()),
    await page.locator('.fdq').innerText(),
  );
  await inside.getByRole('button', { name: 'Add a condition' }).click();
  const either = await where(page, 'status', 'in', ['Overdue'], 2);
  ok('any of them', either >= business && either <= big, either);
  ok('a part that is missing takes the whole "any" along', !/overdue/.test(await query(page)));
  await goTogether(inside.locator('.fgr'), 'and');
  const both = await total();
  ok('all of them', both <= business, both);
  ok('then the rest is still true', /amount > 500\n {4}and status == "overdue"/.test(await query(page)));
  await where(page, 'amount', 'under', ['100'], 1);
  await goTogether(inside.locator('.fgr'), 'or');
  ok(
    'brackets',
    (await query(page)) ===
      'source invoice\n| where amount > 500\n    and (amount < 100 or status == "overdue")',
    await query(page),
  );
  await goTogether(panel(page), 'or');
  ok('any on the outside', /500\n {4}or \(/.test(await query(page)), await query(page));
  const chips = page.locator('.fc .fcc');
  const wide = await total();
  ok(
    'the line under the grid says what',
    (await chips.count()) === 1 && /3 conditions, any of them/.test(await text(page, '.fcc')),
    await chips.allInnerTexts(),
  );
  await panel(page).getByRole('group', { name: 'Status' }).getByRole('button', { name: /^Paid \d/ }).click();
  const paid = await total();
  ok('a tick goes on top of that', paid < wide && (await chips.count()) === 2, { paid, wide });
  ok(
    'also in the query',
    /where status == "paid"\n {4}and \(amount > 500 or \(/.test(await query(page)),
    await query(page),
  );
  await chips.first().getByRole('button').click();
  ok('you can take it off again', (await total()) === wide, await total());
  // a press outside closes it
  ok('the panel is closed', !(await panel(page).count()));
  await page.locator('.ftp summary').click();
  await panel(page).getByRole('button', { name: 'Clear' }).click();
  ok('Clear takes the rest', (await total()) === 96 && !(await chips.count()) && (await focused(page, '.fadd')));
  ok('and goes away itself', !(await panel(page).getByRole('button', { name: 'Clear' }).count()));

  await panel(page).getByRole('button', { name: 'Add a group' }).click();
  await panel(page).getByRole('button', { name: 'Remove these conditions' }).click();
  ok('a group goes', !(await inside.count()) && (await focused(page, '.fadd')));
  await panel(page).getByRole('button', { name: 'Add a condition' }).click();
  await where(page, 'payment.invoice', 'over', ['3']);
  ok('how many rows link to it', (await cells(page, 'Payments')).every((c) => Number(c) > 3));
  await panel(page).getByRole('button', { name: /^Remove the condition/ }).click();
  ok('a condition goes', !(await panel(page).locator('.fru').count()));
  const sort = async () => {
    await page.locator('.gb thead').getByRole('button', { name: /^Amount/ }).click();
    await page.locator('.ftp summary').click();
  };
  await page.keyboard.press('Escape');
  await sort();
  ok('sorting is in the query', /\| sort amount$/.test(await query(page)), await query(page));
  await page.keyboard.press('Escape');
  await sort();
  ok('both ways', /\| sort amount desc$/.test(await query(page)));
  await page.keyboard.press('Escape');
  await page.getByLabel('Search rows').fill('north');
  await page.locator('.ftp summary').click();
  ok('the search field is not', /search field/.test(await page.locator('.fdq').innerText()));
});

screen('copying the query', async ({ open, ok }) => {
  const page = await open('tables/invoice', {
    ...still,
    permissions: ['clipboard-read', 'clipboard-write'],
  });
  await page.locator('.ftp summary').click();
  await page.getByRole('button', { name: 'Copy the query' }).click();
  await page.getByRole('button', { name: 'Copied the query' }).waitFor();
  ok('it is on the clipboard', (await page.evaluate(() => navigator.clipboard.readText())) === 'source invoice');
  await page.evaluate(() => (navigator.clipboard.writeText = () => Promise.reject(new Error('no'))));
  await page.getByRole('button', { name: 'Copied the query' }).click();
  await settle(page);
  ok('it says when it may not', /didn't allow/.test(await text(page, '.said')));
  await page.getByRole('checkbox', { name: 'Pick INV-2275' }).check();
  await page.getByRole('button', { name: 'Copy as JSON' }).click();
  await settle(page);
  ok('nor do the rows', !(await page.getByRole('button', { name: 'Copied', exact: true }).count()));
  await page.getByRole('button', { name: 'Pick none' }).click();
  ok('pick none', /96 rows/.test(await text(page, '.gf')));
  await page.locator('.ftp summary').click();
  const top = () => page.locator('.gb').evaluate((e) => e.getBoundingClientRect().top);
  const grid = await top();
  for (let i = 0; i < 16; i++)
    await panel(page).getByRole('button', { name: 'Add a condition' }).click();
  ok('the grid stays where it is, however many there are', (await top()) === grid);
  const box = await page.locator('.ftp > .sbx').boundingBox();
  ok('and it scrolls in itself', box.y + box.height < 900 && (await page.locator('.ftp > .sbx').getAttribute('data-more')).includes('up'), box);
  await page.keyboard.press('Escape');
  await settle(page);
  ok('Escape closes it', !(await panel(page).count()) && (await focused(page, '.ftp summary')));
});

screen('the choices in a column', async ({ open, ok }) => {
  const page = await open('tables/ticket', still);
  const split = page.getByRole('button', { name: 'Filter by Status' });
  const parts = () => split.locator('i').evaluateAll((all) => all.map((i) => i.offsetWidth));
  const [open1, , waiting, solved] = await parts();
  ok('its header shows how they are split', solved > waiting && waiting > open1, await parts());
  await split.click();
  const item = (name) => page.getByRole('menuitemcheckbox', { name });
  ok('the first has the focus', /^New/.test(await active(page)), await active(page));
  await item(/^Open/).click();
  const one = await gridRows(page);
  ok('one', one < 10 && (await item(/^Open/).getAttribute('aria-checked')) === 'true', one);
  await item(/^Waiting/).click();
  const two = await gridRows(page);
  ok('two, and the menu stays', two > one, two);
  ok('the counts are of all of them', /51/.test(await item(/^Solved/).innerText()));
  ok('the rest is dimmed', (await split.locator('.off').count()) === 3);
  await page.keyboard.press('Escape');
  ok('the focus goes back', await focused(page, '[data-column="status"]'));
  ok('said under the grid', /Status is Open or Waiting/.test(await text(page, '.fcc')));
  const topic = await tick(page, 'Topic', 'billing');
  ok('two columns together', (await gridRows(page)) < two && Number(topic.match(/\d+/)[0]) === (await gridRows(page)), topic);
  await page.getByRole('button', { name: 'Remove: Topic is billing' }).click();
  await tick(page, 'Status', 'Open');
  await tick(page, 'Status', 'Waiting');
  ok('none is all', (await gridRows(page)) === 64 && !(await page.locator('.fcc').count()));
  await page.getByLabel('Search rows').fill('zzz');
  ok('says what found nothing', /matches "zzz"\./.test(await text(page, '.gn0')));
  await tick(page, 'Status', 'Open');
  ok('with the filter', /"zzz" and your filter\./.test(await text(page, '.gn0')), await text(page, '.gn0'));
});

screen('the menu of a cell', async ({ open, ok }) => {
  const page = await open('tables/invoice', {
    ...still,
    permissions: ['clipboard-read', 'clipboard-write'],
  });
  const menu = page.getByRole('menu');
  const pick = (name) => menu.getByRole('menuitem', { name }).click();
  const on = (at) => page.locator(`[data-at="${at}"]`).click({ button: 'right' });
  const clip = () => page.evaluate(() => navigator.clipboard.readText());
  const spot = () => page.evaluate(() => document.activeElement.dataset.at);

  await on('2 3');
  ok('is about its row', (await menu.getAttribute('aria-label')) === `Invoice ${await text(page, '[data-at="2 1"]')}`);
  ok('it marks the cell', (await page.locator('.mnc').getAttribute('data-at')) === '2 3');
  ok('and has the focus', await focused(page, '.mnu'));
  const state = await text(page, '[data-at="2 3"]');
  await pick(`Status is ${state}`);
  ok('only rows like it', (await cells(page, 'Status')).every((c) => c === state));
  ok('the menu is gone, and the focus back', !(await menu.count()) && (await spot()) === '2 3', await spot());
  await on('2 3');
  await pick(`Status isn't ${state}`);
  ok('or the others: both is nothing', (await gridRows(page)) === 0);
  await page.getByRole('button', { name: 'Show every row' }).click();

  await on('1 5');
  await pick(/^Amount is over/);
  const over = await gridRows(page);
  ok('numbers', over < 96 && over > 0, over);
  await on('0 5');
  await pick(/^Amount is over/);
  ok('the same one again takes its place', (await page.locator('.fcc').count()) === 1);
  await page.locator('.fcc button').click();
  await on('1 2');
  const who = await text(page, '[data-at="1 2"]');
  await pick(`Customer isn't ${who}`);
  await on('1 2');
  await pick(/^Customer isn't/);
  ok("but you can leave out more than one", (await page.locator('.fcc').count()) === 2);
  ok('it is not there', !(await cells(page, 'Customer')).includes(who));
  await page.locator('.fcc button').first().click();
  await page.locator('.fcc button').first().click();

  // any of these, and one that always has to be true
  await page.locator('.ftp summary').click();
  await panel(page).getByRole('button', { name: 'Add a condition' }).click();
  await where(page, 'amount', 'under', ['300']);
  await panel(page).getByRole('button', { name: 'Add a condition' }).click();
  await where(page, 'amount', 'over', ['1000'], 1);
  await goTogether(panel(page), 'or');
  await page.keyboard.press('Escape');
  const either = await gridRows(page);
  await on('0 2');
  const name = await text(page, '[data-at="0 2"]');
  await pick(`Customer is ${name}`);
  const amounts = (await cells(page, 'Amount')).map((a) => Number(a.replace(/[$,]/g, '')));
  ok(
    'goes next to a group of "any"',
    (await gridRows(page)) < either &&
      amounts.every((a) => a < 300 || a > 1000) &&
      (await cells(page, 'Customer')).every((c) => c === name),
    amounts,
  );
  await go(page, 'tables/ticket');
  await go(page, 'tables/invoice');
  ok('a table keeps its filter', (await page.locator('.fcc').count()) === 2);
  while (await page.locator('.fcc').count()) await page.locator('.fcc button').first().click();

  await on('0 5');
  await pick('Copy the cell');
  await settle(page);
  ok('copies the cell', (await clip()) === (await text(page, '[data-at="0 5"]')), await clip());
  await on('0 5');
  await pick('Copy the row as JSON');
  await settle(page);
  const row = JSON.parse(await clip());
  ok('or the row', row.id === 'INV-2275' && !('card' in row), row);
  await on('0 5');
  await pick('Copy a link to it');
  await settle(page);
  ok('or a link', /^http.*\/tables\/#Acme\/invoice\/INV-2275$/.test(await clip()), await clip());
  await on('0 6');
  ok('what is sealed is not in it', !/Copy the cell|Only rows/.test(await menu.innerText()), await menu.innerText());
  await page.keyboard.press('Escape');

  await on('0 1');
  await pick('Pick it');
  ok('picks', /1 row picked/.test(await text(page, '.gf')));
  await on('0 0');
  ok('the box too', !/Only rows/.test(await menu.innerText()));
  await pick("Don't pick it");
  ok('and not', !/picked/.test(await text(page, '.gf')));

  await on('1 3');
  await pick('Change Status');
  ok('changes a cell', await focused(page, '.gb :is(.ed, .pkr)'));
  await page.locator('.gb .pkr').click({ button: 'right', position: { x: 20, y: 20 } });
  ok('a field keeps the menu of the browser', !(await menu.count()));
  await page.keyboard.press('Escape');

  await on('0 2');
  await pick(/^Go to/);
  await settle(page);
  ok('goes to a link', /^tables\/customer\/\d+$/.test(at(page)), at(page));
  await go(page, 'tables/customer');
  await page.locator('.gb > div').evaluate((e) => (e.scrollTop = 0));
  await page.locator('[data-at="4 4"]').waitFor();
  await on('4 4');
  await pick('Unfold them here');
  ok('unfolds', (await page.locator('.rel2').count()) === 1);
  await on('4 4');
  await pick('Fold them up');
  ok('and folds', !(await page.locator('.rel2').count()));
  await on('4 4');
  await pick('Open them in Tickets');
  await settle(page);
  ok('or goes there', /^tables\/ticket$/.test(at(page)) && (await gridRows(page)) === 3);
  await on('0 2');
  await pick('Open it');
  await settle(page);
  ok('opens the row, with the focus', (await focused(page, '.rv')) && /^tables\/ticket\/\d+$/.test(at(page)));

  await go(page, 'tables/manual');
  await on('0 4');
  await pick(/^Tags has billing/);
  ok('a tag', (await cells(page, 'Tags')).every((t) => /billing/.test(t)));
  await go(page, 'tables/customer');
  await page.locator('.gb > div').evaluate((e) => (e.scrollLeft = 600));
  await page.locator('tr').nth(3).locator('td').nth(8).click({ button: 'right' });
  await pick(/^Joined is after/);
  ok('a day', (await gridRows(page)) < 42);
});

screen('the menu with the keyboard, and where it opens', async ({ open, ok }) => {
  const page = await open('tables/ticket', still);
  const menu = page.getByRole('menu');
  const spot = () => page.evaluate(() => document.activeElement.dataset.at);
  await page.locator('[data-at="1 3"]').focus();
  await page.keyboard.press('Shift+F10');
  ok('Shift and F10', (await menu.count()) === 1);
  const names = await menu.locator('button > span').allInnerTexts();
  ok('the first', (await active(page)).startsWith(names[0]), await active(page));
  const press = async (key) => {
    await page.keyboard.press(key);
    return page.evaluate(() => document.activeElement.querySelector('span').innerText);
  };
  ok('down', (await press('ArrowDown')) === names[1]);
  ok('up, around the end', (await press('ArrowUp')) === names[0] && (await press('ArrowUp')) === names.at(-1));
  ok('and back around', (await press('ArrowDown')) === names[0]);
  ok('the last and the first', (await press('End')) === names.at(-1) && (await press('Home')) === names[0]);
  ok('a letter', (await press('c')) === 'Change Status' && (await press('c')) === 'Copy the cell');
  ok('one that starts nothing', (await press('x')) === 'Copy the cell');
  await page.keyboard.press('Tab');
  ok('Tab closes it', !(await menu.count()) && (await spot()) === '1 3', await spot());
  await page.keyboard.press('ContextMenu');
  ok('so there is a key for it', (await menu.count()) === 1);
  await page.keyboard.press('Home');
  await page.keyboard.press('Space');
  await settle(page);
  ok('Space does it', await focused(page, '.rv'));
  await page.keyboard.press('Escape');

  const inside = () =>
    menu.evaluate((e) => {
      const { left, top, right, bottom } = e.getBoundingClientRect();
      return left >= 0 && top >= 0 && right <= innerWidth && bottom <= innerHeight;
    });
  const box = await page.locator('.gb').boundingBox();
  await page.mouse.click(box.x + box.width - 4, box.y + box.height - 60, { button: 'right' });
  await page.locator('.gb tbody tr').nth(9).locator('td').nth(2).click({ button: 'right' });
  ok('it stays in the window', await inside());
  await menu.click({ button: 'right', position: { x: 20, y: 12 } });
  ok('it has no menu of its own', (await menu.count()) === 1);
  await menu.hover();
  await page.mouse.wheel(0, 100);
  await settle(page);
  ok('the wheel in it is fine', (await menu.count()) === 1);
  await page.mouse.move(box.x + 60, box.y + 80);
  await page.mouse.wheel(0, 100);
  await settle(page);
  ok('and next to it closes it', !(await menu.count()));
  await page.locator('[data-at="6 2"]').click({ button: 'right' });
  await page.locator('.gf .lsn').click();
  ok('so does a press', !(await menu.count()));
  await page.locator('[data-at="6 2"]').click({ button: 'right' });
  await page.setViewportSize({ width: 1300, height: 800 });
  await settle(page);
  ok('or another size of the window', !(await menu.count()));
});

screen('the menu of a column', async ({ open, ok }) => {
  const page = await open('tables/invoice', {
    ...still,
    permissions: ['clipboard-read', 'clipboard-write'],
  });
  const menu = page.getByRole('menu');
  const head = (id) => page.locator(`th[data-column="${id}"]`);
  const on = async (id) => {
    await head(id).click({ button: 'right', position: { x: 30, y: 20 } });
    return menu.innerText();
  };
  const pick = (name) => menu.getByRole('menuitem', { name }).click();
  const money = /^Amount\n+\$[\d,.]+ in all, \$[\d,.]+ on average/;
  ok('sums up a number', money.test(await on('amount')), await menu.innerText());
  await pick('Largest first');
  ok('sorts', (await text(page, '[data-at="0 5"]')) === '$2,400.00' || /2,400/.test(await text(page, '[data-at="0 5"]')));
  await on('amount');
  await pick('Smallest first');
  ok('the other way', (await head('amount').getAttribute('aria-sort')) === 'ascending');
  await on('amount');
  await pick("Don't sort");
  ok('or not', (await head('amount').getAttribute('aria-sort')) === null);
  await on('amount');
  await pick('Add a condition on Amount');
  ok('opens the filter at the value', await focused(page, '.fvs input'), await active(page));
  await page.keyboard.type('900');
  ok('to fill in', (await gridRows(page)) < 96);
  await page.keyboard.press('Escape');
  await page.locator('.ftp summary').click();
  ok('the next time it starts at the top', !(await focused(page, '.fvs input')));
  await page.keyboard.press('Escape');
  ok('sums up what you see', money.test(await on('amount')));
  await page.keyboard.press('Escape');
  await page.locator('.fcc button').click();
  await settle(page);

  ok('a link', /^Customer\n+\d+ different/.test(await on('customer')), await menu.innerText());
  await page.keyboard.press('Escape');
  ok('days', /From .+ 20\d\d|From .+ to /.test(await on('issued')), await menu.innerText());
  await pick('Newest first');
  await on('card');
  ok("what's sealed says so", /Sealed\. Your rules/.test(await menu.innerText()) && !/Sort|condition/.test(await menu.innerText()));
  await pick('Hide this column');
  await settle(page);
  ok('hides it', !(await head('card').count()));
  ok('and the focus has a place', await focused(page, '.gb'), await active(page));
  ok('the key stays', !/Hide/.test(await on('key')));
  await pick('Copy every one you see');
  await settle(page);
  ok('and you can copy them', (await page.evaluate(() => navigator.clipboard.readText())).split('\n').length === 96);
  await head('customer').locator('button').first().focus();
  await page.keyboard.press('Shift+F10');
  ok('with the keyboard', (await menu.getAttribute('aria-label')) === 'Customer');
  await page.keyboard.press('Escape');
  ok('and back', await focused(page, '[data-column="customer"]'));


  await go(page, 'tables/ticket');
  const empty = await on('topic');
  ok('choices are there to tick', /billing/.test(empty), empty);
  await page.keyboard.press('Escape');
  ok('a column with holes', /different, \d+ empty/.test(await on('customer')), await menu.innerText());
  await page.keyboard.press('Escape');
  await page.getByLabel('Search rows').fill('zzz');
  ok('or nothing at all', /Nothing in it/.test(await on('subject')));
  await page.keyboard.press('Escape');
  await go(page, 'tables/seat');
  ok('a key of two columns', !/condition/.test(await on('key')), await menu.innerText());
});

screen('more of the filter', async ({ open, ok }) => {
  const page = await withPanel(open, 'payment');
  const add = panel(page).getByRole('button', { name: 'Add a condition' });
  await choose(panel(page).locator('.fru .slt').first(), 'invoice');
  const link = panel(page).locator('.fvs .slt').first();
  await link.click();
  const first = page.locator('.pkr').getByRole('option').first();
  ok("a key isn't shown twice", (await first.innerText()).match(/INV/g).length === 1, await first.innerText());
  await first.click();
  await add.click();
  await add.click();
  await goTogether(panel(page), 'or');
  const words = await panel(page).locator('.fwd').allInnerTexts();
  ok('every one says how it goes together', words.join() === 'where,or,or', words);
  await where(page, 'key', 'is', ['3'], 1);
  await where(page, 'key', 'is', ['4'], 2);
  await page.keyboard.press('Escape');
  const chip = page.locator('.fcc:not(.past)');
  ok('one chip for all of it', (await chip.count()) === 1, await chip.allInnerTexts());
  await chip.locator('button').last().click();
  await settle(page);
  ok('which takes it all away', !(await chip.count()) && (await gridRows(page)) === 188);

  await go(page, 'tables/ticket');
  const byKey = page.locator('.gb thead th', { hasText: 'Ticket' }).locator('button').first();
  await byKey.click();
  // the newest on top, which is the one without a customer
  await byKey.click();
  await page.locator('.ftp summary').click();
  ok('the key is the id in a query', /\| sort id/.test(await query(page)), await query(page));
  await page.keyboard.press('Escape');
  const empty = page.locator('.gb td', { hasText: 'Unknown sender' });
  await empty.click({ button: 'right' });
  const menu = await page.locator('.mnu').innerText();
  ok('an empty cell filters by that', /is empty/.test(menu) && /isn't empty|is filled/.test(menu), menu);
  await page.keyboard.press('Escape');

  // two clicks in the list of a cell stay in the list
  await page.locator('[data-at="1 3"]').dblclick();
  await settle(page);
  await page.locator('.gb .pkr').dblclick({ position: { x: 3, y: 3 } });
  ok('the list stays', (await page.locator('.gb .pkr').count()) === 1);
});

screen('from a filter to a query', async ({ open, ok }) => {
  const page = await open('tables/invoice', still);
  await tick(page, 'Status', 'Overdue');
  const rows = await gridRows(page);
  await page.locator('.ftp summary').click();
  await page.getByRole('button', { name: 'Open it in Queries' }).click();
  await settle(page);
  ok('it is there', at(page).startsWith('queries/new') && /overdue/i.test(await editor(page).inputValue()), await editor(page).inputValue());
  await page.getByRole('button', { name: 'Run', exact: true }).click();
  ok('and finds the same', (await answer(page)) === `${rows} rows`, [rows, await answer(page)]);
});
