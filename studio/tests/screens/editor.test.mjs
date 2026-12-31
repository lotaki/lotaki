// What Queries, Schema and Tables share: tabs, the list with its line, the whole window, and lines that meet.
import { active, at, focused, go, lineProblems, screens, settle, still, text } from './help.mjs';

const screen = screens();

const names = (page) => page.getByRole('tab').allInnerTexts();
const line = (page, name) => page.getByRole('separator', { name });
const size = async (page, name) => Number(await line(page, name).getAttribute('aria-valuenow'));
const listWidth = (page) =>
  page.evaluate(() => Math.round(document.querySelector('.edb > .tls').getBoundingClientRect().width));
const drag = async (page, from, by, { steps = 6 } = {}) => {
  const box = await from.boundingBox();
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + by[0], y + by[1], { steps });
  return () => page.mouse.up();
};

screen('a tab for everything you opened', async ({ open, ok }) => {
  const page = await open('queries', still);
  ok('the first one is open', (await names(page)).join() === 'open_tickets' && at(page) === 'queries/open_tickets', at(page));
  const list = page.locator('.tll');
  await list.getByRole('link', { name: /paid_twice/ }).click();
  await list.getByRole('link', { name: /search_manuals/ }).click();
  await list.getByRole('link', { name: /paid_twice/ }).click();
  ok('one each', (await names(page)).join() === 'open_tickets,paid_twice,search_manuals', await names(page));
  await page.getByRole('tab', { name: 'open_tickets' }).click();
  ok('a click goes there', at(page) === 'queries/open_tickets', at(page));
  await page.keyboard.press('ArrowLeft');
  ok('the arrows go round', at(page) === 'queries/search_manuals' && (await active(page)) === 'search_manuals', at(page));
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  ok('and back', at(page) === 'queries/paid_twice' && (await active(page)) === 'paid_twice', at(page));
  await page.keyboard.press('a');
  ok('another key does nothing', at(page) === 'queries/paid_twice');
  await page.reload();
  await page.getByRole('tab').first().waitFor();
  ok('still there after a reload', (await names(page)).join() === 'open_tickets,paid_twice,search_manuals', await names(page));
  await go(page, 'runs');
  await page.locator('.rail').getByRole('link', { name: /^Queries/ }).click();
  await page.getByRole('tab').first().waitFor();
  await settle(page, 60);
  ok('the page opens where you were', at(page) === 'queries/paid_twice', at(page));
  await page.getByRole('tab', { name: 'paid_twice' }).focus();
  await page.keyboard.press('Delete');
  ok('Delete closes it, and the one to its left opens', at(page) === 'queries/open_tickets' && (await names(page)).length === 2, at(page));
  await page.getByRole('tab', { name: 'search_manuals' }).click({ button: 'middle' });
  ok('so does the middle button', (await names(page)).join() === 'open_tickets' && at(page) === 'queries/open_tickets', await names(page));
  await page.getByRole('tab').click({ button: 'right' });
  ok('and no other one', (await names(page)).length === 1);
  await page.getByRole('link', { name: 'New query' }).click();
  ok('a new one has a tab too', (await names(page)).some((n) => /New query/.test(n)), await names(page));
  await go(page, 'runs');
  await page.reload();
  await page.locator('.rail').getByRole('link', { name: /^Queries/ }).click();
  await page.getByRole('tab').first().waitFor();
  await settle(page, 60);
  ok('until you reload', (await names(page)).join() === 'open_tickets', await names(page));
  await page.getByRole('button', { name: 'Close open_tickets' }).click();
  ok('nothing open', !(await page.getByRole('tab').count()) && /Open one from the list/.test(await text(page, '.edm')), await text(page, '.edm'));
  await go(page, 'queries/nope');
  ok('one that is not there', /no query called nope/.test(await text(page, '.edm')) && !(await page.getByRole('tab').count()));
});

screen('a name for a new one, next to the others', async ({ open, ok }) => {
  const page = await open('queries', still);
  await go(page, 'queries/paid_twice');
  await page.getByRole('link', { name: 'New query' }).click();
  await page.getByLabel('The query').fill('source discount');
  await page.locator('#query-name').fill('cheaper');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await settle(page);
  ok('its tab stays where it is', (await names(page)).join() === 'open_tickets,paid_twice,cheaper' && at(page) === 'queries/cheaper', await names(page));
  await page.getByRole('tab', { name: 'cheaper' }).focus();
  await page.keyboard.press('Delete');
  ok('and Delete closes it', (await names(page)).join() === 'open_tickets,paid_twice' && at(page) === 'queries/paid_twice', await names(page));
});

