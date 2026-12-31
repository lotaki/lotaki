// Queries.
import { at, choose, failNext, focused, go, said, screens, settle, still, text } from './help.mjs';

/** Nothing saves itself, so you can look at what isn't saved. */
const byHand = () => localStorage.setItem('lotaki-studio-auto-save', 'no');

const screen = screens();

const inBranch = async (page, name) => {
  await page.locator('.scp summary').click();
  await page.locator('.brs button', { hasText: name }).click();
  await settle(page);
};

const detail = (page) => page.locator('.dtl');

const editor = (page) => page.getByLabel('The query');

const answer = (page) => text(page, '.pnh [role=status]');

const runs = async (page, words) => {
  await editor(page).fill(words);
  await editor(page).press('Control+Enter');
  await settle(page, 60);
};

const countOf = async (page, words) => {
  await runs(page, words);
  return Number.parseInt((await answer(page)).replace(',', ''), 10);
};

const MISTAKES = [
  ['', /starts with source and the name/],
  ['sorce ticket', /starts with source, or with update\. Did you mean "source"/],
  ['insert ticket', /doesn’t run insert/],
  ['source', /Which table\?/],
  ['source tiket', /no table called "tiket"\. Did you mean "ticket"/],
  ['source zzzzzzz', /no table called "zzzzzzz"\.$/],
  ['source ticket where', /next step starts with \|/],
  ['source ticket |', /Which step/],
  ['source ticket | srt id', /no step called "srt"\. Did you mean "sort"/],
  ['source ticket | near x', /Lotaki has near/],
  ['source ticket | where statsu == 1', /ticket has no column "statsu"\. Did you mean "status"/],
  ['source ticket | where "x" == 1', /has to be a column/],
  ['source customer | where email == "a"', /email is sealed/],
  ['source ticket | where status', /How do you compare status/],
  ['source ticket | where status = "open"', /two of them/],
  ['source ticket | where status ==', /A value goes here/],
  ['source ticket | where status == $', /parameter needs a name/],
  ['source ticket | where status == "open', /no quote at its end/],
  ['source ticket | where `a`', /backticks/],
  ['source ticket | where (status == open', /bracket missing/],
  ['source ticket | where status in "open"', /values go in brackets/],
  ['source ticket | where status in (open', /bracket missing/],
  ['source ticket | where topic is open', /After is comes null/],
  ['source ticket | match subject "x"', /after for/],
  ['source ticket | limit x', /limit needs a number/],
  ['source ticket | limit 0', /limit needs a number/],
  ['source ticket | groupBy topic', /After groupBy comes an aggregate/],
  ['source ticket | groupBy topic | limit 3', /After groupBy comes an aggregate/],
  ['source invoice | aggregate cont(*)', /count, sum, avg, min or max\. Did you mean "count"/],
  ['source invoice | aggregate count', /Write it as count\(\*\)/],
  ['source invoice | aggregate sum', /Write it as sum\(amount\)/],
  ['source invoice | aggregate sum(status)', /sum needs a column with numbers/],
  ['source invoice | aggregate sum(*)', /sum needs a column with numbers/],
  ['source invoice | aggregate count(*', /bracket missing/],
  ['source invoice | aggregate count(*) as 3', /a name after as/],
  ['source invoice | aggregate count(*) as n | where amount > 1', /where goes before aggregate/],
  ['source invoice | aggregate count(*) as n | sort m', /no "m" after the aggregate/],
  ['update ticket | where id == 1', /An update needs a set/],
  ['update ticket | set status = "solved"', /no filter is refused/],
  ['update ticket | sort id', /Only where and match/],
  ['update ticket | where id == 1 | set status == "solved"', /with one =/],
  ['update ticket | where id == 1 | set status = solved', /Text goes in quotes: "solved"/],
  ['update ticket | where id == 1 | set status = "solve"', /can’t be "solve"\. It can be new, open, in_progress/],
  ['update ticket | where id == 1 | set status = "solved" | limit 3', /Nothing comes after set/],
  ['update ticket | where id == 1 | set id = 3', /doesn’t change id/],
  ['update ticket | where id == 1 | st status = "open"', /no step called "st"\. Did you mean "set"/],
];

