// Every screen: its layout at each width, its focus rings and the names of its buttons.
import { choose, go, hiddenFocus, layoutProblems, settle, still, text, WIDTHS, screens } from './help.mjs';

const screen = screens();

const STEPS = ['purpose', 'start', 'brain', 'knowledge', 'memory', 'tools', 'changes', 'limits', 'test', 'versions'];

const SCREENS = [
  'agents',
  'agents/new',
  'approvals',
  'runs',
  'people',
  'people/who/priya',
  'people/who/support-team',
  'people/role/auditor',
  'people/role/new',
  'plugins',
  'plugins/audit/may',
  'plugins/watch/settings',
  'plugins/geo',
  'plugins/add',
  'tables',
  'tables/ticket/1039',
  'tables/invoice/INV-2207',
  'tables/webhook_call',
  'queries',
  'queries/new',
  'queries/tickets_by_topic',
  'queries/close_waiting',
  'functions',
  'functions/new',
  'functions/clean_subject',
  'functions/dt_add',
  'functions/json::parse',
  'schema',
  'schema/view/map',
  'schema/customer',
  'schema/agent/triage',
  'branches',
  'branches/new',
  'branches/new-pricing',
  'branches/new-pricing/choose',
  'branches/new-pricing/rows',
  'branches/new-pricing/schema',
  'branches/new-pricing/queries',
  'branches/try-shorter-replies',
  'branches/december-refunds',
  'jobs',
  'jobs/jobs/sync_crm',
  'jobs/jobs/clear_drafts',
  'jobs/jobs/new',
  'jobs/runs/j-418',
  'jobs/runs/j-415',
  'jobs/planned/p-31',
  'jobs/planned/new',
  'signing-in/accounts',
  'signing-in/accounts/jo',
  'signing-in/invitations/i-2',
  'signing-in/invitations/new',
  'signing-in/sessions',
  'signing-in/ways',
  'signing-in/connections/google',
  'signing-in/attempts',
  'signing-in/helping',
  'backups',
  'keys',
  // on a phone these are screens of their own
  'runs/r-3106',
  'approvals/reply',
];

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

const writes = async (page, words) => {
  await go(page, 'queries/new');
  const may = page.getByLabel(/It may write/);
  if (!(await may.isChecked())) await may.check();
  await page.getByLabel('The query').fill(words);
  await page.getByLabel('The query').press('Control+Enter');
  await settle(page, 60);
  await page.getByRole('button', { name: /^Write \d+ change/ }).click();
};

for (const width of WIDTHS)
  screen(`layout at ${width}`, async ({ open, ok }) => {
    // once with everything moving
    const page = await open('agents', { width, ...(width !== 1440 && still) });
    // lower with a mouse than for a finger
    const least = width < 700 ? 44 : 34;
    for (const route of [...SCREENS, ...STEPS.map((s) => `agents/triage/${s}`)]) {
      await go(page, route);
      const problems = await layoutProblems(page, least);
      ok(route, !problems, problems);
    }
  });

for (const route of ['agents/triage/limits', 'agents/triage/tools', 'agents', 'runs', 'tables/ticket/1042'])
  screen(`focus ring on ${route}`, async ({ open, ok }) => {
    const { hidden, stops } = await hiddenFocus(await open(route));
    ok('always shows', !hidden.length && stops > 14, { hidden, stops });
  });

screen('buttons with only an icon', async ({ open, ok }) => {
  const page = await open('keys', still);
  const tip = page.locator('.tip');
  const revoke = page.getByRole('button', { name: 'Revoke billing' });
  await revoke.hover();
  await tip.waitFor();
  ok('say what they do', (await tip.innerText()) === 'Revoke');
  await page.keyboard.press('Escape');
  ok('until you press Escape', !(await tip.count()));
  await page.mouse.move(700, 700);
  await revoke.focus();
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Tab');
  ok('the keyboard shows it too', (await tip.innerText()) === 'Revoke');
  await page.keyboard.press('Enter');
  await settle(page);
  ok('it does it', /Revoked/.test(await page.locator('tr', { hasText: 'billing' }).innerText()));
  for (const route of [...SCREENS, ...STEPS.map((s) => `agents/triage/${s}`)]) {
    await go(page, route);
    const nameless = await page.evaluate(() =>
      [...document.querySelectorAll('.studio :is(button, summary, a)')]
        .filter((e) => e.checkVisibility({ visibilityProperty: true }) && !e.innerText.trim())
        .filter((e) => !e.getAttribute('aria-label') || !e.dataset.tip)
        .map((e) => e.outerHTML.slice(0, 120)),
    );
    ok(`every one has a name on ${route}`, !nameless.length, nameless);
  }
});

