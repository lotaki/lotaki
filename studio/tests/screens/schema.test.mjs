// The schema.
import { at, choose, go, group, settle, still, text, screens } from './help.mjs';

const screen = screens();

const inBranch = async (page, name) => {
  await page.locator('.scp summary').click();
  await page.locator('.brs button', { hasText: name }).click();
  await settle(page);
};

const detail = (page) => page.locator('.dtl');

const merge = async (page) => {
  await page.locator('.cfm summary').click();
  return page.locator('.cfm > .sbx').innerText();
};

const newBranch = async (page, name, from) => {
  await go(page, 'branches/new');
  if (from) await choose(page.getByRole('button', { name: /^Starts as/ }), from);
  await page.getByLabel('Name').fill(name);
  await page.getByRole('button', { name: 'Make it' }).click();
  await settle(page);
};

const writes = async (page, words) => {
  await go(page, 'queries/new');
  const may = page.getByLabel(/It may write/);
  if (!(await may.isChecked())) await may.check();
  await page.getByLabel('The query').fill(words);
  await page.getByLabel('The query').press('Control+Enter');
  await settle(page, 60);
  await page.getByRole('button', { name: /^Write \d+ change/ }).click();
};

/** What you look at under the columns, or next to the map. */
const look = async (page, name) => {
  const view = page.locator('.sfc .vws').getByRole('button', { name });
  if ((await view.getAttribute('aria-pressed')) !== 'true') await view.click();
};

const drop = async (page, column) => {
  await page.getByRole('button', { name: `Change ${column}`, exact: true }).click();
  await page.getByRole('menu').getByText('Drop it', { exact: true }).click();
  await settle(page);
};

