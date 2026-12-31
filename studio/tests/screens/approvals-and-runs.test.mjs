// Approvals, Runs, Jobs and Backups.
import { focused, go, group, still, text, screens } from './help.mjs';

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

screen('approvals and runs', async ({ open, ok }) => {
  const page = await open('approvals');
  for (let i = 3; i; i--) {
    ok(`${i} waiting`, (await text(page, '.rn nav em')).startsWith(String(i)));
    ok('nothing opens by itself', /Nothing is open/.test(await text(page, '.nth')));
    await group(page, 'Waiting').getByRole('button').first().click();
    await page.getByRole('button', { name: 'Approve' }).click();
  }
  ok(
    'none left',
    /Nothing is waiting/.test(await text(page, '.hd1')) &&
      !(await page.locator('.rn nav').getByRole('link', { name: 'Approvals' }).locator('em').count()),
  );
  ok('focus is kept', await focused(page, 'main'));
  ok(
    'it is announced',
    /Approved: Change a memory/.test(await page.locator('.said').innerText()),
  );

  await go(page, 'runs');
  const runs = group(page, 'Runs').getByRole('button');
  await runs.nth(4).click();
  ok('nobody knows if it was sent', /Nobody can tell/.test(await text(page, '.stage')));
  await page.getByRole('button', { name: 'It was sent' }).click();
  ok('you decide', /Was sent/.test(await runs.nth(4).innerText()));
  ok('focus goes to the run', await runs.nth(4).evaluate((e) => e === document.activeElement));
  await runs.nth(2).click();
  await page.getByRole('button', { name: 'Undo this run' }).click();
  ok('a run is undone', /reversed/.test(await text(page, '.stage')));
  await go(page, 'agents');
  await go(page, 'runs');
  ok('it is still undone later', /Undone/.test(await runs.nth(2).innerText()));
});

screen('the smaller screens', async ({ open, ok }) => {
  const page = await open('keys');
  await page.getByRole('button', { name: 'Revoke billing' }).click();
  ok(
    'a key is revoked',
    /Revoked/.test(await page.locator('tr', { hasText: 'billing' }).innerText()),
  );
  await page.getByRole('button', { name: 'Undo billing' }).click();
  ok('and back', !/Revoked/.test(await text(page, 'table')));
  await go(page, 'backups');
  await page.locator('#backup-moment').focus();
  await page.keyboard.press('Home');
  await page.getByRole('button', { name: 'Restore a copy of Acme' }).click();
  ok('a copy as of then', /Monday 09:00 would open/.test(await text(page, '.nt')));
});

screen('everything approved', async ({ open, ok }) => {
  const page = await open('approvals', still);
  // the last one first, so the list gets shorter than the place you were at
  for (let left = 3; left; left--) {
    await group(page, 'Waiting').getByRole('button').last().click();
    await page.getByRole('button', { name: 'Approve' }).click();
  }
  await go(page, 'agents');
  ok('no agent waits', !/Waiting for you/.test(await text(page, '.gal')));
  ok('and it says so', /Refunded 3 double payments/.test(await text(page, '.gal')));
  await go(page, 'runs/r-3107');
  const color = await page
    .locator('.stage .tr li')
    .last()
    .evaluate((e) => e.style.getPropertyValue('--c'));
  ok("an approved run isn't marked", color === '#3f9ea5', color);
  ok('and no run', !/Waiting for you/.test(await text(page, '.stage')), await text(page, '.stage'));
  await go(page, 'tables');
  ok('the ticket changed', /Waiting/.test(await gridRow(page, '1042').innerText()));
  await go(page, 'queries/paid_twice');
  ok('three invoices fewer', /^1 row$/.test(await text(page, '.pnh [role=status]')));
  await go(page, 'branches');
  ok('its branch is gone', !/december-refunds/.test(await text(page, '.spt .bx')));
  await page.getByRole('button', { name: /^Gone/ }).click();
  await page.locator('.spt .bx button', { hasText: 'december-refunds' }).click();
  ok('and says where it went', /Merged into main/.test(await text(page, '.dtl')));
  await go(page, 'agents/triage/memory');
  const facts = await text(page, '.facts');
  ok('the fact is replaced', /June/.test(facts) && /March\s*Replaced/.test(facts), facts);
});

