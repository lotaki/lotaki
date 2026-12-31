// A phone: the list and then what you opened, one row of buttons over the grid, and lines as small stacks.
import { active, at, go, settle, still, screens, text } from './help.mjs';

const screen = screens();
const PHONE = { width: 390, height: 700, ...still };

/** The names of what's on screen out of these. */
const seen = (page, ...places) =>
  page.evaluate(
    (places) => places.filter((p) => [...document.querySelectorAll(p)].some((e) => e.checkVisibility())),
    places,
  );
const top = (page) => page.evaluate(() => Math.round(scrollY));

for (const [route, list, item, open, back] of [
  ['queries', '.tls', 'a:has-text("tickets_by_topic")', 'queries/tickets_by_topic', 'Saved queries'],
  ['functions', '.fls', 'a:has-text("clean_subject")', 'functions/clean_subject', 'All functions'],
  ['schema', '.tls', 'a:has-text("Workspaces")', 'schema/workspace', 'Everything in the schema'],
  ['tables', '.tls', 'button:has-text("Webhook calls") >> nth=0', 'tables/webhook_call', 'Every table'],
  ['runs', '.bx', 'button:has-text("Ticket 1039")', 'runs/r-31', 'Every run'],
  ['approvals', '.bx', 'button >> nth=1', 'approvals/', 'Everything that waits'],
  ['branches', '.bx', 'button:has-text("try-shorter-replies")', 'branches/try-shorter-replies', 'Every branch'],
  ['jobs', '.bx', 'button:has-text("clear_drafts")', 'jobs/jobs/clear_drafts', 'Every job'],
  ['signing-in/accounts', '.bx', 'button:has-text("Priya")', 'signing-in/accounts/priya', 'Every account'],
])
  screen(`the list of ${route}, and then what you opened`, async ({ open: visit, ok }) => {
    const page = await visit(route, PHONE);
    const link = page.getByRole('link', { name: back, exact: true });
    const both = [list, '.bk'];
    ok('only the list', (await seen(page, ...both)).join() === list, await seen(page, ...both));
    const marked = await page.locator(`${list} :is([aria-current], [aria-pressed="true"])`).count();
    ok('and nothing in it is open', !marked, marked);
    const one = page.locator(list).locator(item);
    await one.scrollIntoViewIfNeeded();
    await settle(page, 60);
    const from = await top(page);
    await one.click();
    await link.waitFor();
    ok('goes there', (await at(page)).startsWith(open), await at(page));
    ok('only what you opened', (await seen(page, ...both)).join() === '.bk', await seen(page, ...both));
    ok('from the top', (await top(page)) === 0, await top(page));
    ok('the way back has the focus', (await active(page)) === back, await active(page));
    await link.click();
    await page.locator(list).waitFor();
    ok('the list again', (await seen(page, ...both)).join() === list, await seen(page, ...both));
    ok('where you were in it', Math.abs((await top(page)) - from) < 2, [from, await top(page)]);
    ok('on what you opened', await one.evaluate((e) => e === document.activeElement), await active(page));
  });

screen('what you typed in the list is still there', async ({ open, ok }) => {
  const page = await open('schema', PHONE);
  await page.locator('#schema-filter').fill('inv');
  await page.locator('.tls a', { hasText: 'Invoices' }).click();
  await page.getByRole('link', { name: 'Everything in the schema' }).click();
  ok('it is', (await page.locator('#schema-filter').inputValue()) === 'inv');
  await page.locator('.tls a', { hasText: 'The map' }).click();
  ok('the map is a place too', at(page) === 'schema/view/map' && (await page.locator('.smp .smc').count()) === 30, at(page));
});

screen('one row more or less room', async ({ open, ok }) => {
  const page = await open('queries', still);
  const both = ['.tls', '.qry', '.bk'];
  ok('both next to each other', (await seen(page, ...both)).join() === '.tls,.qry', await seen(page, ...both));
  await page.setViewportSize({ width: 390, height: 800 });
  await settle(page, 60);
  ok('what was open', (await seen(page, ...both)).join() === '.qry,.bk', await seen(page, ...both));
  await go(page, 'queries');
  ok('the list, because you opened nothing', (await seen(page, ...both)).join() === '.tls', await seen(page, ...both));
  await go(page, 'queries/paid_twice');
  await page.setViewportSize({ width: 916, height: 800 });
  await settle(page, 60);
  ok('both again', (await seen(page, ...both)).join() === '.tls,.qry', await seen(page, ...both));
});