screen('more tabs than fit', async ({ open, ok }) => {
  const page = await open('tables', { ...still, width: 1000 });
  for (const id of ['customer', 'invoice', 'contact', 'login', 'note', 'plan', 'label']) await go(page, `tables/${id}`);
  const tabs = page.locator('.tbl > div');
  const left = () => tabs.evaluate((e) => Math.round(e.scrollLeft));
  const from = await left();
  ok('the open one is in sight', from > 0, from);
  await tabs.hover();
  await page.mouse.wheel(0, -120);
  await settle(page, 60);
  ok('a wheel moves them', (await left()) < from, [from, await left()]);
});

screen('a tab you can not close', async ({ open, ok }) => {
  const page = await open('schema/ticket', still);
  ok('the map comes first', (await names(page)).join() === 'The map,Tickets', await names(page));
  await page.getByRole('tab', { name: 'The map' }).click();
  await page.keyboard.press('Delete');
  await page.getByRole('tab', { name: 'The map' }).click({ button: 'middle' });
  ok('it stays', (await names(page)).join() === 'The map,Tickets' && !(await page.getByRole('button', { name: 'Close The map' }).count()));
  await go(page, 'schema/ticket');
  await page.getByRole('button', { name: 'Close Tickets' }).click();
  ok('and opens when nothing else is', at(page) === 'schema/view/map', at(page));
});

screen('the line next to the list', async ({ open, ok }) => {
  const page = await open('queries', still);
  const edge = line(page, 'Width of the list');
  const now = () => size(page, 'Width of the list');
  await edge.focus();
  for (const [key, to] of [
    ['ArrowRight', 256],
    ['Shift+ArrowRight', 320],
    ['ArrowLeft', 304],
    ['End', 460],
    ['ArrowRight', 460],
    ['Home', 170],
    ['ArrowLeft', 170],
  ]) {
    await page.keyboard.press(key);
    ok(`${key} makes it ${to}`, (await now()) === to && (await listWidth(page)) === to, [await now(), await listWidth(page)]);
  }
  await page.keyboard.press('a');
  ok('another key does nothing', (await now()) === 170);
  await page.keyboard.press('Enter');
  ok('Enter folds it', (await now()) === 0 && (await listWidth(page)) === 0);
  await page.keyboard.press('ArrowRight');
  ok('and the arrows bring it back as it was', (await now()) === 170 && (await listWidth(page)) === 170);
  await edge.dblclick();
  ok('a double click puts it back', (await now()) === 240, await now());
  let drop = await drag(page, edge, [60, 0]);
  ok('you can pull it', (await now()) === 300 && /300 px/.test(await edge.innerText()), await edge.innerText());
  await drop();
  ok('and let go', !(await edge.innerText()));
  await page.mouse.move(900, 400);
  ok('it stays where you left it', (await now()) === 300);
  drop = await drag(page, edge, [2, 0]);
  await drop();
  ok('a click is not a pull', (await now()) === 300);
  await edge.click({ button: 'right' });
  await page.mouse.move(700, 300);
  ok('nor is another button', (await now()) === 300);
  await page.keyboard.press('Escape');
  drop = await drag(page, edge, [-260, 0]);
  ok('all the way folds it', /Folded/.test(await edge.innerText()), await edge.innerText());
  await drop();
  ok('folded', (await listWidth(page)) === 0);
  await page.reload();
  await page.getByRole('tab').first().waitFor();
  ok('also after a reload', (await listWidth(page)) === 0);
  const box = await edge.boundingBox();
  await page.mouse.click(box.x + 6, box.y + box.height / 2);
  ok('a click opens it, as wide as it was', (await listWidth(page)) === 300, await listWidth(page));
  await page.keyboard.press('Control+b');
  ok('Ctrl B folds it', (await listWidth(page)) === 0);
  await go(page, 'schema');
  ok('in every editor', (await listWidth(page)) === 0);
  await page.locator('.edc .tlb').click();
  ok('and the button opens it', (await listWidth(page)) === 300);
  await page.setViewportSize({ width: 781, height: 800 });
  await settle(page, 60);
  await edge.focus();
  await page.keyboard.press('End');
  ok('what is open keeps some room', (await page.evaluate(() => document.querySelector('.edm').clientWidth)) >= 320);
});

