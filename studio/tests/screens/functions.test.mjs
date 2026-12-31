// Functions: yours, and what comes with DTL. The language itself is in functions-language.test.mjs.
import { at, failNext, focused, go, layoutProblems, said, screens, settle, still, text } from './help.mjs';

const screen = screens();

const editor = (page) => page.getByLabel('The function');
const callField = (page) => page.getByLabel('The call', { exact: true });
const whole = (page) => page.getByRole('button', { name: 'Write the whole call' });
/** Writes the call itself, and not what's in its fields. */
const writeCall = async (page, call) => {
  if (!(await callField(page).count())) await whole(page).click();
  await callField(page).fill(call);
};
/** What's in the fields. */
const fields = async (page) => (await page.locator('.ftr input').evaluateAll((all) => all.map((e) => e.value))).join(' ; ');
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
  if (call !== undefined) await writeCall(page, call);
  return until(() => flat(page, '.fgv'), fits);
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
  ok('so there are no fields, and no way to them', (await callField(page).count()) === 1 && !(await whole(page).count()));
  await go(page, 'functions/round');
  ok('one you can leave out', /You can leave it out/.test(await text(page, '.ftr')), await text(page, '.ftr'));
  await go(page, 'functions/now');
  ok('one with the clock', ...(await gives(page, /^as_datetime\("2026-12-29T18:00:00Z"\)/)));
  ok('and it stands still', /always 29 December 2026, 18:00/.test(await text(page, '.fty')));
  ok('nothing goes in', /Nothing goes into this one/.test(await text(page, '.fty')));
  await go(page, 'functions/json::parse');
  ok("one the example can't run", /This example can't run it\. It's part of DTL/.test(await text(page, '.fty')) && !(await page.locator('.fty input').count()));
  ok('and its address', at(page).endsWith('/json::parse') || at(page).endsWith('/json%3A%3Aparse'), at(page));
});

