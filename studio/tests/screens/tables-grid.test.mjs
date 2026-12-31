// The Tables screen: the grid, one row and the list of tables.
import { active, at, choose, focused, go, group, settle, still, text, screens } from './help.mjs';

const screen = screens();

/** How many rows the grid has, drawn or not. */
const gridRows = async (page) =>
  (await page.getByRole('grid').getAttribute('aria-rowcount')) - 1;

const gridRow = (page, key) => page.getByRole('grid').getByRole('row').filter({ hasText: key });

/** Ticks a choice in the menu of its column, and says what the choice looked like. */
async function tick(page, column, choice) {
  await page.getByRole('button', { name: `Filter by ${column}` }).click();
  const item = page.getByRole('menuitemcheckbox', { name: new RegExp(`^${choice}\\s*\\d`) });
  await item.click();
  const said = await item.innerText();
  await page.keyboard.press('Escape');
  return said;
}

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

screen('without the page for the schema', async ({ open, ok }) => {
  const link = (page) => page.getByRole('link', { name: 'See the schema' }).count();
  ok('a table leads to its schema', (await link(await open('tables/ticket', still))) === 1);
  const init = () => localStorage.setItem('lotaki-studio-off', 'schema');
  ok('and to nothing when that page is off', (await link(await open('tables/ticket', { ...still, init }))) === 0);
});

screen('tables and tenants', async ({ open, ok }) => {
  const page = await open('tables');
  const filter = page.getByLabel('Search rows');
  await filter.pressSequentially('north');
  ok(
    'filters as you type',
    (await gridRows(page)) === 5 && (await focused(page, '#row-filter')),
    await gridRows(page),
  );
  await filter.fill('<b>zz');
  ok(
    'says when nothing matches',
    /0 rows/.test(await text(page, '.stage')) && /<b>zz/.test(await text(page, '.stage')),
  );
  await go(page, 'agents/triage/brain');
  await page.locator('.scp summary').click();
  await page.getByRole('button', { name: 'Globex' }).click();
  await settle(page);
  ok(
    "nothing of Acme's",
    !/Northwind|triage/.test(await text(page, '.stage')) &&
      /None running for Globex/.test(await text(page, '.stage')),
  );
  await go(page, 'agents/triage/brain');
  ok('not even with a link', (await page.locator('.prtv').count()) === 0);
  await page.locator('.scp summary').click();
  await page.locator('.scp button', { hasText: 'Acme' }).click();
  await settle(page);
  ok('Acme is as it was', /triage|triage-brain/.test(await text(page, '.stage')));
});

screen('the grid', async ({ open, ok }) => {
  const page = await open('tables/invoice', {
    ...still,
    permissions: ['clipboard-read', 'clipboard-write'],
  });
  const first = () => page.locator('[data-at^="0 "].ky').innerText();
  const column = (name) => page.getByRole('columnheader', { name });
  ok('96 invoices', (await gridRows(page)) === 96);
  ok('and only the ones in view are drawn', (await page.locator('tbody tr').count()) < 40);

  await column('Amount').getByRole('button').click();
  ok('sorts', (await column('Amount').getAttribute('aria-sort')) === 'ascending');
  const amount = () => page.locator('[data-at="0 5"]').innerText();
  const low = await amount();
  await column('Amount').getByRole('button').click();
  const high = await amount();
  const dollars = (s) => Number(s.replace(/[$,]/g, ''));
  ok('as numbers', dollars(low) < 100 && dollars(high) === 2400, { low, high });
  await column('Amount').getByRole('button').click();
  ok('and back', (await first()) === 'INV-2275', await first());

  await tick(page, 'Status', 'Paid twice');
  ok('a status', (await gridRows(page)) === 4 && /4 of 96/.test(await text(page, '.gf')));
  await page.getByLabel('Search rows').fill('contoso');
  ok('and words together', (await gridRows(page)) === 2);
  const few = await tick(page, 'Status', 'Paid twice');
  ok('the counts follow the words', /2/.test(few), few);
  await tick(page, 'Status', 'Paid twice');
  await page.getByLabel('Search rows').fill('sealed');
  ok("you can't search what's sealed", (await gridRows(page)) === 0);
  await page.getByRole('button', { name: 'Show every row' }).click();
  ok('one press shows all', (await gridRows(page)) === 96);

  const columns = page.locator('summary[aria-label^="Columns"]');
  await columns.click();
  await page.getByRole('checkbox', { name: 'Issued' }).uncheck();
  await page.keyboard.press('Escape');
  ok('a column goes', !(await column('Issued').count()) && (await focused(page, 'summary[aria-label^="Columns"]')));
  const width = () => column('Customer').evaluate((e) => e.offsetWidth);
  const before = await width();
  const { x, y } = await column('Customer').locator('.rz').boundingBox();
  await page.mouse.move(x + 6, y + 20);
  await page.mouse.down();
  await page.mouse.move(x + 86, y + 20, { steps: 4 });
  await page.mouse.up();
  ok('a column gets wider', Math.abs((await width()) - before - 80) < 3, await width());

  await page.getByRole('checkbox', { name: 'Pick INV-2275' }).check();
  await page.getByRole('checkbox', { name: 'Pick INV-2273' }).check();
  await page.getByRole('button', { name: 'Copy as JSON' }).click();
  await page.getByRole('button', { name: 'Copied' }).waitFor();
  const copied = JSON.parse(await page.evaluate(() => navigator.clipboard.readText()));
  ok(
    'copies what you picked, without what is sealed',
    copied.length === 2 && copied[1].id === 'INV-2273' && !('card' in copied[0]),
    copied,
  );
});