screen('folding the list keeps your place on the keyboard', async ({ open, ok }) => {
  const page = await open('queries', still);
  const link = page.locator('.edb > .tls a').nth(1);
  await link.focus();
  await page.keyboard.press('Control+b');
  ok('it goes to the button of the list', (await listWidth(page)) === 0 && (await focused(page, '.tlb')));
  await page.keyboard.press('Enter');
  ok('which opens it again', (await listWidth(page)) === 240 && (await focused(page, '.tlb')));
  const tab = page.getByRole('tab', { selected: true });
  await tab.focus();
  await page.keyboard.press('Control+b');
  ok('from somewhere else it stays', (await listWidth(page)) === 0 && (await tab.evaluate((e) => e === document.activeElement)));
  await page.setViewportSize({ width: 390, height: 844 });
  await go(page, 'queries');
  ok('a small window has the whole list', await link.isVisible());
  await link.focus();
  await page.keyboard.press('Control+b');
  ok('and nothing to fold', (await link.isVisible()) && (await focused(page, '.tls')));
  await page.setViewportSize({ width: 1440, height: 900 });
  await settle(page, 60);
  ok('a big one still has it folded', (await listWidth(page)) === 0);
});

screen('a folded list you open by hand', async ({ open, ok }) => {
  const page = await open('queries', still);
  const edge = line(page, 'Width of the list');
  const fold = async () => {
    await edge.focus();
    await page.keyboard.press('Enter');
    ok('folded', (await listWidth(page)) === 0);
  };
  await fold();
  // the menu has its own line to take hold of, right before this one
  const { x, y, height } = await edge.boundingBox();
  const grip = [x + 6, y + height / 2];
  await page.mouse.click(...grip);
  ok('a click opens it', (await listWidth(page)) === 240, await listWidth(page));
  await fold();
  await page.mouse.move(...grip);
  await page.mouse.down();
  await page.mouse.move(grip[0] + 280, grip[1], { steps: 6 });
  ok('or you pull it open, as far as you like', Math.abs((await listWidth(page)) - 280) < 2, await listWidth(page));
  await page.mouse.up();
  ok('and it stays', Math.abs((await listWidth(page)) - 280) < 2, await listWidth(page));
});

screen('the other lines you can move', async ({ open, ok }) => {
  const page = await open('queries/open_tickets', still);
  const high = 'Height of the text';
  await line(page, high).focus();
  await page.keyboard.press('ArrowDown');
  ok('the text is higher', (await size(page, high)) === 252, await size(page, high));
  await page.keyboard.press('Enter');
  ok('it does not fold', (await size(page, high)) === 252);
  let drop = await drag(page, line(page, high), [0, -40]);
  ok('or lower', (await size(page, high)) === 212 && /212 px/.test(await line(page, high).innerText()), await size(page, high));
  await drop();
  await go(page, 'tables/ticket/1042');
  const wide = 'Width of the row';
  await line(page, wide).focus();
  await page.keyboard.press('ArrowLeft');
  ok('the row gets wider to the left', (await size(page, wide)) === 456, await size(page, wide));
  drop = await drag(page, line(page, wide), [56, 0]);
  await drop();
  ok('and smaller', (await size(page, wide)) === 400, await size(page, wide));
  ok('it is that wide', Math.round((await page.locator('.rv').boundingBox()).width) === 400);
  await page.setViewportSize({ width: 1000, height: 800 });
  await settle(page, 60);
  ok('nothing to move when there is room for one', !(await line(page, wide).isVisible()));
});

screen('you can pull while something is selected', async ({ open, ok }) => {
  const left = (of) => (page) => page.locator(of).first().boundingBox().then((b) => Math.round(b.x));
  const top = (page) => page.locator('.dv.ac').boundingBox().then((b) => Math.round(b.y));
  const th = '.gb thead th[data-column="subject"]';
  const menu = async (page) => (await page.locator('.rail').boundingBox()).width;
  for (const [route, what, ...pulls] of [
    ['queries/open_tickets', '.edb > .dv', [[60, 0], left('.edb > .dv')]],
    ['queries/open_tickets', '.dv.ac', [[0, 60], top]],
    ['tables/ticket/1042', '.rv', [[60, 0], left('.rv')]],
    ['schema/view/map', '.smc', [[60, 0], left('.sml')]],
    ['tables/ticket', `${th} .rz`, [[60, 0], async (page) => (await page.locator(th).boundingBox()).width]],
    // folded, and open again
    ['tables/ticket', '.grip', [[-120, 0], menu, -207], [[120, 0], menu, 207]],
  ]) {
    const page = await open(route, still);
    const hold = what === '.rv' ? line(page, 'Width of the row') : page.locator(what).first();
    for (const [by, now, moved = 60] of pulls) {
      const from = await now(page);
      await page.keyboard.press('ControlOrMeta+a');
      const { x, y, width, height } = await hold.boundingBox();
      const spot = [x + width / 2, y + Math.min(height / 2, 300)];
      await page.mouse.move(...spot);
      await page.mouse.down();
      // a Mac takes a short hold for the start of dragging what's selected
      await page.waitForTimeout(300);
      await page.mouse.move(spot[0] + by[0], spot[1] + by[1], { steps: 6 });
      await page.mouse.up();
      ok(`${what} goes along all the way, by ${moved}`, Math.abs((await now(page)) - from - moved) < 2, [from, await now(page)]);
    }
  }
});