screen('the schema and what uses it', async ({ open, ok }) => {
  const page = await open('schema', still);
  const plan = group(page, 'What the schema change would do');
  await newBranch(page, 'later', 'new-pricing');
  await go(page, 'queries/new');
  await page.getByLabel('The query').fill('source discount | sort ends, id');
  await page.keyboard.press('Control+Enter');
  await settle(page, 60);
  ok('empty ones come last here too', /31 December[^]*(Empty|None)/.test(await text(page, '.qan')), await text(page, '.qan'));
  await page.getByLabel(/It may write/).check();
  await page.getByLabel('The query').fill('update discount | where ends is null | set ends = "2027-01-31"');
  await page.keyboard.press('Control+Enter');
  await settle(page, 60);
  await page.getByRole('button', { name: /^Write \d+ change/ }).click();
  await page.getByLabel('The query').fill('source discount | sort ends desc, id');
  await page.keyboard.press('Control+Enter');
  await settle(page, 60);
  ok('a new column in a query', /31 January/.test(await text(page, '.qan')), await text(page, '.qan'));
  await go(page, 'schema/discount');
  await page.getByRole('button', { name: 'Change ends', exact: true }).click();
  await page.getByRole('menu').getByText('Unique', { exact: true }).click();
  await page.keyboard.press('Escape');
  ok('not unique, and says which', /In there more than once: .*31 January/.test(await plan.innerText()), await plan.innerText());
  await drop(page, 'ends');
  ok('dropped, so nothing else about it', (await plan.locator('li').count()) === 1, await plan.innerText());
  await go(page, 'branches/later/rows');
  ok('what you wrote in it still has its name', /Ends/.test(await text(page, '.dfr')), await text(page, '.dfr'));
  await go(page, 'tables/discount/1');
  ok('in the row too', /set Ends|Ends/.test(await page.locator('.rvl ol').innerText()), await page.locator('.rvl ol').innerText());

  await go(page, 'schema/ticket');
  await drop(page, 'topic');
  ok('an agent writes it', /An agent still writes it: triage/.test(await plan.innerText()), await plan.innerText());
  await page.getByRole('button', { name: 'Keep topic' }).click();
  await page.getByRole('button', { name: 'Change customer', exact: true }).click();
  await page.getByRole('menu').getByText('Unique', { exact: true }).click();
  await page.keyboard.press('Escape');
  ok('the first few of many', /and \d+ more/.test(await plan.innerText()), await plan.innerText());
  await page.getByRole('button', { name: 'Add a column' }).click();
  await page.locator('#column-name').fill('mood');
  await page.getByRole('button', { name: 'Add it' }).click();
  await page.getByRole('button', { name: 'Change mood', exact: true }).click();
  await page.getByRole('menu').getByText('Take it out again', { exact: true }).click();
  await settle(page);
  ok('only that one goes', !/mood/.test(await plan.innerText()) && /ticket\.customer unique/.test(await plan.innerText()), await plan.innerText());
  await look(page, 'Who may do what');
  await page.locator('.lmp summary').click();
  await page.locator('.lmp li button').first().click();
  await newBranch(page, 'last', 'later');
  await go(page, 'schema/ticket');
  await look(page, 'Who may do what');
  ok('a limit from before', (await page.locator('.srl li').count()) > 0 && !(await page.getByRole('button', { name: /^Take off/ }).count()));

  await inBranch(page, 'later');
  await go(page, 'branches/later/schema');
  await page.getByRole('button', { name: /^Take back: Make ticket/ }).click();
  await go(page, 'schema/note');
  await page.getByRole('button', { name: 'Add a column' }).click();
  await page.locator('#column-name').fill('mood');
  await page.getByRole('button', { name: 'Add it' }).click();
  // a branch of this one makes it personal, and then it can still be taken back
  await newBranch(page, 'sealing', 'later');
  await go(page, 'schema/note');
  await page.getByRole('button', { name: 'Change mood', exact: true }).click();
  await page.getByRole('menu').getByText('Personal', { exact: true }).click();
  await settle(page);
  await go(page, 'branches/sealing');
  await merge(page);
  await page.getByRole('button', { name: 'Merge it' }).click();
  await settle(page);
  await inBranch(page, 'later');
  await go(page, 'schema/note');
  await look(page, 'What it would do');
  ok('it came in', /Mark note\.mood as personal/.test(await text(page, '.stage')), await text(page, '.stage'));
  await page.getByRole('button', { name: 'Take back: Add note.mood' }).click();
  await settle(page);
  ok('with what was done to it', !/mood/.test(await text(page, '.stage')), await text(page, '.stage'));
  await page.getByRole('button', { name: 'Add a column' }).click();
  await page.locator('#column-name').fill('mood');
  await page.getByRole('button', { name: 'Add it' }).click();
  await newBranch(page, 'moody', 'later');
  await writes(page, 'update note | where id == "88" | set mood = "Good"');
  await inBranch(page, 'later');
  await writes(page, 'update note | where id == "71" | set mood = "Bad"');
  await go(page, 'branches/later/rows');
  ok('written in a new column', /Mood[^]*Bad/.test(await detail(page).innerText()));
  await go(page, 'branches/later/schema');
  await page.getByRole('button', { name: 'Take back: Add note.mood' }).click();
  await go(page, 'branches/later/rows');
  ok('it goes with the column', !/Bad/.test(await detail(page).innerText()), await detail(page).innerText());
  await go(page, 'branches/moody');
  await newBranch(page, 'both', 'new-pricing');
  await go(page, 'schema/note');
  await page.getByRole('button', { name: 'Add a column' }).click();
  await page.locator('#column-name').fill('kind');
  await page.getByRole('button', { name: 'Add it' }).click();
  await go(page, 'branches/both');
  await merge(page);
  await page.getByRole('button', { name: 'Merge it' }).click();
  await go(page, 'branches/new-pricing/schema');
  ok('one schema on top of the other', /Add discount\.ends[^]*Add note\.kind/.test(await text(page, '.pln')), await text(page, '.pln'));
  await inBranch(page, 'try-shorter-replies');
  await newBranch(page, 'drafts');
  await go(page, 'schema/ticket');
  await page.getByRole('button', { name: 'Change draft', exact: true }).click();
  await page.getByRole('menu').getByText('Unique', { exact: true }).click();
  await page.keyboard.press('Escape');
  ok('empty ones are not the same value', !/more than once: ,/.test(await plan.innerText()));
  await go(page, 'branches/moody/rows');
  ok('a branch made from it keeps what it wrote', /mood[^]*Good/.test(await detail(page).innerText()), await detail(page).innerText());

  await inBranch(page, 'main');
  await go(page, 'schema/view/map');
  await page.locator('.smc').first().focus();
  await page.locator('#schema-filter').focus();
  ok('leaving the map lights all of it', !(await page.locator('.smc.dim').count()));
});