screen('sent back', async ({ open, ok }) => {
  const page = await open('approvals', still);
  for (let i = 0; i < 3; i++) {
    await group(page, 'Waiting').getByRole('button').first().click();
    await page.getByRole('button', { name: 'Send back' }).click();
  }
  await go(page, 'tables');
  await group(page, 'Tables').getByRole('button', { name: /^Invoices/ }).click();
  await tick(page, 'Status', 'Paid twice');
  ok('changes nothing', (await gridRows(page)) === 4);
  await go(page, 'runs');
  await go(page, 'agents');
  ok('and the agent', /You sent its 3 refunds back/.test(await text(page, '.gal')));
  await go(page, 'runs');
  ok('the runs know', (await text(page, '.stage')).match(/Sent back/g).length === 2);
});

screen('undoing a run', async ({ open, ok }) => {
  const page = await open('tables/ticket/1039', still);
  await page.getByRole('button', { name: /change Draft/ }).click();
  await page.locator('.rv .ed').fill('Mine');
  await page.keyboard.press('Enter');
  await go(page, 'runs/r-3104');
  await page.getByRole('button', { name: 'Undo this run' }).click();
  await go(page, 'tables/ticket/1039');
  const fields = await text(page, '.rvf');
  ok('what it wrote is gone', /Topic\s+Empty/.test(fields), fields);
  ok('what a person wrote since is still there', /Mine/.test(fields), fields);
  ok(
    'and the log says why',
    /undoing r-3104/.test(await page.locator('.rvl', { hasText: 'How it got there' }).innerText()),
  );
});

/** Where a part of the screen is. */
const place = (one) => one.evaluate((e) => e.getBoundingClientRect().toJSON());

screen('what you opened stands on the right, as high as there is room', async ({ open, ok }) => {
  const page = await open('runs', { ...still, viewport: { width: 1280, height: 600 } });
  ok('nothing is open at first', /No run is open/.test(await text(page, '.nth')) && !(await page.locator('.dtl').count()));
  const empty = await place(page.locator('.nth'));
  await group(page, 'Runs').getByRole('button').nth(1).click();
  const panel = page.locator('.dtl');
  const box = await place(panel);
  ok('it takes the place of the empty one', box.top === empty.top && box.height === empty.height && box.right === empty.right, [box, empty]);
  ok('down to the end of the window', box.bottom === 580, box.bottom);
  const inside = panel.locator('> .sbx > div');
  ok('what is in it scrolls', await inside.evaluate((e) => e.scrollHeight > e.clientHeight && getComputedStyle(e).overflowY === 'auto'));
  await inside.evaluate((e) => (e.scrollTop = e.scrollHeight));
  ok('its heading and its end stay', (await panel.locator('h2').isVisible()) && (await place(panel.locator('.ft'))).bottom <= box.bottom);
  ok('the page itself is no taller than the window', (await place(page.locator('.vw'))).bottom === 600);
  await group(page, 'Runs').getByRole('button').nth(2).click();
  ok('another one starts at its top', (await inside.evaluate((e) => e.scrollTop)) === 0);
  await page.getByRole('button', { name: 'Close Ticket 1039' }).click();
  ok('the cross closes it', /No run is open/.test(await text(page, '.nth')));
  ok('and the focus is on the one you had open', await group(page, 'Runs').getByRole('button').nth(2).evaluate((e) => e === document.activeElement));
  await go(page, 'runs/r-1');
  ok('one that is not there', /There's no run called r-1/.test(await text(page, '.nth')));
});

screen('a long list scrolls by itself too', async ({ open, ok }) => {
  const page = await open('runs/r-3098', { ...still, viewport: { width: 1280, height: 420 } });
  await page.addStyleTag({ content: '.studio .spt > .bx button { min-height: 200px }' });
  const list = page.locator('.spt > .bx > div');
  ok('it is longer than its box', await list.evaluate((e) => e.scrollHeight > e.clientHeight));
  const [box, one] = [await place(list), await place(list.locator('[aria-pressed="true"]'))];
  ok('and what is open is in view', one.bottom > box.top && one.top < box.bottom, [box, one]);
});

screen('from a run or a branch to what it waits for', async ({ open, ok }) => {
  const page = await open('runs/r-3107', still);
  const name = () => text(page, '.dtl h2');
  await page.getByRole('link', { name: 'Look at it' }).click();
  ok('the same one', /Send a reply/.test(await name()), await name());
  await go(page, 'branches/december-refunds');
  await page.getByRole('link', { name: 'Look at it' }).click();
  ok('and the one of a branch', /Refund three/.test(await name()), await name());
  await page.getByRole('button', { name: 'Send back' }).click();
  await go(page, 'approvals/r-3106');
  ok('once it has an answer, it says so', /doesn't wait any more/.test(await text(page, '.nth')));
});
