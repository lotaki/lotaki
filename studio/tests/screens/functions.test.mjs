// Functions: yours, and what comes with DTL. The language itself is in functions-language.test.mjs.
import { at, failNext, focused, go, layoutProblems, said, screens, settle, still, text } from './help.mjs';

const screen = screens();

const editor = (page) => page.getByLabel('The function');
const callField = (page) => page.locator('#function-call');
const save = (page) => page.getByRole('button', { name: 'Save', exact: true });
const view = (page, name) => page.locator('.fun .vws button', { hasText: name }).click();
const list = (page) => page.locator('.fls');
const names = async (page) => (await page.locator('.fls li b').allInnerTexts()).join();
/** Reads until it's what it should be, for up to ten seconds. It gives back what it read last if it never is. */
async function until(read, fits) {
  let saw;
  for (const end = Date.now() + 10_000; Date.now() < end; await new Promise((done) => setTimeout(done, 50))) {
    saw = await read();
    if (fits instanceof RegExp ? fits.test(saw) : saw === fits) return [true];
  }
  return [false, saw];
}
const flat = async (page, selector) => (await page.locator(selector).first().innerText()).replace(/\s+/g, ' ').trim();
/** What a call gives, once it's worked out. */
const gives = async (page, fits, call) => {
  if (call !== undefined) await callField(page).fill(call);
  return until(() => flat(page, '.ftr output'), fits);
};
const shows = (page, selector, fits) => until(() => flat(page, selector), fits);
const mistake = (page, fits) => shows(page, '.qms', fits);
const count = (page, selector, n) => until(() => page.locator(selector).count(), n);
const write = (page, words) => editor(page).fill(words);
const DOUBLE = "-- Twice as much.\nfn double(n: int) -> int:\n  n * 2";