screen('another column with the name of one that is gone', async ({ open, ok }) => {
  const page = await open('schema', still);
  const plan = group(page, 'What the schema change would do');
  /** What the menu of the column says is on. */
  const ticks = async (click) => {
    await page.getByRole('button', { name: 'Change ends', exact: true }).click();
    const menu = page.getByRole('menu');
    const on = await menu.locator('[aria-checked="true"]').allInnerTexts();
    if (click) await menu.getByText(click, { exact: true }).click();
    else await page.keyboard.press('Escape');
    await settle(page);
    return on.map((name) => name.trim()).join(', ');
  };
  const line = () => page.getByRole('group', { name: 'The columns of Discounts' }).getByRole('row').filter({ hasText: 'ends' });
  await newBranch(page, 'under', 'new-pricing');
  await writes(page, 'update discount | where id == 2 | set ends = "2027-01-31"');
  await go(page, 'schema/discount');
  await ticks('Unique');
  await ticks('Personal');
  ok('marked as changed', /new/.test(await line().first().getAttribute('class')));
  ok('both are on', (await ticks()) === 'Unique, Personal', await ticks());
  await ticks('Unique');
  ok('and one is off again', (await ticks('Unique')) === 'Personal' && (await plan.locator('li').count()) === 2, await plan.innerText());

  await inBranch(page, 'new-pricing');
  await go(page, 'branches/new-pricing/schema');
  await page.getByRole('button', { name: /^Take back: .*ends/ }).click();
  await go(page, 'schema/discount');
  await page.getByRole('button', { name: 'Add a column' }).click();
  await page.locator('#column-name').fill('ends');
  await page.getByRole('button', { name: 'Add it' }).click();
  await settle(page);

  await inBranch(page, 'under');
  await go(page, 'schema/discount');
  ok('the new one is only what it is', (await ticks()) === '' && !/unique|personal/.test(await line().first().innerText()), await line().first().innerText());
  ok('and this branch did nothing to it', !/new/.test(await line().first().getAttribute('class')), await line().first().getAttribute('class'));
  await look(page, 'What it would do');
  ok('and says why', (await plan.innerText()).split('new-pricing has another discount.ends now, and this was for the one before it. Take this back.').length === 3, await plan.innerText());
  await go(page, 'branches/under/rows');
  ok('what was written stays behind', /not kept, new-pricing doesn't have this column any more/.test(await detail(page).innerText()), await detail(page).innerText());
  await go(page, 'branches/under/schema');
  for (const name of [/^Take back: Make/, /^Take back: Mark/]) await page.getByRole('button', { name }).click();
  await settle(page);
  ok('nothing is left of it', !(await page.getByRole('button', { name: /^Take back/ }).count()));

  // dropping the old one doesn't say the new one is dropped
  await go(page, 'schema/discount');
  await ticks('Drop it');
  ok('dropped', (await page.getByRole('button', { name: 'Keep ends' }).count()) === 1);
  await inBranch(page, 'new-pricing');
  await go(page, 'branches/new-pricing/schema');
  await page.getByRole('button', { name: /^Take back: .*ends/ }).click();
  await go(page, 'schema/discount');
  await page.getByRole('button', { name: 'Add a column' }).click();
  await page.locator('#column-name').fill('ends');
  await choose(page.getByRole('button', { name: /^Kind/ }), 'date');
  await page.getByRole('button', { name: 'Add it' }).click();
  await settle(page);
  await inBranch(page, 'under');
  await go(page, 'schema/discount');
  ok('the new one is still there', !(await page.getByRole('button', { name: 'Keep ends' }).count()) && (await page.getByRole('button', { name: 'Change ends', exact: true }).count()) === 1);
});

screen('the map of the tables', async ({ open, ok }) => {
  const page = await open('schema', still);
  ok('every table is on it', (await page.locator('.smc').count()) === 30);
  const ends = await page.locator('.smc').evaluateAll((all) => [...new Set(all.map((e) => e.offsetLeft + e.offsetWidth))].sort((a, b) => b - a));
  ok('the last cards end where the line does', ends[0] === (await page.locator('.sml').evaluate((e) => e.offsetWidth)) && ends[0] - ends[1] > 20, ends);
  const cut = await page.locator('.smc span').evaluateAll((all) => all.filter((e) => e.scrollWidth > e.clientWidth).map((e) => e.innerText));
  ok('and every name fits', !cut.length, cut);
  const lines = page.locator('.sml svg path');
  ok('with a line for each link', (await lines.count()) === 24, await lines.count());
  await page.locator('.smc[data-table="invoice"]').hover();
  ok('pointing at one shows its links', (await page.locator('.sml path.on').count()) === 4 && (await page.locator('.smc.dim').count()) > 20);
  await page.mouse.move(700, 5);
  ok('and then all of them again', !(await page.locator('.sml path.dim').count()));
  await page.locator('.smc[data-table="refund"]').focus();
  ok('with the keyboard too', (await page.locator('.sml path.on').count()) === 1);
  await page.keyboard.press('Enter');
  await settle(page);
  const details = page.locator('.smd');
  ok('what it has shows next to the map', /Refunds/.test(await details.innerText()) && at(page) === 'schema/view/map', await details.innerText());
  ok('its lines stay lit', (await page.locator('.sml path.on').count()) === 1);
  await page.getByRole('button', { name: 'Close the details' }).click();
  ok('or not', !(await details.count()) && !(await page.locator('.sml path.on').count()));
  await page.locator('.smc[data-table="refund"]').click();
  await page.getByRole('link', { name: 'Open in a tab' }).click();
  ok('it opens', (await text(page, '.tab.on')) === 'Refunds', await text(page, '.tab.on'));
  const inside = () =>
    page.evaluate(() => {
      const box = document.querySelector('.tll > div').getBoundingClientRect();
      const one = document.querySelector('.tll [aria-current]')?.getBoundingClientRect();
      return !!one && one.top >= box.top && one.bottom <= box.bottom;
    });
  ok('the list goes there', await inside());
  await go(page, 'schema/address');
  ok('and back up', await inside());
  const find = page.locator('#schema-filter');
  await find.fill('invo');
  ok('finds a table', (await page.locator('.tll li').count()) === 2);
  await find.fill('triage');
  await page.locator('.tll').getByRole('link', { name: 'triage' }).click();
  ok('or an agent', /agent triage/.test(await text(page, '.sch')) && !(await page.locator('.smw').count()));
  await find.fill('zzz');
  ok('or nothing', /Nothing is called that/.test(await text(page, '.tll')));
  await page.getByRole('link', { name: 'Customers' }).first().click();
  ok('what an agent reads leads to the table', (await text(page, '.tab.on')) === 'Customers');
});

screen('one table of the schema', async ({ open, ok }) => {
  const page = await open('schema/ticket', still);
  const columns = page.locator('.scl');
  const code = page.locator('.sco pre');
  ok('its columns', /subject\s+Text[^]*status\s+Choice[^]*customer\s+Link to Customers/.test(await columns.innerText()), await columns.innerText());
  ok('next to the code there is no room for who writes it', !/Outsiders too/.test(await columns.innerText()));
  await page.setViewportSize({ width: 1600, height: 900 });
  ok('who writes from outside', /Outsiders too/.test(await columns.innerText()));
  await page.setViewportSize({ width: 1440, height: 900 });
  ok('only looks on main', !(await columns.getByRole('button').count()) && /only shows it/.test(await text(page, '.sfc .pnh [role=status]')));
  await columns.locator('tbody tr', { hasText: 'customer' }).first().hover();
  ok('the code lights up with it', /customer: /.test(await code.locator('.hot').innerText()));
  await page.mouse.move(700, 5);
  ok('and goes out', !(await code.locator('.hot').count()));
  await go(page, 'schema/manual');
  ok('an edit that merges', /merge/.test(await code.innerText()));
  await go(page, 'schema/seat');
  await look(page, /^Links/);
  ok('two keys', /one row for each/.test(await text(page, '.lnk')) && (await columns.innerText()).length > 0);
  await go(page, 'schema/label');
  await look(page, /^Links/);
  ok('one with no links', /isn't linked to anything/.test(await text(page, '.sfc')));
  await go(page, 'schema/invoice');
  await look(page, /^Links/);
  await page.locator('.lnk').getByRole('link', { name: 'Payments' }).click();
  ok('links go on', (await text(page, '.tab.on')) === 'Payments');
  await page.getByRole('link', { name: 'See the rows' }).click();
  ok('to the rows too', at(page) === 'tables/payment');
  await go(page, 'schema/invoice');
  await page.getByRole('link', { name: 'Try a change' }).click();
  ok('a change starts with a branch', at(page) === 'branches/new');
});

screen('changing the schema in a branch', async ({ open, ok }) => {
  const page = await open('branches/new', still);
  await page.getByLabel('Name').fill('shape');
  await page.getByRole('button', { name: 'Make it' }).click();
  await go(page, 'schema/customer');
  const plan = group(page, 'What the schema change would do');
  const change = async (column, what) => {
    await page.getByRole('button', { name: `Change ${column}`, exact: true }).click();
    await page.getByRole('menu').getByText(what, { exact: true }).click();
    if (await page.getByRole('menu').count()) await page.keyboard.press('Escape');
    await settle(page);
  };
  const adds = page.getByRole('button', { name: 'Add a column' });
  await adds.click();
  await adds.click();
  ok('the same button closes it', !(await page.locator('#column-name').count()));
  await adds.click();
  await page.locator('#column-name').fill('Name');
  ok('not one that is there', /already/.test(await text(page, '.ncl')) && (await page.getByRole('button', { name: 'Add it' }).isDisabled()));
  await page.locator('#column-name').press('Enter');
  await page.locator('#column-name').fill('How it goes');
  await choose(page.locator('.ncl .slt'), 'choice');
  ok('choices need two', await page.getByRole('button', { name: 'Add it' }).isDisabled());
  await page.locator('#column-choices').fill('Well, Badly, , Well');
  await page.getByRole('button', { name: 'Add it' }).click();
  ok('it is in the plan', /Add customer\.how_it_goes/.test(await plan.innerText()), await plan.innerText());
  await look(page, 'Difference with main');
  ok('and in the code', /how_it_goes/.test(await page.locator('.sco .new').first().innerText()));
  await look(page, /^What it would do/);
  ok('the list says so', (await page.locator('.tll .chd').count()) === 1);
  await page.getByRole('button', { name: 'Add a column' }).click();
  await page.locator('#column-name').fill('since');
  await choose(page.locator('.ncl .slt'), 'date');
  await page.getByRole('button', { name: 'Add it' }).click();
  await change('since', 'Take it out again');
  ok('taken out again', !/since/.test(await text(page, '.scl')));
  await change('name', 'Unique');
  ok('unique has a plan', /unique/i.test(await plan.innerText()), await plan.innerText());
  await change('name', 'Unique');
  await change('name', 'Personal');
  ok('sealed', /Text, personal/.test(await text(page, '.scl')), await text(page, '.scl'));
  await change('name', 'Personal');
  await change('plan', 'Drop it');
  ok('dropping loses data', (await plan.locator('.loses').count()) === 1 && /Dropped in shape/.test(await text(page, '.scl')), await plan.innerText());
  await look(page, 'Difference with main');
  const old = page.locator('.sco .old');
  ok('the code shows the old line, without a number', /plan: /.test(await old.innerText()) && !(await old.locator('i').innerText()), await old.innerText());
  await look(page, /^What it would do/);
  await page.getByRole('button', { name: 'Keep plan' }).click();
  ok('or keep it', !(await plan.locator('.loses').count()));
  await change('plan', 'Drop it');
  await go(page, 'tables/customer');
  ok('the table has the columns', (await page.locator('th[data-column="how_it_goes"]').count()) === 1 && !(await page.locator('th[data-column="plan"]').count()));
  await go(page, 'branches/shape/schema');
  ok('it asks first', /loses data/.test(await merge(page)));
  await page.keyboard.press('Escape');
  await page.getByLabel(/I know this loses data/).check();
  ok('and then it can', /Merge it/.test(await merge(page)));
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: /Take back: .*plan/ }).click();
  ok('or you take it back', !(await plan.locator('.loses').count()));

  await go(page, 'schema/customer');
  await look(page, 'Who may do what');
  await page.locator('.lmp summary').click();
  for (let i = 0; i < 3; i++) await page.locator('.lmp li button').first().click();
  ok('three limits', (await page.locator('.srl .new').count()) === 3 && !(await page.locator('.lmp').count()));
  await page.getByRole('button', { name: /^Take off/ }).first().click();
  ok('two', (await page.locator('.srl .new').count()) === 2);
  ok('and you stay where you are', (await page.locator('.sfc .vws').getByRole('button', { name: 'Who may do what' }).getAttribute('aria-pressed')) === 'true');
  await look(page, 'What it would do');
  await page.getByRole('button', { name: /^Take back/ }).first().click();
  await change('plan', 'Drop it');
  await page.getByLabel(/I know this loses data/).check();
  await go(page, 'schema/invoice');
  await change('customer', 'Unique');
  ok('it can not be unique', (await plan.locator('.stuck').count()) === 1, await plan.innerText());
  await go(page, 'branches/shape');
  ok('so it can not merge', /can’t go in like this/.test(await merge(page)));
});