screen('one from your code', async ({ open, ok }) => {
  const page = await open('functions/days_waiting', still);
  ok('you can only read it', (await editor(page).getAttribute('readonly')) !== null && !(await save(page).count()));
  await editor(page).focus();
  await page.keyboard.press('Enter');
  ok('no key changes it', (await editor(page).inputValue()).split('\n').length === 3);
  ok('it says where it changes', /It only changes in your code/.test(await page.locator('.sts').innerText()));
  ok('the first test is what it tries', (await fields(page)) === '"2026-12-21T09:00:00Z" ; null', await fields(page));
  ok('and works out', ...(await gives(page, '8 int')));
  ok('it uses the clock', /always 29 December/.test(await text(page, '.fty')), await text(page, '.fty'));
  ok('its tests', ...(await count(page, '.fwt.ok', 3)));
  ok('only to read', !(await page.locator('.fte input').count()));
  ok('nothing to add', !(await page.getByRole('button', { name: 'Add a test' }).count()));
  ok('no versions', !(await page.locator('.fun .vws button', { hasText: 'Versions' }).count()));
  await view(page, 'Used by');
  ok('what calls it', /is_overdue[^]*waiting_note/.test(await text(page, '.fub')) && /isn't settled yet/.test(await text(page, '.fus')));
  ok('where it can go', /Uses the clock\. Its answer changes/.test(await text(page, '.fus')), await text(page, '.fus'));
  await page.locator('.fub a', { hasText: 'is_overdue' }).click();
  ok('goes there', at(page) === 'functions/is_overdue', at(page));
  await view(page, 'Used by');
  ok('nobody calls that one', /None of your other functions calls is_overdue/.test(await text(page, '.fus')));
});

screen('writing one', async ({ open, ok }) => {
  const page = await open('functions/new', still);
  ok('something to begin with', /^-- What it's for\.\nfn name_it/.test(await editor(page).inputValue()) && (await save(page).isDisabled()));
  ok('and no past', (await page.locator('.fun .vws button').count()) === 1);
  ok('something that fits', (await fields(page)) === '"some text"');
  ok('and what it gives', ...(await gives(page, '"some text" string')));
  await write(page, 'fn wait(a: datetime) -> int:\n  1 +');
  ok('a mistake with nothing to add', ...(await mistake(page, 'A value goes here.')));
  ok('it keeps the fields it had', (await fields(page)) === '"some text"', await fields(page));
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
  ok('the first line is right, so the field goes by that', (await fields(page)) === '"2026-12-21"', await fields(page));
  await page.keyboard.press('Control+s');
  ok('not with keys either', at(page) === 'functions/new');
  await page.getByRole('button', { name: 'Make it days_waiting' }).click();
  ok('a click makes it right', ...(await mistake(page, '')));
  ok('and you can go on', /days_waiting\(a/.test(await editor(page).inputValue()) && (await focused(page, 'textarea')));
  ok('something else fits now', ...(await gives(page, '8 int')));
  ok('in its field', (await fields(page)) === '"2026-12-21"', await fields(page));
  await write(page, DOUBLE);
  ok('no tests yet', /No tests yet/.test(await text(page, '.fus')));
  ok('it works while you write', ...(await gives(page, '8 int', 'double(4)')));
  await page.getByRole('button', { name: 'Keep as a test' }).click();
  ok('kept', (await page.getByLabel('Call 1', { exact: true }).inputValue()) === 'double(4)');
  ok('and right', ...(await count(page, '.fwt.ok', 1)));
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
  await page.getByRole('button', { name: 'Try call 2' }).click();
  ok('one click tries a test', ...(await gives(page, '"Where is ..." string')));
  ok('in the fields', (await fields(page)) === '"Where is my refund?" ; 12', await fields(page));
  await page.getByRole('button', { name: 'Take out test 2' }).click();
  await save(page).click();
  ok('fewer tests are saved', /Saved clean_subject/.test(await said(page)));
  await view(page, 'Used by');
  ok('where it can go', /Stable\./.test(await text(page, '.fus')), await text(page, '.fus'));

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
  ok('that you can keep', !(await isOld(page, '.fgv')) && (await keep(page).isEnabled()));
  await stop(page);
  await writeCall(page, 'clean_subject("b")');
  ok('another call: it says the answer is old', (await isOld(page, '.fgv')) && (await keep(page).isDisabled()));
  await later(page);
  ok('then comes the new one', ...(await gives(page, '"b" string')));
  ok('and you can keep that', !(await isOld(page, '.fgv')) && (await keep(page).isEnabled()));
  await write(page, before.replace('truncate(keep)', 'truncate(keep) | upper'));
  ok('another text: old too', (await isOld(page, '.fgv')) && (await keep(page).isDisabled()));
  await later(page);
  ok('and then new', ...(await gives(page, '"B" string')));
  await view(page, 'Tests');
  ok('its tests go wrong', ...(await count(page, '.fwt.fbd', 2)));
  ok('and are about this text', !(await isOld(page, '.fwt')));
  await write(page, before);
  ok('back: how they went is old', (await isOld(page, '.fwt')) && (await isOld(page, '.fun .vws small')));
  const looks = await page.locator('.fwt, .fgv, .fun .vws small').evaluateAll((all) => all.map((e) => `${e.getAttribute('aria-busy')} ${getComputedStyle(e).opacity}`));
  ok('and looks it', looks.filter((l) => l === 'true 0.4').length === 4, looks);
  await later(page);
  ok('and right again', ...(await count(page, '.fwt.ok', 2)));
  await go(page, 'functions/waiting_note');
  ok("another function doesn't show this one's", !/"[bB]"/.test(await text(page, '.fgv')), await text(page, '.fgv'));
  await go(page, 'functions/upper');
  ok('nor does a built-in one', !/waiting|"[bB]"/i.test(await text(page, '.fgv')), await text(page, '.fgv'));
});

screen('only what reads back as the same can be a test', async ({ open, ok }) => {
  const page = await open('functions/clean_subject', still);
  ok('the smallest whole number', ...(await gives(page, /can't keep it as a test, because it doesn't read back/, '-9223372036854775807 - 1')));
  ok('no button for it', await keep(page).isDisabled());
  ok('nor for luck', ...(await gives(page, /can't keep it as a test, because it can be something else the next time/, 'random_int(4, 4)')));
  ok('and no button either', await keep(page).isDisabled());
  ok('a long one shows its beginning', ...(await gives(page, /and [\d,]+ more characters.*because it's too long/, 'range(0, 5000)')));
  ok('and the next is fine', ...(await gives(page, '2 int', '1 + 1')));
  ok('with the button', await keep(page).isEnabled());
  await keep(page).click();
  await page.getByLabel('Call 3', { exact: true }).fill('range(0, 5000)');
  ok('a wrong one that is long', ...(await shows(page, '.fte', /and [\d,]+ more characters/)));
});

screen('the call you wrote stays with its function', async ({ open, ok }) => {
  const page = await open('functions/dt_add', still);
  const call = 'dt_add("2026-01-31", 1, "day")';
  await writeCall(page, call);
  await go(page, 'functions/clean_subject');
  await writeCall(page, 'clean_subject("mine")');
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
  await writeCall(page, 'double(21)');
  await to('Globex', 'new');
  ok('not there in another one', ...(await until(() => editor(page).inputValue(), /name_it/)));
  ok('nor its call', (await fields(page)) === '"some text"', await fields(page));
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

screen('a keyboard that puts words together', async ({ open, ok }) => {
  const page = await open('functions/new', still);
  await editor(page).focus();
  const enter = (isComposing) =>
    editor(page).evaluate((e, isComposing) => e.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true, isComposing })), isComposing);
  ok('its Enter is left alone', await enter(true));
  ok('and no line comes of it', (await editor(page).inputValue()).split('\n').length === 3);
  ok('any other makes one', !(await enter(false)) && (await editor(page).inputValue()).split('\n').length === 4);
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

screen('what goes in, and what each step makes of it', async ({ open, ok }) => {
  const page = await open('functions/clean_subject', still);
  const field = (name) => page.locator('.ftr').getByLabel(name, { exact: true });
  const steps = (fits) => shows(page, '.fsp ol', fits);
  await field('subject').fill('"b"');
  ok('one field, and the other stays empty', (await fields(page)) === '"b" ; ', await fields(page));
  await page.getByRole('button', { name: 'Try call 1' }).click();
  ok('a field for each', (await fields(page)) === '"  Charged   twice " ; ' && /keep int 60 if you leave it out/.test((await text(page, '.ftr')).replace(/\s+/g, ' ')), await text(page, '.ftr'));
  ok('its steps', ...(await steps('subject " Charged twice " normalize_space "Charged twice" truncate(keep) Stays the same')));
  ok('nothing to keep, because it is a test already', !(await keep(page).count()));
  await field('keep').fill('8');
  ok('another answer', ...(await gives(page, '"Charg..." string')));
  ok('and another last step', ...(await steps(/truncate\(keep\) "Charg\.\.\."$/)));
  await field('keep').fill('9');
  const looks = page.locator('.fsp').evaluate((e) => `${e.getAttribute('aria-busy')} ${getComputedStyle(e).opacity}`);
  ok('until then the old ones say that they are', (await looks) === 'true 0.4', await looks);
  ok('and then they are new', ...(await until(() => page.locator('.fsp').getAttribute('aria-busy'), 'false')));
  await field('keep').fill('8');
  await gives(page, '"Charg..." string');
  await whole(page).click();
  ok('the whole call', (await callField(page).inputValue()) === 'clean_subject("  Charged   twice ", 8)' && (await whole(page).getAttribute('aria-pressed')) === 'true');
  await whole(page).click();
  ok('and back', (await fields(page)) === '"  Charged   twice " ; 8', await fields(page));
  await go(page, 'functions/waiting_note');
  await go(page, 'functions/clean_subject');
  await field('subject').fill('');
  ok('an empty one is null', ...(await gives(page, '"" string')));
  ok('and says so', (await field('subject').getAttribute('placeholder')) === 'null' && !(await field('keep').getAttribute('placeholder')));
  await writeCall(page, 'clean_subject("a") + "b"');
  ok('more than the fields can show', ...(await gives(page, '"ab" string')));
  ok('so there is no way back to them', await whole(page).isDisabled());
  await callField(page).fill('clean_subject("a", 1, 2)');
  ok('nor with too much in it', await whole(page).isDisabled());
  await callField(page).fill('');
  ok('an empty call stays empty', (await callField(page).inputValue()) === '');
  ok('and asks for one', ...(await gives(page, /Write a call/)));
  await whole(page).click();
  ok('back to empty fields', (await fields(page)) === ' ; ', await fields(page));

  await go(page, 'functions/waiting_note');
  ok('a line with a name', ...(await steps(/^days = days_waiting\(arrived, solved\) 8 if days == 0/)));

  await go(page, 'functions/new');
  await write(page, 'fn f(a: int) -> int:\n  let b = a | clean_subject | len\n  b / 0\n  b | abs');
  await field('a').fill('123');
  ok('where it stops', ...(await gives(page, /You can't divide by zero/)));
  ok('and what never ran', ...(await steps(/b \/ 0 It stopped here b It didn't get here abs It didn't get here$/)));
  await page.locator('.fsp a', { hasText: 'clean_subject' }).click();
  ok('a step goes to its function', at(page) === 'functions/clean_subject', at(page));
  await go(page, 'functions/new');
  await write(page, 'fn f() -> int:\n  1');
  ok('nothing goes in', ...(await shows(page, '.ftr', /Nothing goes into this one/)));
  ok('one step is no list', ...(await count(page, '.fsp', 0)));
});

/** What the page calls a function with: the whole call, and then the fields again. */
const callIn = async (page) => {
  await whole(page).click();
  const call = await callField(page).inputValue();
  await whole(page).click();
  return call;
};
screen('a field holds one value', async ({ open, ok }) => {
  const page = await open('functions/new', still);
  const field = (name) => page.locator('.ftr').getByLabel(name, { exact: true });
  await write(page, 'fn g(a: any, b: int = a + 1, c: int = 7) -> any:\n  [a, b, c]');
  await field('a').fill('1, 2');
  ok('and not two', ...(await gives(page, "a: There's more here than one value.")));
  await whole(page).click();
  ok('the call is what it makes of them', (await callField(page).inputValue()) === 'g(1, 2)');
  await whole(page).click();
  ok('and the fields are as you left them', (await fields(page)) === '1, 2 ;  ; ', await fields(page));
  ok('that field is marked', (await field('a').getAttribute('aria-invalid')) === 'true' && !(await field('b').getAttribute('aria-invalid')));
  ok('and says what goes in', await field('b').evaluate((e) => /int\s*a \+ 1 if you leave it out/.test(document.getElementById(e.getAttribute('aria-describedby')).innerText)));
  await field('a').fill('10 -- ten');
  ok('a comment is no part of it', ...(await gives(page, '[10, 11, 7] array')));
  await field('c').fill('9');
  ok('one that needs the others has to be there', ...(await gives(page, /^Fill in b too\. It starts with a \+ 1/)));
  await field('b').fill('3');
  ok('and then it works', ...(await gives(page, '[10, 3, 9] array')));
});

screen('the fields never say something else than the call', async ({ open, ok }) => {
  const page = await open('functions/new', still);
  await write(page, 'fn g(a: any, b: any) -> any:\n  [a, b]');
  await view(page, 'Tests');
  await page.getByRole('button', { name: 'Add a test' }).click();
  const test = page.locator('.fte input').first();
  await test.fill('g(1)');
  await page.getByRole('button', { name: 'Try call 1' }).click();
  ok('one with too little in it stays a call', (await callField(page).inputValue()) === 'g(1)');
  ok('and the answer says so', ...(await gives(page, /g takes 2/)));
  await whole(page).click();
  ok('unless you ask for the fields', (await fields(page)) === '1 ; ' && (await callIn(page)) === 'g(1, null)');
  await test.fill('g(1,,2)');
  await page.getByRole('button', { name: 'Try call 1' }).click();
  ok('so does one with a hole in it', (await callField(page).inputValue()) === 'g(1,,2)');
  await test.fill('g(,3)');
  await page.getByRole('button', { name: 'Try call 1' }).click();
  ok('also in front', (await callField(page).inputValue()) === 'g(,3)');
  await test.fill('(1 + 2)');
  await page.getByRole('button', { name: 'Try call 1' }).click();
  ok('and one that calls something else', (await callField(page).inputValue()) === '(1 + 2)' && (await whole(page).isDisabled()));
  await test.fill('g(1, 2) -- why');
  await page.getByRole('button', { name: 'Try call 1' }).click();
  ok('a comment is no hole', (await fields(page)) === '1 ; 2', await fields(page));
  ok('and stays', (await callIn(page)) === 'g(1, 2) -- why');
  await page.locator('.ftr input').first().fill('5');
  await page.getByRole('button', { name: 'Try call 1' }).click();
  ok('a test takes the place of what was in them', (await fields(page)) === '1 ; 2', await fields(page));
});

screen('what you filled in stays with its name', async ({ open, ok }) => {
  const page = await open('functions/new', still);
  const field = (name) => page.locator('.ftr').getByLabel(name, { exact: true });
  const takes = (all) => write(page, `fn g(${all.split('').map((name) => `${name}: any`).join(', ')}) -> any:\n  1`);
  await takes('ab');
  await field('a').fill('"A"');
  await field('b').fill('"B"');
  await takes('xab');
  ok('with one more in front', (await fields(page)) === ' ; "A" ; "B"', await fields(page));
  await takes('ba');
  ok('the other way round', (await fields(page)) === '"B" ; "A"', await fields(page));
  await takes('a');
  await field('a').fill('"C"');
  await takes('ab');
  ok('taken out and put back', (await fields(page)) === '"C" ; "B"', await fields(page));
  await takes('ac');
  ok('under a new name', (await fields(page)) === '"C" ; "B"', await fields(page));
  await write(page, 'fn g(a: any, : any');
  ok('while it has none', (await fields(page)) === '"C" ; "B"', await fields(page));
  await takes('ad');
  ok('and once it does', (await fields(page)) === '"C" ; "B"', await fields(page));
  await editor(page).evaluate((e) => e.setSelectionRange(5, 5));
  await page.keyboard.type('words: any, ');
  ok('with one in front, letter by letter', (await editor(page).inputValue()).startsWith('fn g(words: any, a: any, d: any)') && (await fields(page)) === ' ; "C" ; "B"', await fields(page));
});

screen('a value stays in its field while you type another name', async ({ open, ok }) => {
  const page = await open('functions/new', still);
  const field = (name) => page.locator('.ftr').getByLabel(name, { exact: true });
  /** Takes out this many letters before this place, and types there. */
  const type = async (at, out, letters) => {
    await editor(page).focus();
    await editor(page).evaluate((e, to) => e.setSelectionRange(to, to), at);
    for (let i = 0; i < out; i++) await page.keyboard.press('Backspace');
    await page.keyboard.type(letters);
  };
  const first = async () => (await editor(page).inputValue()).split('\n')[0];
  await write(page, 'fn g(days: any) -> any:\n  1');
  await field('days').fill('30');
  await type(5, 0, 'other_days: any, ');
  ok('one that ends with it', (await first()) === 'fn g(other_days: any, days: any) -> any:' && (await fields(page)) === ' ; 30', await fields(page));
  await write(page, 'fn h(id: any, a: any) -> any:\n  1');
  await field('id').fill('"ID"');
  await field('a').fill('"A"');
  await type(7, 2, 'account');
  ok('one that begins like another', (await first()) === 'fn h(account: any, a: any) -> any:' && (await fields(page)) === '"ID" ; "A"', await fields(page));
});

screen('undoing puts every value back in its field', async ({ open, ok }) => {
  const page = await open('functions/clean_subject', still);
  const field = (name) => page.locator('.ftr').getByLabel(name, { exact: true });
  await field('subject').fill('"mine"');
  await field('keep').fill('20');
  const was = await editor(page).inputValue();
  const most = was.replaceAll('keep', 'most');
  await write(page, most);
  await write(page, most.replaceAll(/(?<!_)subject/g, 'keep'));
  ok('under other names', (await fields(page)) === '"mine" ; 20' && (await field('keep').inputValue()) === '"mine"', await fields(page));
  await page.getByRole('button', { name: 'Undo changes' }).click();
  ok('and as they were', (await editor(page).inputValue()) === was && (await field('subject').inputValue()) === '"mine"' && (await field('keep').inputValue()) === '20', await fields(page));
  // it goes on from there
  await write(page, was.replace('(subject', '(x: any, subject'));
  await page.getByRole('button', { name: 'Undo changes' }).click();
  await write(page, was.replaceAll(/(?<!_)subject/g, 'title'));
  ok('also with the next change', (await fields(page)) === '"mine" ; 20', await fields(page));
});

screen('a mistake or a new name takes no fields away', async ({ open, ok }) => {
  const page = await open('functions/clean_subject', still);
  const field = page.locator('.ftr').getByLabel('subject', { exact: true });
  await field.fill('"typed by me"');
  const was = await editor(page).inputValue();
  const other = was.replace('keep: int = 60', 'keep: int = 1 + 60');
  await write(page, other);
  await write(page, `${other} |`);
  ok('a mistake', ...(await mistake(page, /./)));
  ok('leaves them there', (await fields(page)) === '"typed by me" ; ' && /1 \+ 60 if you leave it out/.test(await text(page, '.ftr')), await text(page, '.ftr'));
  await go(page, 'functions/upper');
  await go(page, 'functions/clean_subject');
  ok('also when you come back', (await fields(page)) === '"typed by me" ; ', await fields(page));
  await write(page, was);
  await page.getByRole('button', { name: 'Try call 2' }).click();
  await write(page, was.replace('fn clean_subject', 'fn tidy'));
  ok('a new name', (await fields(page)) === '"Where is my refund?" ; 12', await fields(page));
  ok('is the one that is called', ...(await gives(page, '"Where is ..." string')));
  ok('in the call as well', (await callIn(page)) === 'tidy("Where is my refund?", 12)');
  await writeCall(page, 'tidy("a b", 3)');
  await write(page, was.replace('fn clean_subject', 'fn neat'));
  ok('a call you wrote stays', (await callField(page).inputValue()) === 'tidy("a b", 3)');
  await whole(page).click();
  ok('and has a way back', (await fields(page)) === '"a b" ; 3', await fields(page));
  await page.getByRole('button', { name: 'Undo changes' }).click();
  ok('undoing leaves them too', (await fields(page)) === '"a b" ; 3', await fields(page));
  await field.fill('"kept"');
  await view(page, 'Versions');
  await keep(page).click();
  ok('a test you keep is there to see', /This call/.test(await text(page, '.fus')) && (await page.locator('.fte input').evaluateAll((all) => all.some((e) => e.value === 'clean_subject("kept", 3)'))));
});

screen('a new function can get another name', async ({ open, ok }) => {
  const page = await open('functions/new', still);
  await write(page, 'fn g(a: any) -> any:\n  a');
  await page.getByRole('button', { name: 'Add a test' }).click();
  await page.locator('.fte input').first().fill('g(5)');
  await page.getByRole('button', { name: 'Try call 1' }).click();
  ok('it has a test', (await fields(page)) === '5');
  await editor(page).focus();
  await editor(page).evaluate((e) => e.setSelectionRange(4, 4));
  // on the way it has the name of one that comes with DTL
  for (const key of ['Backspace', 'l', 'e', 'n', 's']) await page.keyboard.press(key);
  ok('the field stays', (await fields(page)) === '5' && /^fn lens\(/.test(await editor(page).inputValue()), await fields(page));
  ok('and it goes by the new name', ...(await gives(page, '5 int')));
  await page.locator('.fte input').first().fill('len([1, 2])');
  await page.getByRole('button', { name: 'Try call 1' }).click();
  ok('another function stays that one', (await callField(page).inputValue()) === 'len([1, 2])');
  ok('and gives what it gives', ...(await gives(page, '2 int')));
});

screen('a step says how much there is', async ({ open, ok }) => {
  const page = await open('functions/new', still);
  await write(page, 'fn g(a: int) -> any:\n  range(0, a) | filter(x => x < 15) | join("0123456789") | upper');
  await page.locator('.ftr input').first().fill('20');
  ok('of a list and of a text', ...(await shows(page, '.fsp ol', /\.\.\.\] 20 values altogether filter.*\.\.\.\] 15 values altogether join/)));
  await write(page, `fn g(a: int) -> any:\n  "${'x'.repeat(300)}" | (x => x)`);
  ok('in characters', ...(await shows(page, '.fsp ol', /\.\.\." 300 characters altogether \(x => x\) Stays the same$/)));
  await write(page, 'fn g(a: int) -> any:\n  [range(0, a)] | map(x => filter(x, y => y < 15))');
  ok('and when it changed out of sight', ...(await shows(page, '.fsp ol', /It changed further in than you can see here$/)));
});

screen('the list says what each does while you look for one', async ({ open, ok }) => {
  const page = await open('functions/clean_subject', still);
  ok('only names', !/no longer than you say/.test(await text(page, '.fls')));
  await page.locator('#function-filter').fill('clean');
  ok('and then what it does', /clean_subject\s+One line, no longer than you say/.test(await text(page, '.fls')), await text(page, '.fls'));
});

screen('only the arrows turn', async ({ open, ok }) => {
  const page = await open('functions/clean_subject', still);
  const turned = (selector, fits) => until(() => page.locator(selector).first().evaluate((e) => getComputedStyle(e).rotate), fits);
  ok('the button for the list stands upright', ...(await turned('.edc button[aria-expanded="true"] .i', 'none')));
  await page.locator('.flf', { hasText: 'Dates' }).click();
  ok('the arrow of an open family points down', ...(await turned('.flf[aria-expanded="true"] .i', '90deg')));
  ok('and of a shut one to the side', ...(await turned('.flf[aria-expanded="false"] .i', 'none')));
  await view(page, 'Versions');
  await page.locator('.fvs button').first().click();
  ok('so does the one of an open version', ...(await turned('.fvs button[aria-expanded="true"] .i', '90deg')));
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