for (const width of [360, 390, 760, 981, 1281, 1440, 1920])
  screen(`the new grid at ${width}`, async ({ open, ok }) => {
    const page = await open('tables/invoice', { width, ...still });
    const least = width < 700 ? 44 : 34;
    const look = async (what) => {
      const problems = await layoutProblems(page, least);
      ok(what, !problems, problems);
    };
    await page.locator('.ftp summary').click();
    await panel(page).getByRole('button', { name: 'Add a condition' }).click();
    await where(page, 'amount', 'between', ['100', '2000']);
    await panel(page).getByRole('button', { name: 'Add a group' }).click();
    await where(page, 'customer>plan', 'in', ['Business'], 1);
    await look('the filter');
    await page.locator('.ftp summary').click();
    for (const table of ['customer', 'manual', 'seat', 'login']) {
      await go(page, `tables/${table}`);
      await look(table);
      await page.locator('.kdp summary').click();
      await look(`about ${table}`);
      await page.keyboard.press('Escape');
    }
    await go(page, 'tables/customer');
    await page.locator('[data-at="4 4"]').click();
    ok('unfolds', (await page.locator('.rel2').count()) === 1);
    await look('linked rows');
    await page.locator('.pst summary').click();
    await page.locator('#days-back').fill('5');
    await look('the past');
  });

for (const width of [981, 1440])
  screen(`every screen without the sidebars at ${width}`, async ({ open, ok }) => {
    const page = await open('agents', { width, ...still });
    await page.getByRole('button', { name: 'Fold the menu' }).first().click();
    for (const route of SCREENS) {
      await go(page, route);
      const problems = await layoutProblems(page, 34);
      ok(route, !problems, problems);
    }
    await go(page, 'agents');
    ok('the words on the cards are still there', await page.locator('.gal .gm').first().isVisible());
  });

for (const width of [360, 761, 981, 1440, 2560])
  screen(`in a branch at ${width}`, async ({ open, ok }) => {
    const page = await open('branches/new-pricing', { ...still, width });
    await page.getByRole('button', { name: 'Work in it' }).click();
    for (const route of ['branches', 'tables/invoice', 'tables/invoice/INV-2270', 'schema', 'schema/discount', 'queries', 'agents', 'approvals']) {
      await go(page, route);
      const problems = await layoutProblems(page, width < 700 ? 44 : 34);
      ok(route, !problems, problems);
    }
  });

for (const route of ['branches', 'schema/customer', 'schema', 'queries/overdue_since', 'tables/customer'])
  screen(`focus ring on ${route}`, async ({ open, ok }) => {
    const { hidden, stops } = await hiddenFocus(await open(route));
    ok('always shows', !hidden.length && stops > 14, { hidden, stops });
  });

screen('small things that were never tried', async ({ open, ok }) => {
  const page = await open('agents/triage/purpose', still);
  await page.locator('.eda').getByRole('button', { name: 'Pause' }).click();
  await go(page, 'agents');
  ok('a paused one says so', /Paused/.test(await text(page, '.gal')));
  await go(page, 'tables/ticket');
  await tick(page, 'Status', 'New');
  // it goes away before its tip is there, however slow the computer is
  await page
    .locator('.gt [data-tip]')
    .first()
    .evaluate((button) => {
      button.dispatchEvent(new PointerEvent('pointerover', { bubbles: true }));
      button.remove();
      window.next.router.push('/runs/#Acme');
    });
  await settle(page, 900);
  ok('no tip of a button that is gone', !(await page.locator('.tip').count()));
  await go(page, 'tables/ticket');
  await page.locator('.pst summary').click();
  await page.locator('#days-back').fill('0');
  await page.keyboard.press('Escape');
  const nobody = page.locator('td', { hasText: 'Unknown sender' }).first();
  await nobody.click({ button: 'right' });
  ok('an empty cell can be filtered on', /empty/i.test(await page.locator('.mnu').innerText()), await page.locator('.mnu').innerText());
  await page.keyboard.press('Escape');

  await page.locator('.gb tr', { hasText: '1042' }).locator('.none').first().dblclick();
  await settle(page);
  ok('an empty choice opens its list', await page.locator('.pkr').isVisible());
  await page.keyboard.press('Escape');
  await writes(page, 'update ticket | where id == 1042 | set status = "solved", topic = null');
  await go(page, 'tables/ticket');
  await page.locator('.pst summary').click();
  await page.locator('#days-back').fill('3');
  await settle(page);
  ok('what you wrote today was not there then', !/Solved/.test(await page.locator('.gb tr', { hasText: '1042' }).first().innerText()), await page.locator('.gb tr', { hasText: '1042' }).first().innerText());
});