/** Where the map is, and how big. */
const place = (page) =>
  page.locator('.sml').evaluate((e) => {
    const { left, top, width } = e.getBoundingClientRect();
    return { left: Math.round(left), top: Math.round(top), width: Math.round(width) };
  });

screen('moving over the map', async ({ open, ok }) => {
  const page = await open('schema', still);
  const map = group(page, 'The map of your tables');
  const zoom = () => text(page, '.zms');
  const first = await place(page);
  const box = await map.boundingBox();
  const spot = [box.x + 20, box.y + box.height - 20];
  await page.mouse.move(...spot);
  await page.mouse.down();
  await page.mouse.move(spot[0] + 70, spot[1] - 50, { steps: 5 });
  await page.mouse.up();
  const pulled = await place(page);
  ok('you pull it along', Math.abs(pulled.left - first.left - 70) < 3 && Math.abs(first.top - pulled.top - 50) < 3, [first, pulled]);
  ok('and that opens nothing', !(await page.locator('.smd').count()));
  const card = await page.locator('.smc[data-table="invoice"]').boundingBox();
  await page.mouse.move(card.x + 20, card.y + 10);
  await page.mouse.down();
  await page.mouse.move(card.x + 60, card.y + 40, { steps: 5 });
  await page.mouse.up();
  ok('also from a card', !(await page.locator('.smd').count()) && (await place(page)).left > pulled.left);
  const before = await place(page);
  await page.mouse.wheel(30, 40);
  await settle(page, 60);
  const rolled = await place(page);
  ok('the wheel moves it', rolled.left < before.left && rolled.top < before.top && rolled.width === before.width, [before, rolled]);
  await page.keyboard.down('Control');
  await page.mouse.wheel(0, -100);
  await page.keyboard.up('Control');
  await settle(page, 60);
  ok('with Ctrl it zooms', (await place(page)).width > rolled.width, await zoom());
  await page.getByRole('button', { name: 'Show all of it' }).click();
  const all = await place(page);
  ok('all of it', all.left >= box.x && all.left + all.width <= box.x + box.width + 1, all);
  const percent = async () => Number((await zoom()).match(/\d+/)[0]);
  const from = await percent();
  await page.getByRole('button', { name: 'Zoom in' }).click();
  const more = await percent();
  await page.getByRole('button', { name: 'Zoom out' }).click();
  ok('the buttons', more > from && (await percent()) < more, [from, more, await percent()]);
  await page.locator('.smc').first().focus();
  await page.keyboard.press('+');
  const up = await percent();
  await page.keyboard.press('-');
  ok('and the keys', up > (await percent()), [up, await percent()]);
  await page.keyboard.press('=');
  ok('= is + without Shift', (await percent()) === up, [up, await percent()]);
  await page.keyboard.press('0');
  ok('0 shows all of it', (await percent()) === from, await percent());
  const still1 = await place(page);
  for (const key of ['ArrowRight', 'ArrowDown']) await page.keyboard.press(key);
  const moved = await place(page);
  ok('the arrows move it', moved.left < still1.left && moved.top < still1.top, [still1, moved]);
  for (const key of ['ArrowLeft', 'ArrowUp']) await page.keyboard.press(key);
  ok('and back', (await place(page)).left === still1.left && (await place(page)).top === still1.top, [still1, await place(page)]);
  await page.keyboard.press('a');
  await page.keyboard.press('Control+=');
  ok('another key does nothing', (await place(page)).left === still1.left);

  // two fingers. The browser gives each its own events
  const small = await place(page);
  await map.evaluate((e) => {
    const { left, top } = e.getBoundingClientRect();
    const touch = (type, pointerId, x) =>
      e.dispatchEvent(new PointerEvent(type, { pointerId, clientX: left + x, clientY: top + 300, bubbles: true }));
    touch('pointerdown', 11, 300);
    touch('pointerdown', 12, 400);
    touch('pointermove', 12, 500);
    touch('pointermove', 13, 100);
    touch('pointerup', 11, 300);
    touch('pointercancel', 12, 500);
  });
  await settle(page, 60);
  ok('two fingers zoom', (await place(page)).width > small.width * 1.5, [small, await place(page)]);
  await page.locator('.pct').click();
  ok('the number brings it back to its own size', (await percent()) === 100, await percent());
  // what the browser scrolls by itself would move the map away from its lines
  ok('and nothing scrolls it', (await map.evaluate(async (e) => {
    e.scrollTo(50, 50);
    await new Promise((done) => setTimeout(done, 100));
    return e.scrollLeft + e.scrollTop;
  })) === 0);
});