for (const part of [0, 1, 2])
  screen(`mistakes in a query, ${part + 1} of 3`, async ({ open, ok }) => {
    const page = await open('queries/new', still);
    for (const [words, says] of MISTAKES.filter((_, i) => i % 3 === part)) {
      await editor(page).fill(words);
      await settle(page, 700);
      const said = (await text(page, '.qms')).replace(/\s+/g, ' ');
      ok(words, says.test(said), said);
    }
    ok('it does not run', await page.getByRole('button', { name: 'Run', exact: true }).isDisabled());
    await editor(page).press('Control+Enter');
    ok('not with keys either', !(await page.locator('.qan table').count()));
  });

screen('what a query finds', async ({ open, ok }) => {
  const page = await open('queries/new', still);
  const n = (words) => countOf(page, words);
  const T = 'source ticket | where';
  const I = 'source invoice | where';
  ok('all of them', (await n('source ticket')) === 64);
  const more = page.locator('.shw');
  ok('fifty at a time', (await page.locator('.qan tbody tr').count()) === 50 && /Show 14 more of 64/.test(await more.innerText()));
  await more.click();
  ok('and the rest', (await page.locator('.qan tbody tr').count()) === 64 && !(await more.count()));
  const open1 = await n(`${T} status == "open"`);
  ok('one or the other', open1 > 0 && open1 + (await n(`${T} status != open`)) === 64);
  ok('in and not in', (await n(`${T} status in ("open", "waiting")`)) + (await n(`${T} status not_in (open, waiting)`)) === 64);
  ok('an empty one is neither', (await n(`${T} customer == "14"`)) + (await n(`${T} not customer == "14"`)) === 63);
  ok('is null', (await n(`${T} customer is null`)) === 1 && (await n(`${T} customer is not null`)) === 63);
  ok('less, or not', (await n(`${I} amount < 100`)) + (await n(`${I} amount >= 100`)) === 96);
  ok('more, or not', (await n(`${I} amount > 95`)) + (await n(`${I} amount <= 95`)) === 96);
  const both = await n(`${T} status == open and customer == "17"`);
  const either = await n(`${T} (status == open or customer == "17")`);
  ok('and is fewer than or', either + both === open1 + (await n(`${T} customer == "17"`)), [both, either]);
  ok('inside a word', (await n(`${T} subject icontains "REFUND"`)) >= (await n(`${T} subject istarts_with "refund"`)));
  ok('at its end', (await n(`${T} subject iends_with "december"`)) > 0);
  ok('every word', (await n('source ticket | match subject for "december twice"')) === 1);
  ok('neither yes nor no', (await n(`${T} not (customer == "14" or status == "opne")`)) === (await n(`${T} not customer == "14"`)));
  ok('no draft, no match', (await n('source ticket | match draft for "zzz"')) === 0);
  await runs(page, 'source ticket | where id == 1042');
  await page.getByRole('button', { name: 'How it ran' }).click();
  ok('one by its id', /Looks up id in its index, so it reads 1 of 64/.test(await text(page, '.qex')), await text(page, '.qex'));
  await runs(page, 'source invoice | where amount > 0');
  ok('no index helps when most rows count', !/would help/.test(await text(page, '.qex')));
  await runs(page, 'source ticket | where id == 1042 and subject == "Charged twice for December"');
  ok('or when the id already finds it', !/would help/.test(await text(page, '.qex')), await text(page, '.qex'));
  await page.getByRole('button', { name: 'Rows' }).click();
  ok('nothing by that name', (await n(`${T} status == "opne"`)) === 0);
  const hint = await text(page, '.qan .emp');
  ok('says what is there', /No ticket has status "opne"\. Values in use: .*open/.test(hint), hint);

  const cells = () => page.locator('.qan tbody tr').first().locator('td').allInnerTexts();
  await runs(page, 'source invoice | aggregate count(*), sum(amount) as all, avg(amount) as mean, min(amount) as low, max(amount) as high');
  const [count, all, mean, low, high] = (await cells()).map((v) => Number(v.replace(/[$,]/g, '')));
  ok('adds up', count === 96 && Math.abs(all / 96 - mean) < 0.01 && low < mean && mean < high, [count, all, mean, low, high]);
  await runs(page, 'source invoice | where amount > 999999 | aggregate sum(amount) as all');
  ok('nothing adds up to nothing', /None|Empty/.test((await cells())[0]), await cells());
  await runs(page, 'source ticket | aggregate count(customer) as n');
  ok('counts what is filled in', (await cells())[0] === '63', await cells());
  await runs(page, 'source ticket | groupBy customer, status | aggregate count(*) as n | sort n desc, customer | limit 5');
  const totals = (await page.locator('.qan .tot').allInnerTexts()).map(Number);
  ok('in order', totals.length === 5 && totals.every((v, i) => !i || v <= totals[i - 1]), totals);
  await runs(page, 'source ticket | sort customer asc, arrived desc');
  ok('an empty one comes last', /Unknown sender/.test(await page.locator('.qan').innerText()) === false);
  await page.locator('.shw').click();
  ok('at the very end', /Unknown sender/.test(await page.locator('.qan tbody tr').last().innerText()));
});