screen('the grid with the keyboard', async ({ open, ok }) => {
  const page = await open('tables', still);
  const spot = () => page.evaluate(() => document.activeElement.dataset.at);
  const press = async (...keys) => {
    for (const key of keys) await page.keyboard.press(key);
    await settle(page, 120);
  };
  await page.locator('[data-at][tabindex="0"]').focus();
  ok('one cell is a stop for Tab', (await page.locator('[data-at][tabindex="0"]').count()) === 1);
  await press('ArrowDown', 'ArrowDown', 'ArrowRight');
  ok('arrows', (await spot()) === '2 2', await spot());
  await press('Control+End');
  ok('the last cell', (await spot()) === '63 8', await spot());
  ok(
    'is in view',
    await page.evaluate(() => {
      const cell = document.activeElement.getBoundingClientRect();
      const box = document.querySelector('.gb').getBoundingClientRect();
      return cell.bottom <= box.bottom + 1 && cell.top > box.top + 40;
    }),
  );
  await press('PageUp', 'Control+Home');
  ok('the first', (await spot()) === '0 0', await spot());
  await press('ArrowRight', 'ArrowRight', 'ArrowRight', 'F2');
  ok('F2 opens an editor', await focused(page, '.gb .pkr'));
  await press('Escape');
  ok('Escape leaves it alone', (await spot()) === '0 3' && /LSN 48,219/.test(await text(page, '.gf')));
  await press('F2');
  await choose(page.locator('.gb .ed'), 'Solved');
  await settle(page);
  ok(
    'a change is a record in the log',
    /Solved/.test(await gridRow(page, '1052').innerText()) &&
      /LSN 48,220/.test(await text(page, '.gf')),
  );
  ok('and is announced', /1052 is now Solved/.test(await text(page, '.said')));
  ok('the focus stays', (await spot()) === '0 3', await spot());
  await press('ArrowLeft', 'ArrowLeft', 'F2');
  ok("what isn't yours to change stays", !(await page.locator('.gb .ed').count()));
  await press('Space');
  ok('Space picks the row', /1 row picked/.test(await text(page, '.gf')));
  await press('Enter');
  ok('Enter goes into the row', (await page.evaluate(() => document.activeElement.getAttribute('aria-label'))) === 'Ticket 1052', await active(page));
  await press('Escape');
  ok('Escape comes back', (await spot()) === '0 1' && /^tables\/ticket$/.test(at(page)), await spot());
});

