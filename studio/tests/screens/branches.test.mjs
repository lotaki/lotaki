// Branches.
import assert from 'node:assert/strict';
import { at, choose, focused, go, group, said, settle, still, text, twice, screens } from './help.mjs';

const screen = screens();

/** How many rows the grid has, drawn or not. */
const gridRows = async (page) =>
  (await page.getByRole('grid').getAttribute('aria-rowcount')) - 1;

const inBranch = async (page, name) => {
  await page.locator('.scp summary').click();
  await page.locator('.brs button', { hasText: name }).click();
  await settle(page);
};

const detail = (page) => page.locator('.dtl');
const list = (page) => page.locator('.spt .bx');
/** What a branch says about one of its parts. */
const part = async (page, name, of) => {
  await go(page, `branches/${name}/${of}`);
  return detail(page).innerText();
};

const merge = async (page) => {
  await page.locator('.cfm summary').click();
  return page.locator('.cfm > .sbx').innerText();
};

const newBranch = async (page, name, from) => {
  await go(page, 'branches/new');
  if (from) await choose(page.getByRole('button', { name: /^Starts as/ }), from);
  await page.getByLabel('Name').fill(name);
  // twice is once
  await twice(page.getByRole('button', { name: 'Make it' }));
  await settle(page);
  assert.match(await said(page), new RegExp(`^You're in ${name} now`));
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
  ok('says where you are', /14 rows, 1 schema change and 2 queries different from main/.test(await bar.innerText()), await bar.innerText());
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
  ok('not that one', (await make.isDisabled()) && /already, or Studio uses that word/.test(await detail(page).innerText()));
  await name.press('Enter');
  ok('not with Enter either', at(page) === 'branches/new');
  await name.fill(' Try it, OUT!');
  ok('writes it like in code', (await name.inputValue()) === 'try-it-out-');
  await choose(page.getByRole('button', { name: /^Goes away/ }), '');
  await make.click();
  await settle(page);
  ok('you are in it', /try-it-out/.test(await text(page, '.scp small')) && /try-it-out\s*By you\. You're in it\s*Nothing/.test(await list(page).innerText()), await list(page).innerText());
  ok('with nothing in it', /Nothing has changed in it yet/.test(await detail(page).innerText()));
  const days = page.getByRole('button', { name: /^Goes away/ });
  ok('kept', /Never/.test(await days.innerText()));
  await choose(days, '1');
  ok('or not', /In a day/.test(await days.innerText()) && /goes away in 1 day/.test(await said(page)), await said(page));
  await choose(days, '');
  ok('and kept again', /stays until you throw it away/.test(await said(page)));
  ok('nothing to merge', /Nothing has changed in it yet/.test(await merge(page)) && !(await page.getByRole('button', { name: 'Merge it' }).count()));
  await page.keyboard.press('Escape');
  for (const [of, words] of [['rows', /No row is different from main/], ['schema', /The schema is the same as in main/], ['queries', /The saved queries are the same as in main/]])
    ok(`nothing in ${of}`, words.test(await part(page, 'try-it-out', of)));
  ok('a part that is not there is the first one', /Made by/.test(await part(page, 'try-it-out', 'choose')));

  await go(page, 'branches/new');
  await choose(page.getByRole('button', { name: /^Starts as/ }), 'main');
  await choose(page.getByRole('button', { name: /^Starts as/ }), 'new-pricing');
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
  ok('gone, and you are in its parent', /Thrown away\. new-pricing never saw any of it/.test(await detail(page).innerText()) && /new-pricing/.test(await text(page, '.scp small')));
  await go(page, 'branches');
  await page.getByRole('button', { name: /^Gone/ }).click();
  ok('it is with the ones that are gone', /^on-top\s*By you, from new-pricing\s*Thrown away$/.test((await list(page).innerText()).trim()), await list(page).innerText());
  await list(page).getByRole('button').click();
  await page.getByRole('button', { name: 'Bring it back' }).click();
  ok('and back', /on-top/.test(await list(page).innerText()) && /Made by/.test(await detail(page).innerText()));
  await page.getByRole('button', { name: /^Gone/ }).click();
  ok('none is gone', at(page) === 'branches' && /None was merged or thrown away yet/.test(await text(page, '.spt')));
  await page.getByRole('button', { name: /^Open/ }).click();
  await page.getByRole('searchbox', { name: 'Find a branch' }).fill('mika');
  ok('found by who made it', /^yearly-only/.test((await list(page).innerText()).trim()) && (await list(page).getByRole('button').count()) === 1);
  await page.getByRole('searchbox', { name: 'Find a branch' }).fill('zzz');
  ok('or not at all', /Nothing here matches “zzz”/.test(await text(page, '.spt')));
  await go(page, 'branches/nope');
  ok('an address without a branch says so', /no branch called nope/.test(await text(page, '.stage')));
});