screen('a card at the edge of the map', async ({ open, ok }) => {
  const page = await open('schema', { ...still, width: 1100 });
  const cards = page.locator('.smc');
  const box = await group(page, 'The map of your tables').boundingBox();
  const hidden = await cards.evaluateAll(
    (all, right) => all.findIndex((e) => e.getBoundingClientRect().right > right),
    box.x + box.width,
  );
  ok('some are outside of it', hidden >= 0, hidden);
  await cards.nth(hidden).focus();
  await page.keyboard.press('Enter');
  await settle(page, 300);
  const [one, map] = await Promise.all([cards.nth(hidden).boundingBox(), group(page, 'The map of your tables').boundingBox()]);
  ok('it comes into sight', one.x >= map.x && one.x + one.width <= map.x + map.width, [one, map]);
  await page.setViewportSize({ width: 1440, height: 900 });
  await settle(page);
  const wide = (await page.locator('.smd').boundingBox()).width;
  await page.getByRole('separator', { name: 'Width of the details' }).focus();
  await page.keyboard.press('ArrowRight');
  ok('the details get smaller', (await page.locator('.smd').boundingBox()).width < wide);
  const next = await page.evaluate(({ x, y, width, height }) => {
    for (let at = 10; at < width * height; at += 37) {
      const spot = [x + (at % width), y + Math.floor(at / width) * 9 + 6];
      if (document.elementFromPoint(...spot)?.matches('.smw, .sml, .sml svg')) return spot;
    }
  }, await group(page, 'The map of your tables').boundingBox());
  await page.mouse.click(...next);
  ok('a click next to the cards closes them', !(await page.locator('.smd').count()));
});