screen('one row', async ({ open, ok }) => {
  const page = await open('tables/invoice/INV-2207', still);
  const row = page.locator('.rv');
  const state = () => row.locator('dl > div', { hasText: 'Status' }).locator('dd').innerText();
  const records = row.locator('.rvl ol li');
  const sheets = () => page.locator('.rvt canvas').getAttribute('data-sheets').then(Number);
  ok('its line in the grid is in view', await page.locator('.gb tr.on').isVisible());
  ok('a sheet for each record', (await sheets()) === (await records.count()));
  const pile = await page.locator('.rvt canvas').boundingBox();
  await page.mouse.click(pile.x + pile.width * 0.24, pile.y + pile.height * 0.5);
  await settle(page);
  const back = row.getByRole('button', { name: 'Back to now' });
  ok('a sheet you click takes you back to it', (await back.count()) === 1 && /^Paid$/.test((await state()).trim()), await state());
  await back.click();
  await settle(page);
  await records.nth(1).getByRole('button').click();
  await settle(page);
  ok('it shows the row as it was', /^Paid$/.test((await state()).trim()), await state());
  ok("the past can't be changed", !(await row.locator('.ch1').count()));
  await back.click();
  ok('and now', /Paid twice/.test(await state()));

  const before = await records.count();
  await row.getByRole('button', { name: /change Status/ }).click();
  await choose(row.locator('.ed'), 'Overdue');
  await settle(page);
  ok('you change it', /Overdue/.test(await state()) && (await records.count()) === before + 1);
  ok('the grid too', /Overdue/.test(await gridRow(page, 'INV-2207').innerText()));
  ok('the focus stays', await focused(page, '.ch1'), await active(page));
  await records.first().getByRole('button', { name: 'Undo' }).click();
  await settle(page);
  ok(
    'undoing adds a record',
    /Paid twice/.test(await state()) && (await records.count()) === before + 2,
  );
  ok('and keeps the focus', await focused(page, '.rvl'), await active(page));

  await row.getByRole('button', { name: 'Next row' }).click();
  await settle(page);
  ok('the next one', /INV-2206$/.test(at(page)) && (await active(page)) === 'Next row');
  await go(page, 'tables/ticket/1042');
  await row.getByRole('link', { name: 'Northwind' }).click();
  await settle(page);
  ok('a link goes to the other row', /^tables\/customer\/14$/.test(at(page)), at(page));
  await go(page, 'tables/ticket/1042');
  await row.getByRole('link', { name: 'r-3107' }).click();
  await settle(page);
  ok('and to the run that read it', /Ticket 1042/.test(await text(page, '.bx [aria-pressed=true]')));
  await page.locator('.rd a').first().click();
  await settle(page);
  ok('and back', /^tables\/ticket\/1042$/.test(at(page)), at(page));
  for (const odd of ['tables/nothing/1', 'tables/ticket/99999', 'tables/', 'runs/r-1']) {
    await go(page, odd);
    ok(`${odd} still shows something`, (await page.locator('.hd1').count()) === 1);
  }
});

screen('a row on a small screen', async ({ open, ok }) => {
  const page = await open('tables/ticket', { width: 390, height: 800, ...still });
  await page.locator('[data-at="6 2"]').click();
  await settle(page, 300);
  ok('takes the place of the grid', !(await page.getByRole('grid').isVisible()));
  ok('and gets the focus', await focused(page, '.rv'), await active(page));
  await page.locator('.rvh .bk').click();
  await settle(page, 300);
  ok(
    'you come back to where you were',
    (await page.evaluate(() => document.activeElement.dataset.at)) === '6 2',
  );
});

screen('finding one of 30 tables', async ({ open, ok }) => {
  const page = await open('tables', still);
  const list = group(page, 'Tables');
  const names = list.locator('li button:first-child');
  const find = page.getByLabel('Find a table');
  ok('all of them are there', (await names.count()) === 30, await names.count());
  await find.pressSequentially('we');
  const found = await names.allInnerTexts();
  ok('typing narrows it down', found.length === 3, found);
  ok('names that start with it come first', /^Webhook/.test(found[0]), found);
  await page.keyboard.press('Enter');
  await settle(page);
  ok('Enter opens the first', /^tables\/webhook_call$/.test(at(page)), at(page));
  ok('and the list is whole again', (await names.count()) === 30);
  await find.focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  ok('arrows go through it', /^Invoices/.test(await active(page)), await active(page));
  await find.fill('zz');
  ok('says when there is none', /0 found/.test(await list.innerText()));
  await find.fill('');
  await list.getByRole('button', { name: 'Pin Webhook calls' }).focus();
  await page.keyboard.press('Enter');
  const pinned = list.locator('section').first();
  ok('a pinned one goes on top', /Webhook calls/.test(await pinned.innerText()));
  await go(page, 'runs');
  await go(page, 'tables/webhook_call');
  ok('and stays there', /Webhook calls/.test(await pinned.innerText()));
  ok('a long table', (await gridRows(page)) === 2400);
  ok('draws only what is in view', (await page.locator('tbody tr').count()) < 40);
});

