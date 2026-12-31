// Branches.
import { at, choose, focused, go, group, settle, still, text, screens } from './help.mjs';

const screen = screens();

/** How many rows the grid has, drawn or not. */
const gridRows = async (page) =>
  (await page.getByRole('grid').getAttribute('aria-rowcount')) - 1;

const inBranch = async (page, name) => {
  await page.locator('.scp summary').click();
  await page.locator('.brs button', { hasText: name }).click();
  await settle(page);
};

const detail = (page) => page.locator('.bdt');

const merge = async (page) => {
  await page.locator('.cfm summary').click();
  return page.locator('.cfm > .sbx').innerText();
};

const newBranch = async (page, name, from) => {
  await go(page, 'branches/new');
  if (from) await choose(page.locator('.nbr .slt').first(), from);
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

const drop = async (page, column) => {
  await page.getByRole('button', { name: `Change ${column}`, exact: true }).click();
  await page.getByRole('menu').getByText('Drop it', { exact: true }).click();
  await settle(page);
};

screen('the branch you are in', async ({ open, ok }) => {
  const page = await open('tables/invoice', still);
  const list = page.locator('.scp');
  const bar = group(page, "The branch you're in");
  ok('starts on main', /main$/.test(await text(page, '.scp small')) && !(await bar.count()));
  await list.locator('summary').click();
  const words = await list.innerText();
  ok('lists them all', /new-pricing[^]*yearly-only[^]*try-shorter-replies[^]*december-refunds/.test(words), words);
  await page.keyboard.press('Escape');
  ok('Escape closes it', !(await list.evaluate((e) => e.open)) && (await focused(page, '.scp summary')));
  await page.keyboard.press('Escape');
  await inBranch(page, 'new-pricing');
  ok('says where you are', /14 rows and 1 schema change different from main/.test(await bar.innerText()), await bar.innerText());
  ok('and in the title', /as they are in new-pricing/.test(await text(page, '.hd1')));
  const cell = page.locator('td.dif').first();
  ok('changed cells have a mark', (await page.locator('td.dif').count()) === 8);
  ok('which says what was there', /^Was \$/.test(await cell.getAttribute('data-tip')), await cell.getAttribute('data-tip'));
  ok('the list shows which tables', (await page.locator('.tll .chd').count()) === 3);
  const rows = await gridRows(page);
  ok('rows from after it started are missing', rows < 96, rows);
  ok('the list counts the same', (await page.locator('.tll .on small').innerText()) === `${rows}`);
  ok('others write to main', await page.locator('.gt .lvb').isEnabled());
  await go(page, 'agents');
  ok('agents are the same in all', /Agents belong to Acme/.test(await bar.innerText()));
  await go(page, 'tables/invoice');
  await bar.getByRole('button', { name: 'Leave new-pricing' }).click();
  await settle(page);
  ok('back on main', !(await bar.count()) && !(await page.locator('td.dif').count()) && (await gridRows(page)) === 96);
  await list.locator('summary').click();
  await list.getByRole('link', { name: 'New branch' }).click();
  ok('a new one from the list', at(page) === 'branches/new' && !(await list.evaluate((e) => e.open)));
  await page.locator('.scp summary').click();
  await page.getByRole('button', { name: 'Globex' }).click();
  await list.locator('summary').click();
  const theirs = await list.innerText();
  ok('another tenant has none of them', /The real rows of Globex/.test(theirs) && !/new-pricing/.test(theirs), theirs);
  await list.locator('.brs button').click();
});

screen('making a branch', async ({ open, ok }) => {
  const page = await open('branches/new', still);
  const name = page.getByLabel('Name');
  const make = page.getByRole('button', { name: 'Make it' });
  ok('it needs a name', await make.isDisabled());
  await name.fill('Main');
  ok('not that one', (await make.isDisabled()) && /already, or Studio uses that word/.test(await text(page, '.nbr')));
  await name.press('Enter');
  ok('not with Enter either', at(page) === 'branches/new');
  await name.fill(' Try it, OUT!');
  ok('writes it like in code', (await name.inputValue()) === 'try-it-out-');
  await choose(page.getByRole('button', { name: 'Goes away' }).or(page.locator('.nbr .slt').last()), '');
  await make.click();
  await settle(page);
  ok('you are in it', /try-it-out/.test(await text(page, '.scp small')) && /You're in it/.test(await text(page, '.bmp ul')));
  ok('with nothing in it', /Nothing has changed in it yet/.test(await detail(page).innerText()));
  ok('kept', /Kept until you throw it away/.test(await detail(page).innerText()));
  await page.getByRole('button', { name: 'Let it go in 7 days' }).click();
  ok('or not', /Goes away in 7 days/.test(await detail(page).innerText()));
  await page.getByRole('button', { name: 'Keep it' }).click();
  ok('nothing to merge', /Nothing has changed in it yet/.test(await merge(page)));
  await page.keyboard.press('Escape');

  await go(page, 'branches/new');
  await choose(page.locator('.nbr .slt').first(), 'main');
  await choose(page.locator('.nbr .slt').first(), 'new-pricing');
  await name.fill('on-top');
  await make.click();
  await settle(page);
  ok('made from another one', /from new-pricing/.test(await detail(page).innerText()), await detail(page).innerText());
  await go(page, 'tables/discount');
  ok('it has what that one has', (await page.locator('th[data-column="ends"]').count()) === 1);
  await go(page, 'branches/on-top');
  await page.getByRole('button', { name: 'Back to main' }).click();
  ok('back to main', /main$/.test(await text(page, '.scp small')));
  await page.getByRole('button', { name: 'Work in it' }).click();
  await page.getByRole('button', { name: 'Throw away on-top' }).click();
  ok('gone, and you are in its parent', /Thrown away/.test(await detail(page).innerText()) && /new-pricing/.test(await text(page, '.scp small')));
  await go(page, 'branches');
  await page.locator('.bgn').getByRole('link', { name: 'on-top' }).click();
  await page.getByRole('button', { name: 'Bring it back' }).click();
  ok('and back', /on-top/.test(await text(page, '.bmp')) && !(await page.locator('.bgn').count()));
  await go(page, 'branches/nope');
  ok('an address without a branch says so', /no branch called nope/.test(await text(page, '.emp')));
});

screen('merging a branch', async ({ open, ok }) => {
  const page = await open('branches', still);
  ok('the first one waits', /yearly-only was made from it/.test(await merge(page)));
  await page.keyboard.press('Escape');
  ok('it can not go before that', await page.getByRole('button', { name: 'Throw away new-pricing' }).isDisabled());
  await go(page, 'branches/yearly-only');
  const asks = await merge(page);
  ok('says what goes in', /^Merge into new-pricing\s+2 rows go in at once, or not at all/.test(asks) && !/jobs/.test(asks), asks);
  await page.getByRole('button', { name: 'Merge it' }).click();
  ok('merged', /Merged into new-pricing/.test(await detail(page).innerText()));
  await go(page, 'branches/new-pricing');
  ok('both sides changed one', /main changed 1 row that this branch changed too/.test(await merge(page)));
  await page.keyboard.press('Escape');
  const clash = group(page, 'Invoice INV-2271').getByRole('button');
  ok('you see both', /billing/.test(await clash.first().innerText()) && /by Jo/.test(await clash.last().innerText()));
  await clash.first().click();
  ok('and choose', (await clash.first().getAttribute('aria-pressed')) === 'true');
  await clash.last().click();
  ok('or change your mind', (await clash.first().getAttribute('aria-pressed')) === 'false');
  ok('nothing left to choose', !/to choose/.test(await page.locator('.bml[aria-current]').innerText()));
  await page.getByRole('button', { name: 'Bring it up to date' }).click();
  ok('from now on', /from main just now/.test(await detail(page).innerText()) && !(await page.locator('.clh').count()), await detail(page).innerText());
  await page.getByRole('button', { name: 'Work in it' }).click();
  ok('jobs start then', /jobs start then, once/.test(await merge(page)));
  await page.getByRole('button', { name: 'Merge it' }).click();
  ok('you are on main again', /main$/.test(await text(page, '.scp small')));
  await go(page, 'tables/invoice/INV-2271');
  ok('main has the rows', /\$86\.00/.test(await text(page, '.stage')) && /Jo/.test(await page.locator('.rvl ol').innerText()));
  await go(page, 'tables/discount');
  ok('and the column', (await page.locator('th[data-column="ends"]').count()) === 1);
  await go(page, 'schema/discount');
  ok('the schema too', /ends/.test(await text(page, '.scl')));
});

screen('the map of branches on a tablet', async ({ open, ok }) => {
  const page = await open('branches', { ...still, width: 820 });
  const over = await page.evaluate(() => {
    const em = document.querySelector('.bml em');
    const { left, right, top, height } = em.getBoundingClientRect();
    const on = [];
    for (const e of document.querySelectorAll('.bml i, .bml em')) e.style.pointerEvents = 'auto';
    for (let x = left + 2; x < right - 2; x += 3)
      if (document.elementFromPoint(x, top + height / 2) !== em) on.push(Math.round(x));
    return on;
  });
  ok('no strip runs over what is left to choose', !over.length, over);
});

screen('what an agent did in a branch', async ({ open, ok }) => {
  const page = await open('branches/try-shorter-replies', still);
  const rows = page.locator('.dfr li');
  ok('a few at first', (await rows.count()) === 8);
  await page.getByRole('button', { name: /Show all 3\d/ }).click();
  ok('or all of them', (await rows.count()) === 36, await rows.count());
  await page.getByRole('button', { name: 'Show fewer' }).click();
  ok('and a few again', (await rows.count()) === 8);
  await page.locator('.clh button').first().click();
  ok('one at a time', /changed 1 row that/.test(await text(page, '.bnt')), await text(page, '.bnt'));
  await rows.first().getByRole('button').click();
  await settle(page);
  ok('a row opens in the branch', /^tables\/ticket\/1\d+$/.test(at(page)) && /try-shorter/.test(await text(page, '.bbr')));
  await go(page, 'branches/december-refunds');
  await inBranch(page, 'december-refunds');
  await go(page, 'schema/invoice');
  ok('you only look at its schema', /waits for your answer/.test(await text(page, '.sfc .pnh [role=status]')) && !(await page.locator('.scl').getByRole('button').count()) && !(await page.getByRole('link', { name: 'Try a change' }).count()));
  await go(page, 'tables/invoice/INV-2207');
  ok('and its rows', !(await page.locator('.rvf').getByRole('button', { name: /change / }).count()) && /you can only look/.test(await text(page, '.bbr')));
  await go(page, 'queries/close_waiting');
  await settle(page, 700);
  ok('and no query writes', /This branch waits for your answer/.test(await text(page, '.qms')), await text(page, '.qms'));
  await go(page, 'branches/december-refunds');
  ok('waits for you', /waits for you/.test(await text(page, '.bnt')) && !(await page.locator('.cfm').count()));
  await page.getByRole('link', { name: 'Look at it' }).click();
  await page.getByRole('button', { name: 'Send back' }).click();
  await go(page, 'branches/december-refunds');
  ok('sent back, so thrown away', /Thrown away/.test(await detail(page).innerText()) && !(await page.getByRole('button', { name: 'Bring it back' }).count()), await detail(page).innerText());
  ok('and you are on main', /main$/.test(await text(page, '.scp small')));
  for (const name of ['yearly-only', 'new-pricing', 'try-shorter-replies']) {
    await go(page, `branches/${name}`);
    await page.getByRole('button', { name: `Throw away ${name}` }).click();
  }
  await go(page, 'branches');
  ok('no branches left', /There are no branches now/.test(await text(page, '.stage')));
});

screen('writing in a branch', async ({ open, ok }) => {
  const page = await open('branches/new', still);
  await page.getByLabel('Name').fill('words');
  await page.getByRole('button', { name: 'Make it' }).click();
  await go(page, 'tables/ticket/1042');
  await page.locator('.rvf').getByRole('button', { name: /change Draft/ }).click();
  await page.locator('.rv .ed').fill('We found it');
  await page.keyboard.press('Enter');
  await settle(page);
  ok('the log says where', /in words/.test(await page.locator('.rvl ol').innerText()), await page.locator('.rvl ol').innerText());
  await go(page, 'branches/words');
  ok('it is a difference', /Draft[^]*We found it/.test(await text(page, '.dfr')), await text(page, '.dfr'));
  await inBranch(page, 'main');
  await go(page, 'tables/ticket/1042');
  ok('main has the old one', !/We found it/.test(await text(page, '.stage')));
  await go(page, 'branches/words');
  await merge(page);
  await page.getByRole('button', { name: 'Merge it' }).click();
  await go(page, 'tables/ticket/1042');
  ok('until you merge it', /We found it/.test(await text(page, '.stage')));
});

screen('both sides change the same page', async ({ open, ok }) => {
  const page = await open('tables/manual', still);
  const key = 'seats';
  await go(page, `tables/manual/${key}`);
  const cells = async () => text(page, '.rvf');
  await writes(page, `update manual | where id == "${key}" | set text = "Open the menu. Press Save.", tags = "one, two, three"`);
  await newBranch(page, 'pages');
  await writes(page, `update manual | where id == "${key}" | set text = "Open the big menu. Press Save.", tags = "one, two, four", title = "Mine"`);
  await inBranch(page, 'main');
  await writes(page, `update manual | where id == "${key}" | set text = "Open the menu. Press Save twice.", tags = "two, three, five", title = "Theirs"`);
  await go(page, 'branches/pages');
  const shown = await detail(page).innerText();
  ok('they merge by themselves', /Open the big menu\. Press Save twice\.[^]*with main's change/.test(shown) && !/to choose/.test(shown), shown);
  await merge(page);
  await page.getByRole('button', { name: 'Merge it' }).click();
  await go(page, `tables/manual/${key}`);
  const now = await cells();
  ok('both edits of the text', /Open the big menu\. Press Save twice\./.test(now), now);
  ok('tags from both', /two/.test(now) && /five/.test(now) && /four/.test(now) && !/three/.test(now), now);
  ok('the newest title', /Mine/.test(now));
  await newBranch(page, 'empty');
  await writes(page, 'update manual | where id == "tax" | set text = null, tags = null');
  await inBranch(page, 'main');
  await writes(page, 'update manual | where id == "tax" | set text = "Fill in your number once.", tags = "tax, new"');
  await go(page, 'branches/empty');
  const none = await detail(page).innerText();
  ok('emptied in one, added to in the other', /new/.test(none) && !/billing, new/.test(none), none);

  await newBranch(page, 'again');
  await writes(page, `update manual | where id == "${key}" | set text = "Open the small menu. Press Save twice."`);
  await inBranch(page, 'main');
  await writes(page, `update manual | where id == "${key}" | set text = "Open the wide menu. Press Save twice."`);
  await inBranch(page, 'again');
  await go(page, 'branches/again');
  await merge(page);
  await page.getByRole('button', { name: 'Merge it' }).click();
  await go(page, `tables/manual/${key}`);
  ok('the same word: the newest one', /Open the small menu/.test(await cells()), await cells());

  await newBranch(page, 'back');
  await writes(page, `update manual | where id == "${key}" | set title = "Other"`);
  await writes(page, `update manual | where id == "${key}" | set title = "Mine"`);
  await go(page, 'branches/back');
  ok('there and back is no change', /Nothing has changed in it yet/.test(await detail(page).innerText()));
  await writes(page, `update manual | where id == "${key}" | set title = "Other"`);
  await go(page, 'schema/manual');
  await drop(page, 'title');
  await go(page, 'branches/back');
  ok('a column that goes', /Drop manual\.title/.test(await text(page, '.pln')) && /Title/.test(await text(page, '.dfr')));
  await go(page, 'schema/manual');
  await drop(page, 'helpful');
  await go(page, 'branches/back');
  await page.getByLabel(/I know this loses data/).check();
  await merge(page);
  await page.getByRole('button', { name: 'Merge it' }).click();
  await go(page, 'tables/manual');
  ok('gone from main', !(await page.locator('th[data-column="helpful"]').count()));
  const rows = await gridRows(page);
  await page.getByRole('button', { name: 'Live', exact: true }).click();
  await settle(page, 3000);
  ok('and nobody counts any more', (await gridRows(page)) === rows);
});