screen('an answer on a phone', async ({ open, ok }) => {
  const page = await open('runs', PHONE);
  await page.locator('.bx button', { hasText: 'May have happened' }).click();
  await page.getByRole('button', { name: 'It was sent' }).click();
  await page.locator('.said', { hasText: 'Marked' }).waitFor();
  ok('the focus is on the way back', (await active(page)) === 'Every run', await active(page));
  await go(page, 'approvals');
  await page.locator('.bx button').first().click();
  await page.getByRole('button', { name: 'Send back' }).click();
  await page.locator('.bx').waitFor();
  ok('the list is one shorter', (await page.locator('.bx button').count()) === 2);
});

for (const [route, button] of [['keys', 'Revoke billing']])
  screen(`a line of ${route} is a small stack`, async ({ open, ok }) => {
    const page = await open(route, { ...PHONE, width: 360 });
    const box = await page.getByRole('button', { name: button }).boundingBox();
    ok('its button is there without scrolling', box.x > 0 && box.x + box.width <= 360, box);
    const hidden = await page.locator('.scx > div').evaluate((e) => e.scrollWidth - e.clientWidth);
    ok('nothing is cut off', hidden <= 0, hidden);
    ok("it's still a table", (await page.getByRole('row').count()) > 2 && (await page.getByRole('columnheader').count()) === 5);
    const said = await page
      .locator('tbody tr >> nth=0 >> td >> nth=1')
      .evaluate((e) => [getComputedStyle(e, '::before').content, e.dataset.head]);
    ok('a value says what it is', said[1] && said[0].includes(said[1]), said);
  });

for (const width of [360, 390, 600])
  screen(`the buttons of a table at ${width}`, async ({ open, ok }) => {
    const page = await open('tables/webhook_call', { ...PHONE, width });
    const middles = (where) =>
      page.locator(where).evaluateAll((all) =>
        all
          .filter((e) => e.checkVisibility())
          .map((e) => e.getBoundingClientRect())
          .map((r) => Math.round(r.top + r.height / 2)),
      );
    const over = await middles('.gt > *');
    ok('one row over the grid', over.length === 3 && Math.max(...over) - Math.min(...over) < 3, over);
    const under = await middles('.gf > *');
    ok('and one under it', under.length === 4 && Math.max(...under) - Math.min(...under) < 3, under);
    const field = page.locator('#row-filter');
    await field.click();
    const wide = await field.evaluate((e) => e.getBoundingClientRect().width);
    ok('the field takes the room that is left', wide > width - 160, wide);
    await field.fill('ticket.solved');
    await page.locator('.hd2').click();
    ok('it still counts after that', / of /.test(await text(page, '.gf [role="status"]')));
    for (const pop of ['.kdp', '.ftp', '.pst', '.gf .cl >> nth=1']) {
      await page.locator(pop).locator('summary').click();
      const [a, b] = await page.locator(pop).locator('> .sbx').evaluate((e) => {
        const r = e.getBoundingClientRect();
        return [r.left, r.right].map(Math.round);
      });
      ok(`${pop} opens inside the window`, a >= 0 && b <= width, [a, b]);
      await page.keyboard.press('Escape');
    }
  });

for (const [width, height] of [[390, 700], [1280, 700], [1440, 900]])
  screen(`what asks once more is on the screen at ${width}`, async ({ open, ok }) => {
    const page = await open('jobs', { ...still, width, height });
    for (const route of ['jobs/planned/p-32', 'branches/yearly-only', 'signing-in/connections/google', 'people/role/auditor']) {
      await go(page, route);
      const button = page.locator('.dtl .ft .cl summary');
      await button.click();
      await settle(page, 60);
      // a corner that something lies on top of can't be read
      const hidden = await page.locator('.dtl .ft .cl > .sbx').evaluate((e) => {
        const { left, right, top, bottom } = e.getBoundingClientRect();
        const corners = [[left + 9, top + 9], [right - 9, top + 9], [left + 9, bottom - 9], [right - 9, bottom - 9]];
        return corners.filter(([x, y]) => !e.contains(document.elementFromPoint(x, y))).map((c) => c.map(Math.round));
      });
      ok(`${route} shows all of it`, !hidden.length, hidden);
      await page.keyboard.press('Escape');
    }
  });