screen('coming back to a table', async ({ open, ok }) => {
  const page = await open('tables/ticket', still);
  await page.locator('.gb thead th', { hasText: 'Subject' }).locator('button').first().click();
  await page.getByRole('checkbox', { name: 'Pick 1041' }).check();
  await page.locator('#row-filter').fill('ca');
  await page.locator('.gb > div').evaluate((e) => (e.scrollTop = 90));
  await settle(page);
  const first = () => page.locator('.gb tbody tr[aria-rowindex="2"] .ky').innerText();
  const before = await first();
  await go(page, 'tables/customer');
  ok('another table has nothing of it', (await page.locator('#row-filter').inputValue()) === '' && / rows$/.test(await text(page, '.gf [role=status]')));
  await page.getByRole('tab', { name: 'Tickets' }).click();
  await settle(page);
  ok('it is as you left it', (await page.locator('#row-filter').inputValue()) === 'ca' && /1 row picked/.test(await text(page, '.gf')) && (await first()) === before, [before, await first(), await text(page, '.gf')]);
  ok('as far down', (await page.locator('.gb > div').evaluate((e) => e.scrollTop)) === 90);
  await go(page, 'tables/customer');
  await page.locator('.gb tbody tr', { hasText: 'Northwind' }).locator('td.amt', { has: page.locator('.rlc') }).first().click();
  await page.locator('.rlh').getByRole('button', { name: /^Open in/ }).click();
  await settle(page);
  ok('following a link starts it anew', (await page.locator('#row-filter').inputValue()) === '' && (await page.locator('.fcc').count()) === 1, at(page));
});

screen('only the table', async ({ open, ok }) => {
  const page = await open('tables/ticket', still);
  const list = group(page, 'Tables');
  const listed = () => list.isVisible();
  const button = page.locator('.edc .tlb');
  await page.locator('.gb .ky', { hasText: '1042' }).click();
  await settle(page, 400);
  ok('a row takes the room of the list', !(await listed()) && (await page.locator('.rv').isVisible()));
  await button.click();
  ok('you can still ask for it', await listed());
  await page.getByRole('button', { name: 'Close 1042' }).click();
  ok('without the row it is there', await listed());
  await button.click();
  await page.locator('.gb .ky', { hasText: '1042' }).click();
  await settle(page, 400);
  await page.getByRole('button', { name: 'Close 1042' }).click();
  ok('one you folded yourself stays away', !(await listed()));
  await button.click();
  await page.getByRole('button', { name: 'Only show what you opened' }).click();
  await go(page, 'runs');
  ok('other screens have the sidebar', await page.locator('.rail').isVisible());

  // here the row covers the grid until the sidebars go
  const row = await open('tables/ticket/1042', { width: 1100, height: 900, ...still });
  ok('a row covers the grid', !(await row.locator('.grd').isVisible()));
  await row.getByRole('button', { name: 'Only show what you opened' }).click();
  await settle(row);
  ok('then sits next to it', await row.locator('.grd').isVisible());
});

screen('a double click with a mouse', async ({ open, ok }) => {
  const page = await open('tables/ticket', still);
  await page.locator('[data-at="1 3"]').dblclick();
  await settle(page, 400);
  ok('changes the cell', await focused(page, '.gb :is(.ed, .pkr)'));
  ok('and does not open the row', /^tables\/ticket$/.test(at(page)), at(page));
  await page.keyboard.press('Escape');
  await page.locator('[data-at="1 3"]').click();
  await page.waitForURL(/ticket-1051$/, { timeout: 4000 }).catch(() => {});
  ok('one click opens it', /^tables\/ticket\/1051$/.test(at(page)), at(page));
});