screen('the changes, from the map', async ({ open, ok }) => {
  const page = await open('schema/view/map', { ...still, scope: 'Acme@new-pricing' });
  await page.locator('.plp summary').click();
  const plan = group(page, 'What the schema change would do');
  ok('all of them', /Add discount\.ends/.test(await plan.innerText()), await plan.innerText());
  await plan.getByRole('button', { name: /^Take back/ }).first().click();
  await settle(page);
  ok('you can take one back there', !(await page.locator('.plp').count()));
  await page.getByRole('tab', { name: 'The map' }).click();
  await page.locator('.kyp summary').click();
  ok('it says how to move the map', /On the map: zoom/.test(await text(page, '.kys')));
});

screen('a change of the schema that goes wrong, and one on the map', async ({ open, ok }) => {
  const page = await open('schema/customer', { ...still, scope: 'Acme@new-pricing' });
  await look(page, 'Who may do what');
  await page.evaluate(() => {
    const real = Object.hasOwn;
    Object.hasOwn = () => {
      Object.hasOwn = real;
      return false;
    };
  });
  await page.locator('.lmp summary').click();
  await page.locator('.lmp li button').first().click();
  ok('it says why', /no limit called/.test(await text(page, '.said')), await text(page, '.said'));
  ok('and nothing changed', !(await page.locator('.srl .new').count()));
  await page.keyboard.press('Escape');
  await drop(page, 'plan');
  await go(page, 'schema/view/map');
  await page.locator('.smc[data-table="customer"]').click();
  const gone = page.locator('.smd .gone');
  ok('the map shows what is dropped, and only looks', /plan/.test(await gone.innerText()) && !(await gone.getByRole('button').count()), await gone.innerText());
});