for (const width of [1920, 2560])
  screen(`in the middle at ${width}`, async ({ open, ok }) => {
    const page = await open('agents', { width, ...still });
    /** The room on each side of the page. */
    const sides = () =>
      page.locator('.vw').evaluate((e) => {
        const [r, all] = [e, e.closest('.stage')].map((x) => x.getBoundingClientRect());
        return [r.left - all.left, all.right - r.right].map(Math.round);
      });
    for (const route of ['agents', 'approvals', 'branches', 'settings']) {
      await go(page, route);
      const [left, right] = await sides();
      ok(`${route} is off to one side`, left > 90 && Math.abs(left - right) < 2, [left, right]);
      // and what's in it goes as far as the page does
      const room = await page.locator('.vw').evaluate((e) => {
        const { paddingRight } = getComputedStyle(e);
        const ends = [...e.querySelectorAll('*')].map((x) => x.getBoundingClientRect().right);
        return e.getBoundingClientRect().right - parseFloat(paddingRight) - Math.max(...ends);
      });
      ok(`${route} stops halfway`, room < 2, room);
    }
    for (const route of ['tables', 'queries', 'schema', 'agents/triage/limits']) {
      await go(page, route);
      ok(`${route} takes all of it`, (await sides()).join() === '0,0', await sides());
    }
  });

screen('a folded menu after a reload', async ({ open, ok }) => {
  const page = await open('branches', still);
  const width = () => page.locator('.rail').evaluate((e) => e.offsetWidth);
  await page.getByRole('button', { name: 'Fold the menu' }).click();
  for (const name of ['Widen the menu', 'Fold the menu']) {
    const before = await width();
    await page.reload();
    await page.locator('h1:not(.wait h1)', { hasText: 'Branches' }).waitFor();
    ok('it changed', (await width()) === before, [before, await width()]);
    await page.getByRole('button', { name }).click();
  }
});

screen('fields, selects and buttons are equally high', async ({ open, ok }) => {
  const heights = (page) =>
    page.locator('.vw :is(.fl :is(input:not([type=checkbox]), .slt), .btn), .scp').evaluateAll((all) =>
      all.filter((e) => e.checkVisibility()).map((e) => [e.className || e.localName, e.offsetHeight]));
  for (const [options, high] of [[still, 36], [{ ...still, viewport: { width: 390, height: 844 }, hasTouch: true }, 44]]) {
    const page = await open('branches/new', options);
    const all = await heights(page);
    ok(`${high} pixels`, all.length >= 7 && all.every(([, h]) => h === high), all);
  }
  const page = await open('settings', still);
  const icon = await page.locator('.in1 .i').first().evaluate((e) => {
    const field = e.parentElement.querySelector('input');
    return field.getBoundingClientRect().left + parseFloat(getComputedStyle(field).paddingLeft) - e.getBoundingClientRect().right;
  });
  ok('an icon in a field keeps off its words', icon >= 6, icon);
});

screen('one switcher for the tenant and the branch', async ({ open, ok }) => {
  const page = await open('tables', still);
  const box = page.locator('.scp');
  const button = box.locator('summary');
  ok('there is one', (await page.locator('.rail summary').count()) === 1);
  ok('it says both', /Acme[^]*Branch\s+main$/.test(await button.innerText()), await button.innerText());
  // all from the keyboard
  await button.focus();
  await page.keyboard.press('Enter');
  const words = await box.locator('section').allInnerTexts();
  ok('with a list for each', words.length === 2 && /Globex/.test(words[0]) && /yearly-only/.test(words[1]), words);
  await box.getByRole('button', { name: 'new-pricing' }).focus();
  await page.keyboard.press('Enter');
  await settle(page);
  ok('you are in it, and it is closed', /new-pricing$/.test(await button.innerText()) && !(await box.evaluate((e) => e.open)));
  ok('the focus is not lost', await page.evaluate(() => document.activeElement !== document.body));
});

screen('the whole menu in the window of a laptop', async ({ open, ok }) => {
  const page = await open('jobs', { ...still, viewport: { width: 1440, height: 900 } });
  const cut = await page.locator('.rail nav').evaluate((e) => e.scrollHeight - e.clientHeight);
  ok('nothing in it is cut off', cut === 0, cut);
});