screen('boxes that scroll', async ({ open, ok }) => {
  const page = await open('tables', still);
  const more = (what) => page.locator(what).getAttribute('data-more');
  const to = (what, top, left = 0) =>
    page.locator(`${what} > div`).evaluate((e, [t, l]) => e.scrollTo(l, t), [top, left]);
  ok('the grid goes on below', /down/.test(await more('.gb')) && !/up/.test(await more('.gb')));
  await to('.gb', 400, 40);
  await settle(page);
  ok('and above, and to the side', /up.*left/.test(await more('.gb')), await more('.gb'));
  await to('.gb', 99999);
  await settle(page);
  ok('nothing fades at the end', !/down/.test(await more('.gb')), await more('.gb'));
  await page.getByLabel('Search rows').fill('refund me');
  await settle(page);
  ok('or when it all fits', !/up|down/.test(await more('.gb')), await more('.gb'));
  ok('the list of tables too', (await more('.tll')) === 'down', await more('.tll'));
  for (const route of ['tables/ticket/1042', 'schema', 'agents/triage/memory', 'agents']) {
    await go(page, route);
    const bars = await page.evaluate(() =>
      [...document.querySelectorAll('.studio *')]
        .filter((e) => /auto|scroll/.test(getComputedStyle(e).overflowY))
        .filter((e) => getComputedStyle(e).scrollbarWidth !== 'none')
        .map((e) => e.className),
    );
    ok(`no scrollbar on ${route}`, !bars.length, bars);
  }
  // the list of branches opens on top, and isn't part of what scrolls
  ok('the sidebar scrolls without it', !(await page.locator('.rail nav .sbx, .rail nav.sbx, .sbx .rail').count()));
});

screen('a row puts the list away', async ({ open, ok }) => {
  const page = await open('tables', still);
  const list = group(page, 'Tables');
  ok('the list is there first', await list.isVisible());
  await gridRow(page, '1042').locator('td').nth(2).click();
  // a cell you can change waits for a second click first
  await settle(page, 400);
  ok('a row hides it', /1042$/.test(at(page)) && !(await list.count()), at(page));
  const fold = page.locator('.edc .tlb');
  await fold.click();
  ok('you can have both', (await list.isVisible()) && /1042$/.test(at(page)));
  await fold.click();
  ok('and put it away again', !(await list.count()) && /1042$/.test(at(page)));
  await fold.click();
  await page.getByRole('button', { name: 'Close 1042' }).click();
  await settle(page);
  ok('it comes back with the grid', await list.isVisible());
});

screen('keys and links', async ({ open, ok }) => {
  const page = await open('tables/ticket', still);
  const head = (name) => page.getByRole('columnheader', { name });
  ok('the primary key', /PK\s*, Primary key/.test(await head(/^Ticket/).innerText()), await head(/^Ticket/).innerText());
  ok('a link says to where, and how many', /FK\s*, Links to Customers\. Many tickets, one customer/.test(await head(/^Customer/).innerText()));
  await page.locator('[data-at="1 6"]').focus();
  await page.locator('.gb td .fkl').first().click();
  await settle(page);
  ok('a link opens the other row', /^tables\/customer\/\d+$/.test(at(page)), at(page));
  await go(page, 'tables/ticket');
  await page.locator('[data-at="1 5"]').focus();
  await page.keyboard.press('Control+Enter');
  await settle(page);
  ok('so does Ctrl and Enter', /^tables\/customer\/\d+$/.test(at(page)), at(page));

  await go(page, 'tables/customer');
  const counts = await cells(page, 'Tickets');
  const many = counts.findIndex((c) => Number(c) > 1);
  const cell = page.locator(`[data-at="${many} 4"]`);
  await cell.click();
  const box = page.locator('.rel2');
  const n = Number(counts[many]);
  ok('the linked rows unfold', (await box.locator('li').count()) === Math.min(5, n), n);
  ok('it says so', (await cell.getAttribute('aria-expanded')) === 'true');
  const [low, next] = await Promise.all([
    page.locator('.unf').boundingBox(),
    page.locator(`[data-at="${many + 1} 1"]`).boundingBox(),
  ]);
  ok('the next row moves down', Math.abs(low.y + low.height - next.y) < 1.5, { low, next });
  await page.locator('.gb > div').evaluate((e) => (e.scrollLeft = 400));
  const inside = await box.evaluate((e) => e.getBoundingClientRect().left - e.closest('.gb').getBoundingClientRect().left);
  ok('it stays at the left', Math.abs(inside) < 2, inside);
  await cell.focus();
  await page.keyboard.press('Enter');
  ok('Enter folds it', !(await box.count()));
  await page.keyboard.press('Enter');
  await box.getByRole('button', { name: 'Open in Tickets' }).click();
  await settle(page);
  ok(
    'all of them, in their own table',
    /^tables\/ticket$/.test(at(page)) && (await gridRows(page)) === n && /Customer is/.test(await text(page, '.fcc')),
    await text(page, '.fc'),
  );
  await go(page, 'tables/customer');
  const empty = counts.findIndex((c) => c === '0');
  await page.locator(`[data-at="${empty} 4"]`).click();
  ok('none is nothing to unfold', !(await box.count()));

  await go(page, 'tables/customer/14');
  const links = page.locator('.rvl', { hasText: 'What links to it' });
  ok('a row lists what links to it', /Tickets\s+5 rows/.test(await links.innerText()), await links.innerText());
  await links.getByRole('button', { name: 'Tickets' }).click();
  await settle(page);
  ok('and opens it', (await gridRows(page)) === 5);

  await go(page, 'tables/seat');
  ok('a key of two columns', /made of workspace and contact/.test(await head(/^ID/).innerText()));
  ok('each says which part it is', /PK 1/.test(await head(/^Workspace/).innerText()) && /PK 2/.test(await head(/^Contact/).innerText()));
  await page.locator('[data-at="0 1"]').click();
  await settle(page);
  ok('its address has both', /^tables\/seat\/\d+-\d+$/.test(at(page)), at(page));
  ok('and its name', /^Seat \d+, \d+/.test(await text(page, '.rv h2')), await text(page, '.rv h2'));
  const pairs = new Set(await cells(page, 'ID'));
  ok('each pair once', pairs.size === (await cells(page, 'ID')).length);
});

