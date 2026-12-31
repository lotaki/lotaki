// Changing a row: every kind of field, next to the grid and in it, and what can't be changed.
import { active, at, focused, go, said, screens, settle, still, text } from './help.mjs';

const screen = screens();

/** One field of the row that's open. */
const fieldOf = (page, name) =>
  page.locator('.rvf dl > div').filter({ has: page.locator('dt', { hasText: new RegExp(`^${name}`) }) });
const shown = (page, name) => fieldOf(page, name).locator('dd').innerText();
const start = (page, name) => fieldOf(page, name).getByRole('button').click();
const typing = (page) => page.locator('.rv .ed');
const pick = async (page, words) => {
  await page.locator('.pkr').getByRole('option', { name: words }).first().click();
  await settle(page);
};

screen('every field of a row', async ({ open, ok }) => {
  const page = await open('tables/ticket/1042', still);
  const ids = await page.locator('.rvf [data-field]').evaluateAll((all) => all.map((e) => e.dataset.field));
  ok('each one you can change says so', ids.join() === 'subject,status,customer,topic,body,draft', ids);

  await start(page, 'Subject');
  ok('it opens with everything picked', await typing(page).evaluate((e) => e.selectionEnd === e.value.length && e.value.length > 0));
  await typing(page).fill('Charged three times');
  await page.keyboard.press('Enter');
  await settle(page);
  ok('Enter saves', /^Charged three times/.test(await shown(page, 'Subject')) && /Charged three times/.test(await text(page, '.rv h2')), await shown(page, 'Subject'));
  ok('and the focus stays', /change Subject/.test(await active(page)), await active(page));
  ok('the grid has it too', (await page.locator('.gb tr.on').innerText()).includes('Charged three times'));

  await start(page, 'Subject');
  await typing(page).fill('Never mind');
  await page.keyboard.press('Escape');
  await settle(page);
  ok('Escape leaves it, and the row stays open', /^Charged three times/.test(await shown(page, 'Subject')) && at(page) === 'tables/ticket/1042', at(page));

  await start(page, 'Body');
  const one = (await typing(page).boundingBox()).height;
  await typing(page).fill('One');
  await page.keyboard.press('Shift+Enter');
  await page.keyboard.type('two');
  await page.keyboard.press('Shift+Enter');
  await page.keyboard.type('three');
  await page.keyboard.press('Shift+Enter');
  await page.keyboard.type('four');
  ok('text gets the lines it needs', (await typing(page).inputValue()) === 'One\ntwo\nthree\nfour' && (await typing(page).boundingBox()).height > 80, one);
  await page.keyboard.press('Tab');
  await settle(page);
  ok('Tab saves and goes on', /One\s+two/.test(await shown(page, 'Body')) && (await typing(page).getAttribute('aria-label')) === 'Draft of 1042', await shown(page, 'Body'));
  await typing(page).fill('Hello');
  await page.keyboard.press('Shift+Tab');
  await settle(page);
  ok('and back', (await shown(page, 'Draft')).startsWith('Hello') && (await typing(page).getAttribute('aria-label')) === 'Body of 1042');
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await settle(page);
  ok('after the last one it ends', !(await typing(page).count()) && /change Draft/.test(await active(page)), await active(page));

  await start(page, 'Draft');
  await typing(page).fill('Hello again');
  await page.locator('#row-filter').click();
  await settle(page);
  ok('leaving it saves too, and the focus is where you clicked', (await shown(page, 'Draft')).startsWith('Hello again') && (await focused(page, '#row-filter')), await active(page));
  await start(page, 'Draft');
  await typing(page).fill('');
  await page.locator('.rvh .rvn').click();
  await settle(page);
  ok('an empty one is empty', (await shown(page, 'Draft')).startsWith('Empty') && /is now empty/.test(await said(page)), await shown(page, 'Draft'));
});

screen('links, choices and tags of a row', async ({ open, ok }) => {
  const page = await open('tables/ticket/1042', still);
  await start(page, 'Customer');
  ok('you can look for the other row', (await page.locator('.pkr input').count()) === 1);
  await page.keyboard.type('Lumen');
  await page.keyboard.press('Enter');
  await settle(page);
  ok('it links there', /Lumen Yoga/.test(await shown(page, 'Customer')) && /Customer of 1042 is now Lumen Yoga/.test(await said(page)), await shown(page, 'Customer'));
  ok('the button keeps the focus', (await active(page)) === 'Change Customer of 1042', await active(page));
  await start(page, 'Customer');
  await pick(page, /Unknown sender/);
  ok('or nowhere', /Unknown sender/.test(await shown(page, 'Customer')), await shown(page, 'Customer'));
  await start(page, 'Customer');
  await page.keyboard.press('Escape');
  await settle(page);
  await start(page, 'Customer');
  await pick(page, /Unknown sender/);
  ok('the same again is no change', !(await typing(page).count()));
  await start(page, 'Customer');
  await pick(page, /Harbor Books/);
  await fieldOf(page, 'Customer').getByRole('link').click();
  await settle(page);
  ok('the link still leads to it', at(page) === 'tables/customer/1', at(page));

  await start(page, 'Name');
  await typing(page).fill('');
  await page.keyboard.press('Enter');
  await settle(page);
  ok('a row without its name has its key', /Customer 1/.test(await text(page, '.rv h2')), await text(page, '.rv h2'));

  await go(page, 'tables/manual');
  await page.locator('.gb td.ky').first().click();
  await settle(page, 400);
  await start(page, 'Tags');
  await typing(page).fill(' refunds, cards,refunds , ');
  await page.keyboard.press('Enter');
  await settle(page);
  ok('tags, each of them once', (await fieldOf(page, 'Tags').locator('.set span').allInnerTexts()).join() === 'refunds,cards', await shown(page, 'Tags'));
  await start(page, 'Tags');
  await typing(page).fill(' , ');
  await page.keyboard.press('Enter');
  await settle(page);
  ok('or none', (await shown(page, 'Tags')).startsWith('Empty'), await shown(page, 'Tags'));
});