screen('the list: yours, and what comes with DTL', async ({ open, ok }) => {
  const page = await open('functions', still);
  ok('the first of yours is open', /^-- Whole days/.test(await editor(page).inputValue()));
  const all = await text(page, '.fls');
  ok('where they are from', /From your code\s+days_waiting[^]*is_overdue[^]*Made in Acme\s+clean_subject[^]*waiting_note[^]*Come with DTL/.test(all), all);
  const family = (name) => page.locator('.flf', { hasText: name });
  ok('the rest is shut', (await family('Texts').getAttribute('aria-expanded')) === 'false' && !/upper/.test(await names(page)));
  await family('Texts').click();
  ok('a click opens it', /upper/.test(await names(page)));
  await family('Texts').click();
  ok('and shuts it', !/upper/.test(await names(page)));
  const find = page.locator('#function-filter');
  await find.fill('uuid');
  ok('looking for one', /id::uuid/.test(await names(page)) && !/days_waiting/.test(await names(page)), await names(page));
  ok('what you look for stays out', await page.locator('.flf').first().isDisabled());
  ok('random ones say so', (await page.locator('.fls [aria-label="Random"], .fls :text("Random")').count()) > 0);
  await find.fill('system::datetime::add');
  ok('by its other name', (await names(page)) === 'dt_add', await names(page));
  await find.fill('one line, no longer');
  ok('by what yours is for', (await names(page)) === 'clean_subject', await names(page));
  await find.fill('zzz');
  ok('nothing', /No function has that/.test(await list(page).innerText()));
  await find.fill('');
  await go(page, 'functions/dt_add');
  ok('its family opens with it', (await family('Dates').getAttribute('aria-expanded')) === 'true');
  await go(page, 'functions/nope');
  ok("one that isn't there", /There's no function called nope\./.test(await text(page, '.edb .emp')));

  const other = await open('functions', { ...still, scope: 'Globex' });
  ok('another tenant made none', /Made in Globex\s+Nothing yet/.test(await text(other, '.fls')), await text(other, '.fls'));
});

screen('one that comes with DTL', async ({ open, ok }) => {
  const page = await open('functions/dt_add', still);
  const about = await text(page, '.fbi');
  ok('how to call it', (await page.locator('.fbi h2').innerText()).trim() === 'dt_add(dt, amount, unit) -> datetime');
  ok('what to look out for', /31 January plus a month is 3 March, because February has no 31st/.test(about), about);
  ok('with nothing in it', /The error wrong_type for null\s+The error bad_value for ""\s+The error wrong_type for \[\]/.test(about), about);
  ok('the rest', /Can stop with\s+bad_value\s+wrong_type\s+Also called\s+system::datetime::add\s+Stable/.test(about), about);
  ok('the bar', /Built in/.test(await text(page, '.edh')) && /every tenant has it/.test(await page.locator('.sts').innerText()));
  ok('its example is worked out', ...(await gives(page, 'as_datetime("2026-03-03T00:00:00Z") datetime')));
  ok('and yours', ...(await gives(page, '1 int', 'dt_add("2026-01-31", 1, "day") | day')));
  ok("what the example can't run", ...(await gives(page, /This example can't run json::parse/, 'json::parse("1")')));
  ok('what stops it', ...(await gives(page, /There's no unit called "moon"/, 'dt_add("2026-01-31", 1, "moon")')));
  ok('no test to keep', !(await page.getByRole('button', { name: 'Keep as a test' }).count()));

  await go(page, 'functions/as_bool');
  ok('one answer for all three', ...(await shows(page, '.fbi', /With nothing in it false for null, "" and \[\]/)));
  await go(page, 'functions/max');
  ok('two ways to call it', (await page.locator('.fbi h2 pre').count()) === 2);
  await go(page, 'functions/now');
  ok('one with the clock', ...(await gives(page, /^as_datetime\("2026-12-29T18:00:00Z"\)/)));
  ok('and it stands still', /always 29 December 2026, 18:00/.test(await text(page, '.fbi')));
  await go(page, 'functions/json::parse');
  ok("one the example can't run", /This example can't run it\. It's part of DTL/.test(await text(page, '.fbi')) && !(await callField(page).count()));
  ok('and its address', at(page).endsWith('/json::parse') || at(page).endsWith('/json%3A%3Aparse'), at(page));
});

screen('one from your code', async ({ open, ok }) => {
  const page = await open('functions/days_waiting', still);
  ok('you can only read it', (await editor(page).getAttribute('readonly')) !== null && !(await save(page).count()));
  await editor(page).focus();
  await page.keyboard.press('Enter');
  ok('no key changes it', (await editor(page).inputValue()).split('\n').length === 3);
  ok('it says where it changes', /It only changes in your code/.test(await page.locator('.sts').innerText()));
  ok('the first test is what it tries', (await callField(page).inputValue()).startsWith('days_waiting("2026-12-21T09'));
  ok('and works out', ...(await gives(page, '8 int')));
  ok('it uses the clock', /Uses the clock\. Its answer changes[^]*always 29 December/.test(await text(page, '.fus')), await text(page, '.fus'));
  await view(page, 'Tests');
  ok('its tests', ...(await count(page, '.fwt.ok', 3)));
  ok('only to read', !(await page.locator('.fte input').count()));
  ok('nothing to add', !(await page.getByRole('button', { name: 'Add a test' }).count()));
  ok('no versions', !(await page.locator('.fun .vws button', { hasText: 'Versions' }).count()));
  await view(page, 'Used by');
  ok('what calls it', /is_overdue[^]*waiting_note/.test(await text(page, '.fub')) && /isn't settled yet/.test(await text(page, '.fus')));
  await page.locator('.fub a', { hasText: 'is_overdue' }).click();
  ok('goes there', at(page) === 'functions/is_overdue', at(page));
  await view(page, 'Used by');
  ok('nobody calls that one', /None of your other functions calls is_overdue/.test(await text(page, '.fus')));
});

screen('writing one', async ({ open, ok }) => {
  const page = await open('functions/new', still);
  ok('something to begin with', /^-- What it's for\.\nfn name_it/.test(await editor(page).inputValue()) && (await save(page).isDisabled()));
  ok('and no past', (await page.locator('.fun .vws button').count()) === 2);
  ok('a call that fits', (await callField(page).inputValue()) === 'name_it("some text")');
  ok('and what it gives', ...(await gives(page, '"some text" string')));
  await write(page, 'fn wait(a: datetime) -> int:\n  days_wating(a, null)');
  ok('a mistake', ...(await mistake(page, /^There's no function called days_wating\. Make it days_waiting$/)));
  const [box, room] = [await page.locator('.qms button').boundingBox(), page.viewportSize().width];
  ok('the button is in sight', box.x + box.width < room, box);
  ok("you can't save it", await save(page).isDisabled());
  ok('the line under it is under it', await page.evaluate(() => {
    const u = document.querySelector('.qer u').getBoundingClientRect();
    const field = document.querySelector('.qet textarea');
    const { left, top } = field.getBoundingClientRect();
    const { paddingLeft, paddingTop } = getComputedStyle(field);
    // the second line, two characters in
    return Math.abs(u.left - left - parseFloat(paddingLeft) - 2 * (u.width / 11)) < 2 && Math.abs(u.top - top - parseFloat(paddingTop) - 23) < 8;
  }));
  ok('it keeps the call it had', (await callField(page).inputValue()) === 'name_it("some text")', await callField(page).inputValue());
  ok('and says nothing about where it can go', !(await page.locator('.fmk').count()));
  await page.keyboard.press('Control+s');
  ok('not with keys either', at(page) === 'functions/new');
  await page.getByRole('button', { name: 'Make it days_waiting' }).click();
  ok('a click makes it right', ...(await mistake(page, '')));
  ok('and you can go on', /days_waiting\(a/.test(await editor(page).inputValue()) && (await focused(page, 'textarea')));
  ok('another call fits now', ...(await gives(page, '8 int')));
  await write(page, DOUBLE);
  await view(page, 'Tests');
  ok('no tests yet', /No tests yet/.test(await text(page, '.fus')));
  await view(page, 'Try it');
  ok('it works while you write', ...(await gives(page, '8 int', 'double(4)')));
  await page.getByRole('button', { name: 'Keep as a test' }).click();
  ok('kept', (await page.getByLabel('Call 1', { exact: true }).inputValue()) === 'double(4)');
  ok('and right', ...(await count(page, '.fwt.ok', 1)));
  await view(page, 'Try it');
  ok('once is enough', !(await page.getByRole('button', { name: 'Keep as a test' }).count()));
  await go(page, 'functions/upper');
  await go(page, 'functions/new');
  ok('it is still there when you come back', (await editor(page).inputValue()) === DOUBLE && (await callField(page).inputValue()) === 'double(4)');
  await editor(page).focus();
  await page.keyboard.press('Control+s');
  await settle(page, 100);
  ok('saved under its name', at(page) === 'functions/double' && /Saved double/.test(await said(page)), [at(page), await said(page)]);
  ok('and in the list', /clean_subject,waiting_note,double/.test(await names(page)) && !/New function/.test(await names(page)), await names(page));
  ok('saved', await save(page).isDisabled());
});

screen('changing one', async ({ open, ok }) => {
  const page = await open('functions/clean_subject', still);
  const before = await editor(page).inputValue();
  await write(page, before.replace('truncate(keep)', 'truncate(keep) | upper'));
  await view(page, 'Tests');
  ok('the tests go wrong', ...(await shows(page, '.fte', /Gave "CHARGED TWICE"/)));
  ok('and are counted', ...(await shows(page, '.fun .vws', /2 of 2 wrong/)));
  ok('the list says so too', (await page.locator('.fls li', { hasText: 'clean_subject' }).getByText('Not saved yet').count()) + (await page.locator('.fls li', { hasText: 'clean_subject' }).locator('[aria-label="Not saved yet"], [data-tip="Not saved yet"]').count()) > 0);
  await save(page).click();
  ok('so it is refused', /doesn't give what its test says/.test(await said(page)), await said(page));
  await page.getByRole('button', { name: 'Undo changes' }).click();
  ok('undone', (await editor(page).inputValue()) === before && !(await page.getByRole('button', { name: 'Undo changes' }).count()));
  await page.getByRole('button', { name: 'Add a test' }).click();
  ok('an empty one says what is missing', (await page.locator('.fwt').count()) === 3);
  await page.getByLabel('Call 3', { exact: true }).fill('json::parse("1")');
  await page.getByLabel('What call 3 has to give').fill('1');
  ok("one the example can't run", ...(await shows(page, '.fte', /This example can't run json::parse/)));
  await page.getByLabel('Call 3', { exact: true }).fill('1 / 0');
  ok('one that stops', ...(await shows(page, '.fte', /You can't divide by zero/)));
  await page.getByRole('button', { name: 'Take out test 3' }).click();
  ok('back to where it was', !(await page.getByRole('button', { name: 'Undo changes' }).count()));
  await page.getByRole('button', { name: 'Take out test 2' }).click();
  await save(page).click();
  ok('fewer tests are saved', /Saved clean_subject/.test(await said(page)));

  await view(page, 'Versions');
  ok('that made no version', (await page.locator('.fvs li').count()) === 2 && /Version 2[^]*What you have now/.test(await text(page, '.fvs')));
  const first = page.locator('.fvs li').nth(1);
  await first.locator('button').first().click();
  ok('what it was', /subject \| trim/.test(await first.innerText()));
  await first.locator('button').first().click();
  ok('shut again', !/subject \| trim/.test(await first.innerText()));
  await first.getByRole('button', { name: /^Bring version \d+ back$/ }).click();
  ok('it is in the text, and not saved', /subject \| trim/.test(await editor(page).inputValue()) && !(await save(page).isDisabled()));
  await page.getByRole('button', { name: 'Undo changes' }).click();
  await write(page, before.replace('One line', 'A line'));
  await save(page).click();
  ok('a new version', (await page.locator('.fvs li').count()) === 3 && /Version 3\s*You just now/.test(await text(page, '.fvs')), await text(page, '.fvs'));
  await write(page, before.replace('fn clean_subject', 'fn tidy'));
  await save(page).click();
  ok('another name is another function', /This one is called clean_subject/.test(await said(page)), await said(page));
});

screen('taking one out', async ({ open, ok }) => {
  const page = await open('functions/new', still);
  await write(page, 'fn twice(a: string) -> string:\n  clean_subject(a) + clean_subject(a)');
  await save(page).click();
  await go(page, 'functions/clean_subject');
  await page.locator('.cfm summary').click();
  ok('not while another one calls it', /twice calls it\. Change that one first/.test(await text(page, '.cfm')) && !(await page.getByRole('button', { name: 'Delete it' }).count()));
  await page.keyboard.press('Escape');
  await go(page, 'functions/twice');
  await page.locator('.cfm summary').click();
  // the page has nothing left to do, so what fails is the server
  await settle(page, 900);
  await failNext(page, 'some', 'text');
  await page.getByRole('button', { name: 'Delete it' }).click();
  ok('a server that says no', at(page) === 'functions/twice' && /The line went dead/.test(await said(page)), [at(page), await said(page)]);
  await page.locator('.cfm summary').click();
  if (!(await page.getByRole('button', { name: 'Delete it' }).isVisible())) await page.locator('.cfm summary').click();
  await page.getByRole('button', { name: 'Delete it' }).click();
  ok('gone', !/twice/.test(await names(page)) && /Deleted twice/.test(await said(page)), [at(page), await names(page)]);
});

screen('a server that dies while it works something out', async ({ open, ok }) => {
  const page = await open('functions/clean_subject', still);
  ok('fine at first', ...(await gives(page, '"Charged twice" string')));
  await failNext(page, 'forEach', 'type');
  ok('it says so', ...(await gives(page, /The line went dead/, 'clean_subject("a")')));
  ok('and goes on', ...(await gives(page, '"b" string', 'clean_subject("b")')));
});

screen('words while you type', async ({ open, ok }) => {
  const page = await open('functions/new', still);
  const field = editor(page);
  await field.fill('');
  await field.pressSequentially('fn f(a: st');
  const options = page.locator('.qsg li');
  ok('what fits', (await options.allInnerTexts()).join().startsWith('string'), await options.allInnerTexts());
  await page.keyboard.press('Tab');
  ok('Tab fills it in', (await field.inputValue()) === 'fn f(a: string' && !(await options.count()));
  await field.pressSequentially(') -> string:');
  await page.keyboard.press('Enter');
  ok('the next line goes further in', (await field.inputValue()).endsWith(':\n  '), await field.inputValue());
  await field.pressSequentially('let b = a');
  await page.keyboard.press('Enter');
  await field.pressSequentially('b | tr');
  ok('and stays there', (await field.inputValue()).endsWith('a\n  b | tr'), await field.inputValue());
  const picked = async () => (await page.locator('.qsg [aria-selected="true"] code').innerText());
  const first = await picked();
  await page.keyboard.press('ArrowDown');
  const second = await picked();
  await page.keyboard.press('ArrowUp');
  ok('the arrows go through them', first !== second && (await picked()) === first, [first, second]);
  await page.keyboard.press('Escape');
  ok('Escape puts them away', !(await options.count()));
  await page.keyboard.type('i');
  ok('and they come back', (await options.count()) > 0);
  await field.click({ position: { x: 300, y: 60 } });
  ok('a click in the text puts them away too', !(await options.count()));
  await page.keyboard.press('Control+End');
  await page.keyboard.press('End');
  await page.keyboard.press('Backspace');
  await options.filter({ hasText: /^trim\b/ }).first().hover();
  await options.filter({ hasText: /^trim\b/ }).first().click();
  ok('so does a click on one', /b \| trim\w*$/.test(await field.inputValue()) && (await focused(page, 'textarea')), await field.inputValue());
  await page.keyboard.press('Control+a');
  ok('where you are', /Line \d+, column \d+/.test(await page.locator('.sts').innerText()));
  await field.fill('fn f(a: st');
  await field.pressSequentially('r');
  await page.keyboard.press('Enter');
  ok('Enter takes one too', (await field.inputValue()) === 'fn f(a: string', await field.inputValue());
  await field.fill(`${'\n'.repeat(60)}fn f(a: st`);
  await field.press('End');
  await page.keyboard.press('Control+End');
  await page.keyboard.type('r');
  await settle(page, 60);
  const box = await page.locator('.qsg').boundingBox();
  ok('at the bottom they go over the line', box && box.y + box.height <= 900, box);
  await page.locator('.qed .scx > div, .qed .sbx > div').first().evaluate((e) => e.scrollBy(0, -40));
  await field.blur();
  ok('and leave with the field', !(await options.count()));
});

/** The clock stands still, so what comes a moment after you stopped typing doesn't come yet. */
const stop = async (page) => {
  await page.clock.install();
  await page.clock.pauseAt(Date.now() + 60_000);
};
const later = (page) => page.clock.runFor(2000);
const keep = (page) => page.getByRole('button', { name: 'Keep as a test' });
const isOld = async (page, selector) => (await page.locator(selector).first().getAttribute('aria-busy')) === 'true';

screen('an old answer never passes for a new one', async ({ open, ok }) => {
  const page = await open('functions/clean_subject', still);
  const before = await editor(page).inputValue();
  ok('an answer', ...(await gives(page, '"a" string', 'clean_subject("a")')));
  ok('that you can keep', !(await isOld(page, '.ftr output')) && (await keep(page).isEnabled()));
  await stop(page);
  await callField(page).fill('clean_subject("b")');
  ok('another call: it says the answer is old', (await isOld(page, '.ftr output')) && (await keep(page).isDisabled()));
  await later(page);
  ok('then comes the new one', ...(await gives(page, '"b" string')));
  ok('and you can keep that', !(await isOld(page, '.ftr output')) && (await keep(page).isEnabled()));
  await write(page, before.replace('truncate(keep)', 'truncate(keep) | upper'));
  ok('another text: old too', (await isOld(page, '.ftr output')) && (await keep(page).isDisabled()));
  await later(page);
  ok('and then new', ...(await gives(page, '"B" string')));
  await view(page, 'Tests');
  ok('its tests go wrong', ...(await count(page, '.fwt.fbd', 2)));
  ok('and are about this text', !(await isOld(page, '.fwt')));
  await write(page, before);
  ok('back: how they went is old', await isOld(page, '.fwt'));
  await later(page);
  ok('and right again', ...(await count(page, '.fwt.ok', 2)));
  await view(page, 'Try it');
  await go(page, 'functions/waiting_note');
  ok("another function doesn't show this one's", !/"[bB]"/.test(await text(page, '.ftr output')), await text(page, '.ftr output'));
  await go(page, 'functions/upper');
  ok('nor does a built-in one', !/waiting|"[bB]"/i.test(await text(page, '.ftr output')), await text(page, '.ftr output'));
});

screen('only what reads back as the same can be a test', async ({ open, ok }) => {
  const page = await open('functions/clean_subject', still);
  ok('the smallest whole number', ...(await gives(page, /can't keep it as a test, because it doesn't read back/, '-9223372036854775807 - 1')));
  ok('no button for it', await keep(page).isDisabled());
  ok('a long one shows its beginning', ...(await gives(page, /and [\d,]+ more characters/, 'range(0, 5000)')));
  ok('and the next is fine', ...(await gives(page, '2 int', '1 + 1')));
  ok('with the button', await keep(page).isEnabled());
  await keep(page).click();
  await page.getByLabel('Call 3', { exact: true }).fill('range(0, 5000)');
  ok('a wrong one that is long', ...(await shows(page, '.fte', /and [\d,]+ more characters/)));
});

screen('the call you wrote stays with its function', async ({ open, ok }) => {
  const page = await open('functions/dt_add', still);
  const call = 'dt_add("2026-01-31", 1, "day")';
  await callField(page).fill(call);
  await go(page, 'functions/clean_subject');
  await callField(page).fill('clean_subject("mine")');
  await go(page, 'queries');
  await go(page, 'functions/clean_subject');
  ok('after another page', (await callField(page).inputValue()) === 'clean_subject("mine")', await callField(page).inputValue());
  await go(page, 'functions/dt_add');
  ok('and for a built-in one', (await callField(page).inputValue()) === call, await callField(page).inputValue());
});

screen('every tenant has its own drafts', async ({ open, ok }) => {
  const page = await open('functions/new', still);
  const to = (scope, name) =>
    page.evaluate((hash) => {
      history.pushState(null, '', hash);
      dispatchEvent(new HashChangeEvent('hashchange'));
    }, `#${scope}/${name}`);
  await write(page, DOUBLE);
  await callField(page).fill('double(21)');
  await to('Globex', 'new');
  ok('not there in another one', ...(await until(() => editor(page).inputValue(), /name_it/)));
  ok('nor its call', !/double/.test(await callField(page).inputValue()), await callField(page).inputValue());
  await to('Acme', 'new');
  ok('and still there in its own', ...(await until(() => editor(page).inputValue(), DOUBLE)));
  ok('with its call', (await callField(page).inputValue()) === 'double(21)', await callField(page).inputValue());
});

screen('a name that every object has', async ({ open, ok }) => {
  const page = await open('functions/constructor', still);
  ok("isn't there yet", /There's no function called constructor\./.test(await text(page, '.edb .emp')));
  await go(page, 'functions/new');
  await write(page, 'fn constructor(a: toString) -> int:\n  1');
  await save(page).click();
  ok('is saved like any other', at(page) === 'functions/constructor' && /Saved constructor/.test(await said(page)), [at(page), await said(page)]);
  ok('and works', ...(await gives(page, '1 int')));
  ok('with nothing left to save', await save(page).isDisabled());
  await go(page, 'functions/new');
  await write(page, 'fn Print(a: int) -> int:\n  a');
  await save(page).click();
  ok('one that DTL has is refused', at(page) === 'functions/new' && /Print/.test(await said(page)) && !/Saved/.test(await said(page)), await said(page));
});

screen('what you type while it is being saved', async ({ open, ok }) => {
  const page = await open('functions/new', still);
  await write(page, DOUBLE);
  // both before the answer comes
  await page.evaluate((words) => {
    const field = document.querySelector('.qet textarea');
    [...document.querySelectorAll('button')].find((b) => b.getAttribute('aria-label') === 'Save' || b.textContent === 'Save').click();
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(field, words);
    field.dispatchEvent(new Event('input', { bubbles: true }));
  }, `${DOUBLE} + 1`);
  ok('it goes on under its name', ...(await until(() => at(page), 'functions/double')));
  ok('with what you typed', ...(await until(() => editor(page).inputValue(), `${DOUBLE} + 1`)));
  ok('which you can still save', await save(page).isEnabled());
  await go(page, 'functions/new');
  ok('and the next one starts empty', /name_it/.test(await editor(page).inputValue()), await editor(page).inputValue());
});

screen('the text field says to everybody what it shows', async ({ open, ok }) => {
  const page = await open('functions/new', still);
  const field = editor(page);
  const says = (name) => field.getAttribute(name);
  ok('fine', (await says('aria-invalid')) === 'false');
  await write(page, 'fn f(a: int) -> int:\n  let b = 1\n  let b = 2\n  b');
  ok('a mistake with what to do, and no button', ...(await mistake(page, "There's already something called b. A name can't get another value. Pick a new one.")));
  ok('it is wrong', (await says('aria-invalid')) === 'true');
  const why = await page.evaluate(() => document.getElementById(document.querySelector('.qet textarea').getAttribute('aria-describedby')).innerText);
  ok('and says why', /already something called b/.test(why), why);
  await field.fill('');
  await field.pressSequentially('fn f(a: st');
  const picked = await page.evaluate(() => {
    const field = document.querySelector('.qet textarea');
    const of = (name) => document.getElementById(field.getAttribute(name));
    return [of('aria-controls')?.getAttribute('role'), of('aria-activedescendant')?.innerText];
  });
  ok('which word is picked', picked[0] === 'listbox' && /^string/.test(picked[1]), picked);
  await page.keyboard.press('Tab');
  ok('filled in', (await field.inputValue()) === 'fn f(a: string' && (await says('aria-controls')) === null);
  await page.keyboard.press('ControlOrMeta+z');
  ok("the browser's undo takes it back", /^fn f\(a: s?t?$/.test(await field.inputValue()), await field.inputValue());
  await field.fill('');
  await field.pressSequentially('fn f(a: st');
  for (const key of ['Home', 'PageUp']) {
    ok(`the words are there before ${key}`, (await page.locator('.qsg').count()) === 1);
    await page.keyboard.press(key);
    ok(`and gone after it`, !(await page.locator('.qsg').count()));
    await page.keyboard.press('End');
    await page.keyboard.press('Backspace');
  }
});

screen('two things at once', async ({ open, ok }) => {
  const page = await open('functions/new', still);
  await write(page, DOUBLE);
  await settle(page, 900);
  await failNext(page, 'some', 'text');
  await save(page).click();
  ok('it stays when the server says no', at(page) === 'functions/new' && (await editor(page).inputValue()) === DOUBLE, [at(page), await said(page)]);
  await save(page).click();
  ok('the next time it goes', at(page) === 'functions/double', at(page));
  await write(page, `${DOUBLE} + 1`);
  await page.locator('.edt a, .tbs a').first().press('Delete').catch(() => {});
  await go(page, 'functions/double');
  ok('what you wrote is kept until you save or undo', (await editor(page).inputValue()) === `${DOUBLE} + 1`);
});

screen('how high the text is, which Settings can forget', async ({ open, ok }) => {
  const page = await open('functions/clean_subject', still);
  const line = page.getByRole('separator', { name: 'Height of the text' });
  const before = (await line.boundingBox()).y;
  await line.focus();
  await page.keyboard.press('ArrowDown');
  ok('it moves', (await until(async () => (await line.boundingBox()).y > before, true))[0]);
  await go(page, 'settings/browser');
  ok('and Settings says what it is', ...(await until(() => text(page, 'main'), /How high you pulled the text of a function/)));
});

screen('on a phone', async ({ open, ok }) => {
  const page = await open('functions/clean_subject', { ...still, width: 390, height: 844 });
  await view(page, 'Tests');
  const { width } = await page.getByLabel('Call 1', { exact: true }).boundingBox();
  ok('a test has the whole width', width > 330, width);
  ok('no column to count', !/Line \d/.test(await page.locator('.sts').innerText()));
  await write(page, 'fn clean_subject(a: string) -> string:\n  trm(a)');
  ok('a mistake goes under the text', ...(await mistake(page, /no function called trm/)));
  ok('and all of it fits', !(await layoutProblems(page)), await layoutProblems(page));
  await write(page, '');
  await editor(page).pressSequentially('fn f(a: st');
  const word = await page.locator('.qsg li').first().boundingBox();
  ok('a word is high enough for a finger', word.height >= 44, word);
});

screen('a mistake on a middle width, in the dark', async ({ open, ok }) => {
  const page = await open('functions/clean_subject', { ...still, width: 768, height: 1024, colorScheme: 'dark' });
  await write(page, 'fn clean_subject(a: string) -> string:\n  trm(a)');
  ok('a mistake', ...(await mistake(page, /no function called trm/)));
  ok('it goes under the text, where there is room', (await page.locator('.qed > .qms').count()) === 1);
  ok('and all of it fits', !(await layoutProblems(page)), await layoutProblems(page));
  await page.setViewportSize({ width: 1440, height: 900 });
  ok('with more room it goes behind its line', ...(await count(page, '.qet .qms', 1)));
  // the button is as high as its line there, and you can press it from a bit further away
  const isThere = await page.locator('.qms button').evaluate((e) => {
    const { left, right, top, bottom } = e.getBoundingClientRect();
    return right <= innerWidth && [top - 8, bottom + 8].every((y) => document.elementFromPoint(left + 20, y) === e);
  });
  ok('where the button is in sight, and a finger finds it', isThere);
});