screen('kinds of tables', async ({ open, ok }) => {
  const page = await open('tables/manual', still);
  const kind = page.locator('.kdp');
  const about = async (table, words) => {
    await go(page, `tables/${table}`);
    await kind.locator('summary').click();
    const said = await kind.innerText();
    ok(table, words.every((w) => said.includes(w)), said);
    await page.keyboard.press('Escape');
    ok('Escape closes it', !(await kind.evaluate((e) => e.open)) && (await focused(page, '.kdp summary')));
  };
  await about('manual', ['CRDT', 'A merging table', 'The newest edit wins', 'Merges letter by letter', 'Both changes count']);
  await about('login', ['Events', 'A time series', 'many to one']);
  await about('seat', ['Edges', 'An edge table', 'workspace, contact']);
  await about('plan', ['Shared', 'every tenant reads the same rows']);
  await about('ticket', ['Rows', 'An ordinary table', 'one to many']);
  await kind.locator('summary').click();
  await kind.getByRole('button', { name: /^Replies/ }).click();
  await settle(page);
  ok('you go to a linked table', /^tables\/reply$/.test(at(page)), at(page));
  const find = page.getByLabel('Find a table');
  await find.fill('crdt');
  const found = await group(page, 'Tables').locator('li button:first-child').allInnerTexts();
  ok('you can look for a kind', found.length === 3 && /Manuals/.test(found.join()), found);
  await go(page, 'tables/manual/refunds');
  ok('a row says how a value merges', /Everything added and taken off counts/.test(await text(page, '.rvf')));
});

screen('changing words in a cell', async ({ open, ok }) => {
  const page = await open('tables/note', still);
  const cell = page.locator('[data-at="0 2"]');
  ok('this is the text', /^Text/.test(await page.locator('.gb thead th').nth(2).innerText()));
  const field = page.locator('.gb input.ed');
  const was = await cell.innerText();
  await cell.dblclick();
  await field.fill('Something else');
  await page.keyboard.press('Escape');
  ok('Escape leaves it', (await cell.innerText()) === was && (await focused(page, '[data-at="0 2"]')));
  await page.keyboard.press('F2');
  await page.keyboard.press('Enter');
  ok('so does saving the same', (await lsn(page)) === 48219);
  await page.keyboard.press('F2');
  await field.fill('One');
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('Enter');
  await settle(page);
  ok('Enter saves', (await cell.innerText()) === 'One' && (await lsn(page)) === 48220);
  await page.keyboard.press('F2');
  await field.fill('Two');
  await page.locator('.gf .lsn').click();
  await settle(page);
  ok('so does leaving it', (await cell.innerText()) === 'Two' && (await lsn(page)) === 48221);

  await go(page, 'tables/ticket/1039');
  const row = page.locator('.rv');
  await row.getByRole('button', { name: /change Draft/ }).click();
  await page.keyboard.press('Escape');
  ok('Escape in a row too', !(await row.locator('.ed').count()) && (await focused(page, '[data-field="draft"]')));
  await row.getByRole('button', { name: /change Draft/ }).click();
  await row.locator('.ed').fill(' ');
  await page.keyboard.press('Enter');
  await settle(page);
  ok('nothing in it clears it', /Draft reply cleared|Draft cleared/.test(await row.locator('.rvl ol').first().innerText()), await row.locator('.rvl ol').first().innerText());
  ok('and that is said', /is now empty/.test(await page.locator('.said').innerText()), await page.locator('.said').innerText());
});