screen('amounts and dates of a row', async ({ open, ok }) => {
  const page = await open('tables/invoice/INV-2207', still);
  await start(page, 'Amount');
  for (const wrong of ['a lot', '1,5', '-3', '1.234']) {
    await typing(page).fill(wrong);
    await page.keyboard.press('Enter');
    await settle(page, 60);
    ok(`${wrong} isn't an amount`, (await typing(page).getAttribute('aria-invalid')) === 'true' && /Type an amount/.test(await said(page)), await said(page));
  }
  await typing(page).fill('$1,250.5');
  ok('typing clears that', (await typing(page).getAttribute('aria-invalid')) === null);
  await page.keyboard.press('Enter');
  await settle(page);
  ok('an amount', (await shown(page, 'Amount')).startsWith('$1,250.50'), await shown(page, 'Amount'));
  await start(page, 'Amount');
  await typing(page).fill('1250.50');
  await page.keyboard.press('Enter');
  await settle(page);
  ok('the same amount in another way is no change', (await page.locator('.rvl ol li').count()) > 0 && !(await typing(page).count()));

  await go(page, 'tables/renewal');
  await page.locator('.gb td.ky').first().click();
  await settle(page, 400);
  await start(page, 'Due');
  await typing(page).fill('2027-02-14');
  await page.keyboard.press('Enter');
  await settle(page);
  ok('a date', (await shown(page, 'Due')).startsWith('14 February 2027'), await shown(page, 'Due'));
  await start(page, 'Due');
  // only the day is gone, so it's half a date
  await page.keyboard.press('Backspace');
  await page.keyboard.press('Enter');
  await settle(page, 60);
  ok('half a date stays open', (await typing(page).count()) === 1 && /not finished/.test(await said(page)), await said(page));
  await page.keyboard.press('Escape');
  await settle(page);
  ok('and Escape brings it back', (await shown(page, 'Due')).startsWith('14 February 2027'));
});

screen('what you can not change in a row', async ({ open, ok }) => {
  const page = await open('tables/ticket/1042', still);
  const why = (name) => fieldOf(page, name).locator('dd > span').getAttribute('data-tip');
  ok('a date it fills in', /fills itself in/.test(await why('Arrived')));
  await fieldOf(page, 'Arrived').locator('dd > span').hover();
  await page.locator('.tip').waitFor();
  ok('you see why', /fills itself in/.test(await page.locator('.tip').innerText()));
  for (const [route, field, words] of [
    ['login/12', 'Result', /time series/],
    ['plan/1', 'Name', /Every tenant/],
    ['seat/1-1', 'Contact', /part of the key/],
    ['saved_answer/1', 'Used', /counter/],
  ]) {
    await go(page, `tables/${route}`);
    const says = await fieldOf(page, field).locator('dd').evaluate((e) => e.querySelector('[data-tip]')?.dataset.tip ?? e.innerText);
    ok(`${route} ${field}`, words.test(says), says);
  }
  await go(page, 'tables/customer/1');
  ok('a sealed one says so itself', (await why('Email')) === null && /Personal/.test(await shown(page, 'Email')));
  const branch = await open('tables/invoice/INV-2207', { ...still, scope: 'Acme@december-refunds' });
  ok('and a branch that waits', !(await branch.locator('.rvf [data-field]').count()) && !(await branch.locator('.rvf dd > span[data-tip]').count()));
});

screen('links and amounts in the grid', async ({ open, ok }) => {
  const page = await open('tables/invoice', still);
  const cell = (column) => page.locator(`.gb tbody tr[aria-rowindex="2"] td`).nth(column);
  const columns = await page.locator('.gb thead th').allInnerTexts();
  const nth = (name) => columns.findIndex((c) => c.trim().startsWith(name));
  await cell(nth('Customer')).focus();
  await page.keyboard.press('F2');
  await page.keyboard.type('Quiet');
  await page.keyboard.press('Enter');
  await settle(page);
  ok('a link', /Quiet Library/.test(await cell(nth('Customer')).innerText()), await cell(nth('Customer')).innerText());
  await cell(nth('Amount')).focus();
  await page.keyboard.press('F2');
  await page.locator('.gb .ed').fill('x');
  await page.keyboard.press('Enter');
  await settle(page, 60);
  ok('a wrong amount stays open', (await page.locator('.gb .ed[aria-invalid]').count()) === 1);
  await page.locator('.gb .ed').fill('7');
  await page.keyboard.press('Tab');
  await settle(page);
  ok('an amount', /\$7\.00/.test(await cell(nth('Amount')).innerText()), await cell(nth('Amount')).innerText());
});

screen('a row on a phone', async ({ open, ok }) => {
  const page = await open('tables/ticket/1042', { width: 390, height: 800, ...still });
  for (const name of ['Subject', 'Status', 'Customer', 'Draft']) {
    await start(page, name);
    const { width, height } = await typing(page).boundingBox();
    ok(`${name} is big enough to touch`, height >= 44 && width > 180, [width, height]);
    await page.keyboard.press('Escape');
    await settle(page);
  }
});