screen('writing a query', async ({ open, ok }) => {
  const page = await open('queries/new', still);
  const list = page.getByRole('listbox');
  const offers = async (words) => {
    await editor(page).fill('');
    await editor(page).fill(words);
    await settle(page, 40);
    return (await list.count()) ? (await list.locator('code').allInnerTexts()).join(' ') : '';
  };
  for (const [words, first] of [
    ['s', /^source$/],
    ['source ti', /^ticket$/],
    ['source ticket ', /^$/],
    ['source nope | ', /^$/],
    ['source ticket | ', /^where match sort limit groupBy aggregate$/],
    ['update ticket | ', /^where match set$/],
    ['source ticket | where ', /subject status/],
    ['source ticket | where status ', /^== != in is icontains$/],
    ['source ticket | where status in ("open", ', /"in_progress"/],
    ['source ticket | where customer == ', /^$/],
    ['source ticket | where status == "open" ', /^$/],
    ['source invoice | aggregate ', /^count sum avg min max$/],
    ['source invoice | aggregate sum(', /^amount$/],
    ['source ticket | limit ', /^$/],
  ]) {
    const got = await offers(words);
    ok(words, first.test(got), got);
  }
  await offers('source ticket | ');
  for (const key of ['ArrowDown', 'ArrowDown', 'ArrowUp']) await page.keyboard.press(key);
  ok('the keys move', /match/.test(await list.locator('[aria-selected=true]').innerText()));
  await page.keyboard.press('Tab');
  ok('Tab fills it in', (await editor(page).inputValue()) === 'source ticket | match ');
  ok('and goes on', /subject/.test(await list.innerText()));
  await page.keyboard.press('Escape');
  ok('Escape puts it away', !(await list.count()));
  await offers('source ticket | where status == ');
  await list.locator('li').nth(1).hover();
  await list.locator('li').nth(1).click();
  ok('or a click', (await editor(page).inputValue()).endsWith('== "open"') && (await focused(page, '.qet')));
  await page.keyboard.type(' ');
  await page.keyboard.press('Shift');
  await editor(page).fill('source ticket | w');
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('Enter');
  ok('in the middle too', /\| where /.test(await editor(page).inputValue()), await editor(page).inputValue());
  await editor(page).fill('source ticket | w');
  await editor(page).click();
  ok('a click in the text puts it away', !(await list.count()));
  await editor(page).fill('source ticket | w');
  await page.locator('#query-name').focus();
  ok('so does leaving', !(await list.count()));
  await editor(page).fill('source ticket | s');
  await page.keyboard.press('Meta+Enter');
  ok('the keys to run put it away', !(await list.count()));
});