screen('more keys in the grid', async ({ open, ok }) => {
  const page = await open('tables/ticket', still);
  const spot = () => page.evaluate(() => document.activeElement.dataset.at);
  const goes = async (key, to) => {
    await page.keyboard.press(key);
    await settle(page, 80);
    ok(`${key} goes to ${to}`, (await spot()) === to, await spot());
  };
  await page.locator('[data-at="2 2"]').focus();
  const last = await page.locator('.gb thead th').count();
  await goes('Meta+ArrowDown', '63 2');
  await goes('PageUp', await page.evaluate(() => {
    const rows = Math.max(1, Math.floor((document.querySelector('.gb > div').clientHeight - 45) / 45) - 1);
    return `${63 - rows} 2`;
  }));
  await goes('Control+ArrowUp', '0 2');
  await goes('ArrowDown', '1 2');
  await goes('ArrowUp', '0 2');
  await goes('PageDown', await page.evaluate(() => {
    const rows = Math.max(1, Math.floor((document.querySelector('.gb > div').clientHeight - 45) / 45) - 1);
    return `${rows} 2`;
  }));
  await goes('Meta+ArrowUp', '0 2');
  await goes('End', `0 ${last - 1}`);
  await goes('Home', '0 0');
  await goes('Meta+ArrowRight', `0 ${last - 1}`);
  await goes('Meta+ArrowLeft', '0 0');
  await goes('Meta+End', `63 ${last - 1}`);
  await goes('Meta+Home', '0 0');
  ok('no menu next to the columns', !(await page.locator('.mnu').count()));

  await page.keyboard.press('Space');
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write']);
  const copy = page.getByRole('button', { name: /Copy/ }).first();
  await copy.click();
  await settle(page, 100);
  const said = await page.locator('.said').innerText();
  ok('one row', /^1 row as JSON/.test(said) || /1 row as JSON/.test(said), said);
  await settle(page, 2000);
  ok('it can be copied again', await copy.isEnabled());
  await page.keyboard.press('Escape');

  const head = page.locator('.gb thead th', { hasText: 'Subject' });
  const wide = async () => Math.round((await head.boundingBox()).width);
  const before = await wide();
  await head.locator('.rz').hover();
  const { x, y } = await head.locator('.rz').boundingBox();
  await page.mouse.move(x + 6, y + 20);
  await page.mouse.down();
  await page.mouse.move(x + 96, y + 20, { steps: 4 });
  await page.mouse.up();
  await settle(page);
  ok('wider', (await wide()) > before + 60, [before, await wide()]);
  await head.locator('.rz').dblclick();
  await settle(page);
  ok('two clicks bring the width back', (await wide()) === before, [before, await wide()]);

  const sorted = async (column) => {
    const button = page.locator('.gb thead th', { hasText: column }).locator('button').first();
    await button.click();
    await settle(page);
    return [...new Set(await cells(page, column))];
  };
  const states = await sorted('Status');
  ok('choices sort the way the schema has them', states[0] === 'Open' && states[1] === 'In progress', states);
  const names = await sorted('Customer');
  ok('links sort by name', names[0] === 'Alpine Foods', names);

  // with a table that's narrower than the window there's room next to the columns
  const bare = await open('tables/plan', { width: 2560, ...still });
  await bare.locator('.gb thead tr > td').click({ button: 'right' });
  ok('and nothing there to have a menu for', !(await bare.locator('.mnu').count()));
  await go(bare, 'tables/manual');
  await bare.locator('.gb thead th', { hasText: 'Helpful' }).click({ button: 'right' });
  ok('a number in a few words', /in all, [\d.,]+ on average/.test(await bare.locator('.mnu').innerText()), await bare.locator('.mnu').innerText());
});