screen('merging a branch', async ({ open, ok }) => {
  const page = await open('branches/new-pricing', still);
  ok('the first one waits', /yearly-only was made from it/.test(await merge(page)));
  await page.keyboard.press('Escape');
  ok('it can not go before that', await page.getByRole('button', { name: 'Throw away new-pricing' }).isDisabled());
  await go(page, 'branches/yearly-only');
  const asks = await merge(page);
  ok('says what goes in', /^Merge into new-pricing\s+2 rows go in at once, or not at all/.test(asks) && !/jobs/.test(asks), asks);
  await twice(page.getByRole('button', { name: 'Merge it' }));
  await settle(page);
  ok('it says so, once', /^Merged yearly-only into new-pricing/.test(await said(page)), await said(page));
  ok('merged', /Merged into new-pricing/.test(await detail(page).innerText()) && !(await detail(page).getByRole('button', { name: 'Bring it back' }).count()));
  await go(page, 'branches/new-pricing');
  ok('both sides changed one', /main changed 1 row that this branch changed too/.test(await merge(page)));
  await page.keyboard.press('Escape');
  await page.getByRole('link', { name: 'Choose' }).click();
  ok('to where you choose', at(page) === 'branches/new-pricing/choose');
  const clash = group(page, 'Invoice INV-2271').getByRole('button');
  const cards = await clash.allInnerTexts();
  ok('you see both, and what comes of both edits', /^main[^]*\$95\.00[^]*Paid twice/.test(cards[0]) && /^new-pricing\s*by Jo[^]*\$86\.00[^]*Open/.test(cards[1]) && /^Both edits[^]*and Jo[^]*\$86\.00[^]*Paid twice/.test(cards[2]), cards);
  await clash.first().click();
  ok('and choose', (await clash.first().getAttribute('aria-pressed')) === 'true');
  await clash.last().click();
  ok('both can stay', /Invoice INV-2271: both edits stay/.test(await said(page)), await said(page));
  await clash.nth(1).click();
  ok('or change your mind', (await clash.first().getAttribute('aria-pressed')) === 'false');
  ok('nothing left to choose', !/to choose/.test(await list(page).getByRole('button', { name: /^new-pricing/ }).innerText()));
  await page.getByRole('button', { name: 'Bring it up to date' }).click();
  ok('from now on', /from main just now/.test(await detail(page).innerText()) && !(await page.locator('.clh').count()) && !(await page.getByRole('button', { name: /^On both sides/ }).count()), await detail(page).innerText());
  await page.getByRole('button', { name: 'Work in it' }).click();
  const all = await merge(page);
  ok('jobs start then', /1\d rows, 1 schema change and 2 queries go in at once[^]*jobs start then, once/.test(all), all);
  await twice(page.getByRole('button', { name: 'Merge it' }));
  ok('you are on main again', /main$/.test(await text(page, '.scp small')));
  await go(page, 'tables/invoice/INV-2271');
  ok('main has the row that was on the card', /\$86\.00/.test(await text(page, '.stage')) && /Status\s*Open/.test(await text(page, '.stage')) && /Jo/.test(await page.locator('.rvl ol').innerText()));
  await go(page, 'tables/discount');
  ok('and the column', (await page.locator('th[data-column="ends"]').count()) === 1);
  await go(page, 'schema/discount');
  ok('the schema too', /ends/.test(await text(page, '.scl')));
  await go(page, 'queries/discounts_that_end');
  ok('and the new query', /31 December/.test(await text(page, '.qan')), await text(page, '.qan'));
  await go(page, 'queries/paid_twice');
  ok('and the changed one', /amount > 90/.test(await page.getByLabel('The query').inputValue()));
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

screen('words stay whole on a tablet and in a small window', async ({ open, ok }) => {
  for (const width of [340, 761, 820, 981, 1024, 1100, 1180, 1280]) {
    const page = await open('branches/new-pricing/rows', { ...still, width });
    // a word that's on two lines is cut in the middle. After a dash it may go on
    const broken = () =>
      page.locator('.dfr, .clh, .spt .bx').evaluateAll((all) => {
        const cut = [];
        for (const box of all) {
          const texts = document.createTreeWalker(box, NodeFilter.SHOW_TEXT);
          for (let at = texts.nextNode(); at; at = texts.nextNode())
            // what only a screen reader gets has no place on the screen
            for (const { index, 0: word } of at.parentElement.closest('.sr') ? [] : at.data.matchAll(/[^\s-]+/g)) {
              const range = new Range();
              range.setStart(at, index);
              range.setEnd(at, index + word.length);
              if (new Set([...range.getClientRects()].map((r) => Math.round(r.top))).size > 1) cut.push(word);
            }
        }
        return cut;
      });
    ok(`the rows at ${width}`, (await page.locator('.dfr').count()) > 1 && !(await broken()).length, await broken());
    await go(page, 'branches/new-pricing/choose');
    ok(`the cards at ${width}`, !(await broken()).length, await broken());
    await page.locator('.clh button').first().click();
    // a phone has only one of the two
    if (width < 761) continue;
    ok(`the list at ${width}`, /new-pricing[^]*17 changes/.test(await list(page).innerText()) && !(await broken()).length, await broken());
  }
});

screen('what an agent did in a branch', async ({ open, ok }) => {
  const page = await open('branches/try-shorter-replies/rows', still);
  const rows = page.locator('.dfr li');
  ok('a few at first', (await rows.count()) === 8);
  await page.getByRole('button', { name: /Show all 3\d/ }).click();
  ok('or all of them', (await rows.count()) === 38, await rows.count());
  await page.getByRole('button', { name: 'Show fewer' }).click();
  ok('and a few again', (await rows.count()) === 8);
  await go(page, 'branches/try-shorter-replies/choose');
  await page.locator('.clh button').first().click();
  ok('one at a time', /changed 1 row that/.test(await text(page, '.dtl .ft')), await text(page, '.dtl .ft'));
  await go(page, 'branches/try-shorter-replies/rows');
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
  await detail(page).getByRole('link', { name: /Tickets\s*1 row/ }).click();
  ok('it is a difference', at(page) === 'branches/words/rows' && /Draft[^]*We found it/.test(await text(page, '.dfr')), await text(page, '.dfr'));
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
  const shown = await part(page, 'pages', 'rows');
  ok('they merge by themselves', /Open the big menu\. Press Save twice\.[^]*with main's change/.test(shown) && !/On both sides/.test(shown), shown);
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
  const none = await part(page, 'empty', 'rows');
  ok('emptied in one, added to in the other', /new/.test(none) && !/billing, new/.test(none), none);

});

screen('the newest one wins, and there and back is nothing', async ({ open, ok }) => {
  const page = await open('branches', still);
  const key = 'seats';
  const cells = async () => text(page, '.rvf');
  await writes(page, `update manual | where id == "${key}" | set text = "Open the big menu. Press Save twice.", title = "Mine"`);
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

  // and there and back is no change
  await newBranch(page, 'back');
  await writes(page, `update manual | where id == "${key}" | set title = "Other"`);
  await writes(page, `update manual | where id == "${key}" | set title = "Mine"`);
  await go(page, 'branches/back');
  ok('there and back is no change', /Nothing has changed in it yet/.test(await detail(page).innerText()));
  await writes(page, `update manual | where id == "${key}" | set title = "Other"`);
  await go(page, 'schema/manual');
  await drop(page, 'title');
  await go(page, 'branches/back');
  ok('a column that goes', /Title/.test(await part(page, 'back', 'rows')) && /Drop manual\.title/.test(await part(page, 'back', 'schema')));
  await go(page, 'schema/manual');
  await drop(page, 'helpful');
  await go(page, 'branches/back/schema');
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

/** Saves a query under a name, the way you'd type it. */
const saves = async (page, name, words) => {
  await go(page, `queries/${name}`);
  await page.getByLabel('The query').fill(words);
  await page.getByLabel('The query').press('ControlOrMeta+s');
  await settle(page);
};

screen('the queries of a branch', async ({ open, ok }) => {
  const page = await open('branches/new-pricing', still);
  const looks = group(page, 'What to look at').getByRole('button');
  await looks.filter({ hasText: 'Queries' }).click();
  ok('its address', at(page) === 'branches/new-pricing/queries', at(page));
  await looks.first().click();
  ok('and back', at(page) === 'branches/new-pricing', at(page));
  await looks.filter({ hasText: 'Queries' }).click();
  const changed = await detail(page).innerText();
  ok('one that changed, and one that is new', /paid_twice\s*Changed/.test(changed) && /discounts_that_end\s*New/.test(changed), changed);
  ok('its words too', /Invoices with a payment too many Large invoices/.test(changed));
  const lines = page.locator('.qdf').first().locator('li');
  ok('line by line', (await lines.evaluateAll((all) => all.map((e) => e.className).join())) === 'same,same,in,same', await lines.evaluateAll((all) => all.map((e) => e.className)));
  await go(page, 'queries');
  ok('main has none of it', !/discounts_that_end/.test(await text(page, '.stage')));
  await go(page, 'branches/new-pricing/queries');
  await page.getByRole('button', { name: 'Open it in new-pricing' }).last().click();
  await settle(page);
  ok('it opens in the branch', at(page) === 'queries/discounts_that_end' && /new-pricing/.test(await text(page, '.scp small')) && /31 December/.test(await text(page, '.qan')));

  // the same one changes on both sides
  await saves(page, 'tickets_by_topic', 'source invoice\n| sort amount desc\n| limit 5');
  await inBranch(page, 'main');
  await saves(page, 'tickets_by_topic', 'source invoice\n| sort amount desc\n| limit 9');
  await go(page, 'branches/new-pricing');
  ok('two things to choose', /main changed 1 row and 1 query that this branch changed too\. Choose for each first/.test(await detail(page).innerText()), await detail(page).innerText());
  ok('said with the query as well', /tickets_by_topic\s*Changed, and main changed it too/.test(await part(page, 'new-pricing', 'queries')));
  await go(page, 'branches/new-pricing/choose');
  const sides = group(page, 'Query tickets_by_topic').getByRole('button');
  ok('both are there', /limit 9/.test(await sides.first().innerText()) && /limit 5/.test(await sides.last().innerText()));
  await sides.first().click();
  ok('main has it', /tickets_by_topic: what main has/.test(await said(page)), await said(page));
  await sides.last().click();
  ok('or the branch', /tickets_by_topic: what new-pricing has/.test(await said(page)) && (await sides.last().getAttribute('aria-pressed')) === 'true');
  await group(page, 'Invoice INV-2271').getByRole('button').last().click();
  await go(page, 'branches/yearly-only');
  await page.getByRole('button', { name: 'Throw away yearly-only' }).click();
  await go(page, 'branches/new-pricing');
  await merge(page);
  await page.getByRole('button', { name: 'Merge it' }).click();
  await go(page, 'queries/tickets_by_topic');
  ok('what you chose is on main', /limit 5/.test(await page.getByLabel('The query').inputValue()));
});

screen('a query that goes, and one that starts to write', async ({ open, ok }) => {
  const page = await open('branches', still);
  await newBranch(page, 'tidy');
  const deletes = async (name) => {
    await go(page, `queries/${name}`);
    await page.locator('.cfm summary').click();
    await page.getByRole('button', { name: 'Delete it' }).click();
    await settle(page);
  };
  await deletes('overdue_since');
  await go(page, 'queries/open_tickets');
  await page.getByLabel(/It may write/).check();
  await page.getByLabel('The query').press('ControlOrMeta+s');
  await settle(page);
  await go(page, 'queries/close_waiting');
  await page.getByLabel(/It may write/).uncheck();
  await page.getByLabel('The query').press('ControlOrMeta+s');
  await settle(page);
  await saves(page, 'paid_twice', 'source invoice');
  await deletes('tickets_by_topic');
  await go(page, 'branches/tidy/queries');
  const all = await detail(page).innerText();
  ok('gone, with every line of it', /overdue_since\s*Deleted/.test(all) && !/Open it in tidy/.test(all.split('overdue_since')[1].split('close_waiting')[0]), all);
  ok('one may write now', /It may write now\./.test(all), all);
  ok('and one only reads', /It only reads now\./.test(all), all);

  // main changes two of them meanwhile
  await inBranch(page, 'main');
  await saves(page, 'tickets_by_topic', 'source ticket\n| limit 3');
  await deletes('paid_twice');
  await go(page, 'branches/tidy/choose');
  const gone = group(page, 'Query tickets_by_topic').getByRole('button');
  ok('deleted on this side', /limit 3/.test(await gone.first().innerText()) && /tidy\s*Deleted/.test(await gone.last().innerText()), await gone.last().innerText());
  const kept = group(page, 'Query paid_twice').getByRole('button');
  ok('or on the other', /main\s*Deleted/.test(await kept.first().innerText()), await kept.first().innerText());
  await gone.last().click();
  await kept.first().click();
  await go(page, 'branches/tidy');
  await merge(page);
  await page.getByRole('button', { name: 'Merge it' }).click();
  await settle(page);
  await go(page, 'queries');
  const left = await text(page, '.stage');
  ok('main has it like that', !/overdue_since|tickets_by_topic|paid_twice/.test(left) && /open_tickets/.test(left), left);
});

screen('a query agents use', async ({ open, ok }) => {
  const page = await open('branches', still);
  await newBranch(page, 'words');
  await saves(page, 'search_manuals', 'source manual\n| limit 4');
  await go(page, 'branches/words/queries');
  const all = await detail(page).innerText();
  ok('says who', /triage and helper can use it, so this counts there too once it's on main/.test(all), all);
});

screen('what a branch wrote in a column that is gone', async ({ open, ok }) => {
  const page = await open('branches', still);
  await newBranch(page, 'dates', 'new-pricing');
  await writes(page, 'update discount | where id == 2 | set ends = "2027-01-31"');
  await go(page, 'branches/dates/rows');
  ok('it goes along', /1 row/.test(await merge(page)) && !/not kept/.test(await text(page, '.dfr')), await text(page, '.dfr'));
  await page.keyboard.press('Escape');
  await go(page, 'branches/new-pricing/schema');
  await page.getByRole('button', { name: /^Take back: .*ends/ }).click();
  await go(page, 'branches/dates/rows');
  ok('it says what stays behind', /not kept, new-pricing doesn't have this column any more/.test(await text(page, '.dfr')), await text(page, '.dfr'));
  ok('before you merge it too', /no such column|isn't kept|not kept|stays behind/.test(await merge(page)), await merge(page));
});

screen('bringing back what has nowhere to go', async ({ open, ok }) => {
  const page = await open('branches', still);
  await newBranch(page, 'first');
  await newBranch(page, 'second', 'first');
  await go(page, 'branches/second');
  await page.getByRole('button', { name: 'Throw away second' }).click();
  await go(page, 'branches/first');
  await twice(page.getByRole('button', { name: 'Throw away first' }));
  await settle(page);
  ok('gone, once', /^first is thrown away/.test(await said(page)), await said(page));
  await go(page, 'branches/second');
  const back = page.getByRole('button', { name: 'Bring it back' });
  ok('not before the one it came from', (await back.isDisabled()) && /first, which it was made from, is thrown away\. Bring that one back first/.test(await detail(page).innerText()), await detail(page).innerText());
  await go(page, 'branches/first');
  await back.click();
  await go(page, 'branches/second');
  await back.click();
  ok('and then it can', /Made by/.test(await detail(page).innerText()), await detail(page).innerText());
});