screen('saving a query', async ({ open, ok }) => {
  const page = await open('queries/new', { ...still, init: byHand });
  const name = page.locator('#query-name');
  const save = page.getByRole('button', { name: 'Save', exact: true });
  await runs(page, 'source discount');
  ok('it needs a name', await save.isDisabled());
  await name.fill('paid twice');
  ok('one of its own', (await save.isDisabled()) && /name is taken/.test(await text(page, '.edr')));
  await name.fill('My Discounts!');
  await save.click();
  await settle(page);
  ok('saved', at(page) === 'queries/my_discounts' && /my_discounts/.test(await text(page, '.tll')));
  ok('and counted', /Queries\s*7/.test(await text(page, '.rail nav')));
  await editor(page).fill('source discount | limit 2');
  ok('shows it is not saved', (await page.locator('.tll .on .chd').count()) === 1);
  ok('and that the rows are old', /from before you changed it/.test(await answer(page)));
  await go(page, 'queries/paid_twice');
  await go(page, 'queries/my_discounts');
  ok('what you typed is still there', /limit 2/.test(await editor(page).inputValue()));
  await page.getByRole('button', { name: 'Undo changes' }).click();
  ok('or take it back', (await editor(page).inputValue()) === 'source discount' && (await save.isDisabled()));
  await editor(page).fill('source discount | limit 3');
  await save.click();
  ok('saved again', (await save.isDisabled()) && !(await page.locator('.tll .chd').count()));
  await page.getByLabel(/It may write/).check();
  await page.getByLabel(/It may write/).uncheck();
  ok('back to how it was is no change', await save.isDisabled());
  await page.locator('.cfm summary').click();
  await page.getByRole('button', { name: 'Delete it' }).click();
  await settle(page);
  ok('the next one is safe', !(await page.getByRole('button', { name: 'Delete it' }).isVisible()));
  ok('deleted', !/my_discounts/.test(await text(page, '.tll')));
  await go(page, 'queries/search_manuals');
  ok('an agent uses this one', /A tool of triage/.test(await text(page, '.edr')));
  await page.locator('.cfm summary').click();
  ok('so it stays', /Take it off that agent's tools first/.test(await text(page, '.cfm')) && !(await page.getByRole('button', { name: 'Delete it' }).count()));
  await page.keyboard.press('Escape');
  await page.locator('#query-filter').fill('money');
  ok('found by what it is about', (await page.locator('.tll li').count()) === 1);
  await page.locator('#query-filter').fill('zzz');
  ok('or not', /Nothing is called that/.test(await text(page, '.tll')));
  await page.locator('#query-filter').fill('');
  for (const q of ['open_tickets', 'paid_twice', 'tickets_by_topic', 'overdue_since', 'close_waiting']) {
    await go(page, `queries/${q}`);
    await page.locator('.cfm summary').click();
    await page.getByRole('button', { name: 'Delete it' }).click();
  }
  ok('the last one stays', (await page.locator('.tll li').count()) === 1);
});

screen('a new query goes on under its name', async ({ open, ok }) => {
  const page = await open('queries/new', { ...still, init: byHand });
  const save = page.getByRole('button', { name: 'Save', exact: true });
  await editor(page).fill('source ticket | limit 5');
  await page.locator('#query-name').fill('mine');
  // both at once, so the second comes while the first is on its way
  await page.evaluate(() => {
    const field = document.querySelector('.qet textarea');
    [...document.querySelectorAll('button')].find((b) => (b.getAttribute('aria-label') ?? b.textContent) === 'Save').click();
    field.focus();
    field.setSelectionRange(field.value.length - 1, field.value.length);
    document.execCommand('insertText', false, '7');
  });
  await page.waitForFunction(() => /queries.*mine$/.test(location.href));
  await settle(page);
  ok('with what you typed while it was being saved', (await editor(page).inputValue()) === 'source ticket | limit 7', await editor(page).inputValue());
  ok('which you can still save', await save.isEnabled());
  await go(page, 'queries/new');
  ok('and the next one is empty', !/limit/.test(await editor(page).inputValue()), await editor(page).inputValue());

  await editor(page).fill('source discount');
  await page.locator('#query-name').fill('constructor');
  await save.click();
  await settle(page);
  ok('any name will do', at(page) === 'queries/constructor', at(page));
  await go(page, 'functions');
  await go(page, 'queries/constructor');
  ok('also when you come back', (await editor(page).inputValue()) === 'source discount', at(page));
  await page.evaluate(() => localStorage.setItem('lotaki-studio-auto-save', 'yes'));
  await go(page, 'functions');
  await go(page, 'queries/constructor');
  await editor(page).fill('source discount | limit 2');
  await page.waitForTimeout(1200);
  await settle(page);
  ok('and it saves itself', (await save.count()) === 0 || (await save.isDisabled()));
  await page.getByRole('button', { name: 'Undo changes' }).click();
  await settle(page);
  ok('and goes back', (await editor(page).inputValue()) === 'source discount', await editor(page).inputValue());
});

screen('a query with something to fill in', async ({ open, ok }) => {
  const page = await open('queries/overdue_since', still);
  const before = await answer(page);
  await page.getByLabel('$since').fill('2026-12-20');
  await page.getByRole('button', { name: 'Run', exact: true }).click();
  ok('asks with it', (await answer(page)) !== before && /^\d+ rows?$/.test(await answer(page)), await answer(page));
  await page.getByLabel('$since').fill('');
  ok('an empty one is a mistake', await page.getByRole('button', { name: 'Run', exact: true }).isDisabled());
  await go(page, 'queries/new');
  await editor(page).fill('source ticket | where status == $state and customer == $who');
  ok('says what is missing', /Fill in \$state and \$who/.test(await text(page, '.edr')), await text(page, '.edr'));
  await choose(page.locator('.qpa .slt').first(), 'solved');
  await choose(page.locator('.qpa .slt').last(), '14');
  await page.getByRole('button', { name: 'Run', exact: true }).click();
  ok('picks from what there is', /Northwind/.test(await text(page, '.qan')) || /0 rows/.test(await text(page, '.qan')));
  await editor(page).fill('source invoice | where amount > $least and status == $state | limit $state');
  await editor(page).fill('source invoice | where amount > $least');
  await page.getByLabel('$least').fill('1000');
  await page.getByRole('button', { name: 'Run', exact: true }).click();
  await page.getByRole('button', { name: 'How it ran' }).click();
  const how = await text(page, '.qex');
  ok('no index for that', /Reads all 96 rows of invoice/.test(how) && /An index on amount would help/.test(how), how);
  await runs(page, 'source ticket | where status == $state | sort id, arrived desc | limit 4');
  ok('an index', /Looks up status in its index, so it reads \d+ of 64/.test(await text(page, '.qex')) && /order of id and then arrived, the last first/.test(await text(page, '.qex')), await text(page, '.qex'));
  await runs(page, 'source ticket | match subject for $words | groupBy topic | aggregate count(*) as n');
  await page.getByLabel('$words').fill('refund');
  await page.getByRole('button', { name: 'Run', exact: true }).click();
  ok('searches', /Searches subject[^]*one row for each topic[^]*Works out n[^]*runs again/.test(await text(page, '.qex')), await text(page, '.qex'));
});

screen('an update', async ({ open, ok }) => {
  const page = await open('queries/close_waiting', still);
  ok('nothing is written yet', /nothing is written yet/.test(await answer(page)));
  ok('it is not live', await page.locator('.pnh .lvb').isDisabled());
  const press = page.getByRole('button', { name: /^Write \d+ change/ });
  const rows = Number((await press.innerText()).match(/\d+/)[0]);
  await page.getByRole('button', { name: 'How it ran' }).click();
  ok('in one transaction', /Sets status in one transaction/.test(await text(page, '.qex')));
  await page.getByRole('button', { name: 'Changes' }).click();
  await page.getByRole('link', { name: 'Try it in a branch' }).click();
  ok('in a branch first', at(page) === 'branches/new');
  await page.getByLabel('Name').fill('closing');
  await page.getByRole('button', { name: 'Make it' }).click();
  await go(page, 'queries/close_waiting');
  await page.getByRole('button', { name: 'How it ran' }).click();
  ok('reads the branch', /Reads what closing has of its own first/.test(await text(page, '.qex')));
  await page.getByRole('button', { name: 'Changes' }).click();
  await press.click();
  ok('written there', new RegExp(`Wrote ${rows} rows? to closing`).test(await text(page, '.edr')), await text(page, '.edr'));
  await go(page, 'branches/closing');
  ok('as a difference', new RegExp(`Tickets\\s*${rows} row`).test(await detail(page).innerText()), await detail(page).innerText());
  await inBranch(page, 'main');
  await go(page, 'queries/close_waiting');
  await page.getByLabel(/It may write/).uncheck();
  ok('not without a yes', (await press.isDisabled()) && /can only read/.test(await text(page, '.qup')));
  await page.getByLabel(/It may write/).check();
  await press.click();
  ok('written to main', /to main/.test(await text(page, '.edr')));
  await page.getByRole('button', { name: 'Run', exact: true }).click();
  ok('a second time does nothing', /nothing to change/.test(await text(page, '.qup')));
  await go(page, 'queries/new');
  await page.getByLabel(/It may write/).check();
  await runs(page, 'update ticket | where id == 1042 | set status = "solved", draft = "We found it"');
  ok('two columns', /Solved[^]*We found it/.test(await text(page, '.qup')), await text(page, '.qup'));
  await press.click();
  ok('one row', /Wrote 1 row to main/.test(await text(page, '.edr')), await text(page, '.edr'));
  await runs(page, 'update ticket | where id == 1042 | set topic = null, draft = null');
  await press.click();
  await go(page, 'tables/ticket/1042');
  ok('the row says how', /with a query/.test(await page.locator('.rvl ol').innerText()), await page.locator('.rvl ol').innerText());
});

screen('a live query', async ({ open, ok }) => {
  const page = await open('queries/new');
  ok('told what to do', /Run it, and the rows show up here/.test(await text(page, '.edr')));
  await runs(page, 'source login | aggregate count(*) as n');
  const total = () => text(page, '.qan tbody');
  const first = await total();
  await page.locator('.pnh .lvb').click();
  await settle(page, 3600);
  const later = await total();
  ok('goes up as rows come in', Number(later.replace(',', '')) > Number(first.replace(',', '')), [first, later]);
  await page.locator('.pnh .lvb').click();
  ok('and stops', (await page.locator('.pnh .lvb').getAttribute('aria-pressed')) === 'false');
});

/** Does something once, right when a query is saved. What the server keeps doesn't say who uses it. */
const whileSaving = (page, does) =>
  page.evaluate(`{
    const real = Array.prototype.some;
    Array.prototype.some = function (...args) {
      if (!this[0]?.about || !this[0].text || 'usedBy' in this[0]) return real.apply(this, args);
      Array.prototype.some = real;
      (${does})();
      return real.apply(this, args);
    };
  }`);

screen('what you change saves itself', async ({ open, ok }) => {
  const page = await open('queries/open_tickets', still);
  const save = page.getByRole('button', { name: 'Save', exact: true });
  const undo = page.getByRole('button', { name: 'Undo changes' });
  const auto = page.getByLabel('Auto save');
  const badge = () => page.locator('.tll .chd').count();
  const first = await editor(page).inputValue();
  ok('on from the start', await auto.isChecked());
  ok('Save is only an icon', !(await save.innerText()) && /Ctrl S/.test(await save.getAttribute('data-tip')));
  await editor(page).fill('source ticket | limit 2');
  ok('not while you type', (await badge()) === 1 && /Not saved yet/.test(await text(page, '.ste')));
  await settle(page, 1300);
  ok('and then it is', !(await badge()) && (await text(page, '.ste')) === 'Saved' && (await save.isDisabled()), await text(page, '.ste'));
  ok('its icon says so', (await save.locator('svg').getAttribute('data-moves')) === 'draw');
  ok('without a word', !(await page.locator('.said').count()) || !(await said(page)));
  await editor(page).fill('source ticket | limit 3');
  await settle(page, 1300);
  await undo.click();
  ok('Undo goes back to before all of it', (await editor(page).inputValue()) === first && /back to how it was/.test(await said(page)), await editor(page).inputValue());
  ok('once', !(await undo.count()) && !(await badge()));
  await editor(page).fill('source tiket');
  await settle(page, 1300);
  ok('not with a mistake in it', (await badge()) === 1 && (await save.isDisabled()));
  await undo.click();

  await whileSaving(page, () => {
    const box = document.querySelector('.qet textarea');
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(box, 'source ticket | limit 5');
    box.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await editor(page).fill('source ticket | limit 4');
  await settle(page, 1000);
  ok('what you type while it saves stays', (await editor(page).inputValue()) === 'source ticket | limit 5', await editor(page).inputValue());
  await settle(page, 1300);
  ok('and is saved after it', !(await badge()) && (await editor(page).inputValue()) === 'source ticket | limit 5');

  await whileSaving(page, () => {
    throw new Error('The line went dead.');
  });
  await editor(page).fill('source ticket | limit 6');
  await settle(page, 1300);
  ok('you hear it when it did not work', /line went dead/.test(await said(page)) && (await badge()) === 1, await said(page));
  ok('and the icon shakes', (await save.locator('svg').getAttribute('data-moves')) === 'shake');
  await page.keyboard.press('Control+s');
  ok('so you save it yourself', !(await badge()) && /Saved open_tickets/.test(await said(page)), await said(page));

  await editor(page).fill('source ticket | limit 7');
  await settle(page, 1300);
  await whileSaving(page, () => {
    throw new Error('The line went dead.');
  });
  await undo.click();
  ok('an undo can go wrong too', /line went dead/.test(await said(page)));
  await settle(page, 1300);

  await go(page, 'queries/paid_twice');
  await editor(page).fill('source ticket | limit 8');
  await page.getByRole('button', { name: 'Close paid_twice' }).click();
  await settle(page, 1300);
  ok('also when you closed its tab', !(await badge()));
  await go(page, 'queries/paid_twice');
  ok('it is what you typed', (await editor(page).inputValue()) === 'source ticket | limit 8', await editor(page).inputValue());

  await go(page, 'queries/search_manuals');
  await editor(page).fill('source manual | limit 2');
  await settle(page, 1300);
  ok('one that an agent uses waits for you', (await badge()) === 1 && /only changes when you save it/.test(await text(page, '.sts')), await text(page, '.sts'));
  await save.click();
  ok('and then changes', !(await badge()));

  await auto.uncheck();
  await go(page, 'queries/overdue_since');
  await page.getByLabel('$since').fill('2026-12-20');
  await settle(page, 1300);
  ok('off is off', (await badge()) === 1);
  await auto.check();
  await settle(page, 1300);
  ok('on again, it saves what was waiting', !(await badge()));
  await auto.uncheck();
  await page.reload();
  await auto.waitFor();
  ok('it remembers', !(await auto.isChecked()));
  await go(page, 'queries/new');
  await auto.check();
  await editor(page).fill('source ticket');
  await settle(page, 1300);
  ok('a new one needs a name first', at(page) === 'queries/new' && /Not saved yet/.test(await text(page, '.ste')));
});

screen('the times you ran it', async ({ open, ok }) => {
  const page = await open('queries/open_tickets', { ...still, init: byHand });
  const view = (name) => page.locator('.pnh .vws').getByRole('button', { name });
  await runs(page, 'source ticket | limit 1');
  await runs(page, 'source ticket | limit 2');
  await view(/^Runs/).click();
  ok('all of them', (await page.locator('.qrn button').count()) >= 3, await text(page, '.qrn'));
  await page.locator('.qrn button').nth(1).click();
  await view(/^Rows/).click();
  ok('one from before', /^1 row/.test(await answer(page)), await answer(page));
  await view(/^Runs/).click();
  await page.getByRole('button', { name: /^Bring back the text of/ }).first().click();
  ok('its text comes back', (await editor(page).inputValue()) === 'source ticket | limit 1', await editor(page).inputValue());
  await page.getByRole('button', { name: 'Run', exact: true }).click();
  ok('running it shows the rows', /^1 row/.test(await answer(page)) && (await view(/^Rows/).getAttribute('aria-pressed')) === 'true');
  await go(page, 'queries/close_waiting');
  await view(/^Runs/).click();
  ok('an update says what it would do', /\d+ changes?/.test(await text(page, '.qrn')), await text(page, '.qrn'));
  await go(page, 'queries/new');
  await view(/^Runs/).click();
  ok('or that there are none', /goes in this list/.test(await text(page, '.qan')));

  await go(page, 'queries/open_tickets');
  await view(/^Runs/).click();
  const before = await page.locator('.qrn button').count();
  await failNext(page, 'filter', 'key');
  await page.getByRole('button', { name: 'Run', exact: true }).click();
  await settle(page);
  ok('one that failed says so', /line went dead/.test(await text(page, '.qan')), await text(page, '.qan'));
  await view(/^Runs/).click();
  ok('and is in the list without a number of rows', (await page.locator('.qrn button').count()) > before && !/\d+ rows?/.test(await page.locator('.qrn li').first().innerText()), await page.locator('.qrn li').first().innerText());
  await go(page, 'queries/nothing_like_it');
  ok('a query that is not there', /There's no query called nothing_like_it/.test(await text(page, '.edm')), await text(page, '.edm'));
});

screen('where the caret is', async ({ open, ok }) => {
  const page = await open('queries/open_tickets', still);
  const at = async () => (await text(page, '.sts')).match(/Line \d+, column \d+/)?.[0];
  await editor(page).fill('source tiket\n| limit 5');
  ok('at the end of what you wrote', (await at()) === 'Line 2, column 10', await at());
  await page.getByRole('button', { name: 'Make it ticket' }).click();
  ok('Studio can write it for you', (await editor(page).inputValue()) === 'source ticket\n| limit 5');
  await editor(page).fill('source ticket\n| where ');
  await settle(page);
  await page.keyboard.press('Enter');
  ok('a word you pick moves it', (await at()) === 'Line 2, column 12', await at());
  await page.setViewportSize({ width: 1440, height: 420 });
  await editor(page).fill('source ticket\n| limit 5\n| where ');
  await settle(page);
  const list = await page.locator('.qsg').boundingBox();
  ok('without room under it, the words open over it', list.y + list.height <= 420, list);
});