screen('from row to row', async ({ open, ok }) => {
  const page = await open('tables/ticket/1051', still);
  await page.getByRole('button', { name: 'Previous row' }).click();
  await settle(page);
  ok('the one before it', at(page) === 'tables/ticket/1052', at(page));
  const wide = await open('tables/ticket/1051', { width: 1920, ...still });
  const cell = wide.locator('.gb tbody tr', { hasText: '1049' }).locator('td').nth(2);
  if (await cell.isVisible()) {
    await cell.click();
    await settle(wide, 500);
    ok('a click on another one', at(wide) === 'tables/ticket/1049', at(wide));
    await wide.locator('.gb .on [data-at]').nth(2).focus();
    await wide.keyboard.press('Enter');
    await settle(wide, 500);
    ok('Enter on the open one goes into it', await focused(wide, '.rv'));
  } else ok('the grid is next to it', false);
  for (const [route, title] of [
    ['note/71', /Ana looks after/],
    ['contact/3', /\w/],
    ['seat/1-1', /Seat 1, 1/],
    ['login/12', /Login 12/],
  ]) {
    await go(page, `tables/${route}`);
    ok(`${route} has a name`, title.test(await text(page, '.rv h2')), await text(page, '.rv h2'));
  }
  await go(page, 'tables/ticket');
  await page.locator('.pst summary').click();
  await page.locator('#days-back').fill('7');
  await page.keyboard.press('Escape');
  await go(page, 'tables/ticket/1042');
  await page.locator('.rvx button').first().click();
  await settle(page);
  ok('now it is there again', /Charged twice/.test(await text(page, '.rv h2')), await text(page, '.rv'));

  await go(page, 'tables/customer');
  let one = false;
  for (const button of await page.locator('.gb tbody .amt', { has: page.locator('.rlc', { hasText: /^1$/ }) }).all()) {
    await button.click();
    await settle(page);
    one ||= /1 \w+ links to/.test(await page.locator('.unf').innerText());
    break;
  }
  ok('one row that links to it', one);

  // a button that goes away before its name comes up
  await go(page, 'tables/ticket/1051');
  await page.getByRole('button', { name: 'Previous row' }).hover();
  await page.evaluate(() => dispatchEvent(new PopStateEvent('popstate')));
  await go(page, 'agents');
  await settle(page, 900);
  ok('no name without its button', !(await page.locator('.tip').count()));

  const small = await open('tables', { width: 390, height: 800, ...still });
  await small.locator('#table-filter').fill('ref');
  await small.keyboard.press('Enter');
  await settle(small);
  ok('Enter opens it on a phone too', at(small) === 'tables/refund' && !(await group(small, 'Tables').isVisible()), at(small));

  await go(page, 'tables');
  await page.locator('#table-filter').focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowUp');
  ok('up goes back to the search field', await focused(page, '#table-filter'));
});

screen('a row that was just added', async ({ open, ok }) => {
  const page = await liveOn(open, 'ticket');
  await pass(page, 2100);
  await page.getByRole('button', { name: 'Live', exact: true }).click();
  await page.locator('.gb .ky', { hasText: '1053' }).click();
  await page.clock.runFor(600);
  await page.locator('.rvf').getByRole('button', { name: /change Draft/ }).click();
  await page.locator('.rv .ed').fill('Changed');
  await page.keyboard.press('Enter');
  await page.clock.runFor(600);
  await page.locator('.rvl ol').first().getByRole('button', { name: /was added/ }).click();
  ok('the way it started', !/Changed/.test(await text(page, '.rvf')), await text(page, '.rvf'));
});

for (const [name, init] of [
  ['blocks storage', () =>
    Object.defineProperty(window, 'localStorage', {
      get() {
        throw new DOMException('Access is denied for this document.', 'SecurityError');
      },
    })],
  ['has no room left', () => {
    Storage.prototype.setItem = () => {
      throw new DOMException('Exceeded the quota.', 'QuotaExceededError');
    };
  }],
])
  screen(`pins in a browser that ${name}`, async ({ open, ok }) => {
    const page = await open('tables', { init, ...still });
    const pinned = page.locator('#table-list section').first();
    ok('the usual ones are there', /Customers/.test(await text(page, '#table-list section')));
    await page.getByRole('button', { name: 'Unpin Customers' }).click();
    ok('one comes off', !/Customers/.test(await pinned.innerText()), await pinned.innerText());
    // another screen and back, so it reads them again
    await go(page, 'keys');
    await go(page, 'tables');
    ok('and stays off', !/Customers/.test(await pinned.innerText()), await pinned.innerText());
  });