screen('the whole window', async ({ open, ok }) => {
  for (const [route, what] of [['queries', '.qry'], ['schema', '.smw'], ['tables', '.grd']]) {
    const page = await open(route, still);
    const rail = page.locator('.rail');
    await page.getByRole('button', { name: 'Only show what you opened' }).click();
    ok(`${route} without the menu and the list`, !(await rail.isVisible()) && (await listWidth(page)) === 0);
    const box = await page.locator(what).boundingBox();
    ok('from edge to edge', box.x === 0 && box.width === 1440, box);
    ok('still on the button', (await active(page)) === 'Bring the rest back');
    await page.keyboard.press('Control+b');
    ok('the list, when you ask for it', (await listWidth(page)) === 240, await listWidth(page));
    const wrong = await lineProblems(page);
    ok('every line meets', !wrong.length, wrong);
    await page.keyboard.press('Control+b');
    await page.getByRole('button', { name: 'Bring the rest back' }).click();
    ok('and all of it again', (await rail.isVisible()) && (await listWidth(page)) === 240);
  }
  const page = await open('tables', still);
  await page.getByRole('button', { name: 'Only show what you opened' }).click();
  await page.setViewportSize({ width: 390, height: 800 });
  await settle(page, 60);
  await page.getByRole('button', { name: 'Bring the rest back' }).click();
  ok('also when the window got small', (await page.locator('.rail').isVisible()) && !(await page.locator('.xp').count()));
});

screen('the keys you can use', async ({ open, ok }) => {
  const page = await open('queries', still);
  await page.locator('.kyp summary').click();
  const keys = await text(page, '.kys');
  ok('all of them', /Ctrl Enter[^]*Run it[^]*Ctrl B[^]*Fold the list/.test(keys), keys);
  await page.keyboard.press('Escape');
  await page.locator('#query-filter').focus();
  await page.keyboard.press('Control+x');
  ok('another one is not ours', await focused(page, '#query-filter'));
  await go(page, 'tables');
  await page.locator('.kyp summary').click();
  ok('of this page', /F2[^]*change it/.test(await text(page, '.kys')), await text(page, '.kys'));
});

const PLACES = {
  queries: ['queries/open_tickets', 'queries/close_waiting', 'queries/new'],
  functions: ['functions/clean_subject', 'functions/days_waiting', 'functions/new', 'functions/dt_add'],
  schema: ['schema/view/map', 'schema/ticket', 'schema/agent/triage'],
  tables: ['tables/ticket', 'tables/ticket/1042', 'tables/plan'],
};
for (const [name, places] of Object.entries(PLACES))
  screen(`every line of ${name} meets`, async ({ open, ok }) => {
    for (const width of [390, 850, 1440, 2560]) {
      const page = await open(places[0], { ...still, width });
      const look = async (what) => {
        await settle(page, 60);
        const wrong = await lineProblems(page);
        ok(`${what} at ${width}`, !wrong.length, wrong.slice(0, 6));
      };
      for (const place of places) {
        await go(page, place);
        await look(place);
      }
      for (const i of [1, 2, 3]) {
        const view = page.locator('.pnh .vws button').nth(i);
        if (!(await view.count())) break;
        await view.click();
        await look(`view ${i}`);
      }
      if (width < 700) continue;
      await page.keyboard.press('Control+b');
      await look('folded');
    }
    const page = await open(places[0], { ...still, scope: 'Acme@new-pricing' });
    const wrong = await lineProblems(page);
    ok('in a branch', !wrong.length, wrong);
  });

screen('a line that is off is found', async ({ open, ok }) => {
  const page = await open('tables/ticket/1042', still);
  const off = async (css) => {
    const style = await page.addStyleTag({ content: css });
    const wrong = await lineProblems(page);
    await style.evaluate((e) => e.remove());
    return wrong.length;
  };
  ok('nothing is off', !(await off('/* nothing */')));
  for (const css of [
    '.rvh { height: 50px !important }',
    '.gt { height: 48.5px !important }',
    '.gb { border-top: 1px solid #fff }',
    '.dv { margin-top: 3px }',
  ])
    ok(css, (await off(css)) > 0);
  // with the list there, the tab over it ends where the list does
  await go(page, 'tables');
  ok('nor is it with the list', !(await off('/* nothing */')));
  ok('a tab that is too wide', (await off('.edc { width: calc(100% - 4px) !important }')) > 0);
});
