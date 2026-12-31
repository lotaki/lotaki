// What you see when there's nothing yet, when the server says no, and when it doesn't answer.
import { active, at, failNext, go, group, said, screens, settle, still, text } from './help.mjs';

const screen = screens();
const main = (page) => text(page, 'main');
const DEAD = /That didn't work\. The line went dead\./;

screen('a tenant with nothing in it', async ({ open, ok }) => {
  const page = await open('branches', { ...still, scope: 'Initech' });
  ok('no branches', /A branch is a copy of your tables, and Initech has none/.test(await main(page)));
  for (const [route, words] of [
    ['schema', /described, and Initech has none/],
    ['jobs', /No code runs on a change here yet/],
    ['backups', /There's no backup yet/],
    ['runs', /No agent has done anything in Initech yet/],
    ['tables', /Nothing in Initech yet/],
  ]) {
    await go(page, route);
    ok(route, words.test(await main(page)), await main(page));
  }
  await go(page, 'queries/new');
  ok('a query starts empty', (await page.getByLabel('The query').inputValue()).startsWith('source \n'));
  await page.locator('.scp summary').click();
  ok('and nothing to branch from', /Initech has nothing to branch from yet/.test(await page.locator('.brs').innerText()));
  const globex = await open('schema', { ...still, scope: 'Globex' });
  ok('tables without agents', /1 table in Globex\./.test(await main(globex)), await main(globex));
});

screen('an address to something that is not there', async ({ open, ok }) => {
  const page = await open('schema/nothing', still);
  ok('in the schema', /There's nothing called nothing in the schema/.test(await main(page)));
  await go(page, 'branches/new-pricing');
  await page.getByRole('button', { name: 'Work in it' }).click();
  await page.evaluate(() => window.next.router.push('/tables/#Acme@nope'));
  await settle(page, 300);
  ok('a branch nobody made', /There's no branch called nope in Acme/.test(await main(page)), await main(page));
  ok('has no bar', !(await group(page, "The branch you're in").count()));
});

screen('a branch that goes while you look', async ({ open, ok }) => {
  const page = await open('branches/try-shorter-replies', still);
  await page.getByRole('button', { name: 'Throw away try-shorter-replies' }).click();
  await page.evaluate(() => window.next.router.push('/tables/#Acme@try-shorter-replies'));
  await settle(page, 300);
  ok('the bar says so', /thrown away, so there's nothing in it any more/.test(await group(page, "The branch you're in").innerText()));
  ok('and so do the tables', /try-shorter-replies isn't there any more\. It was thrown away/.test(await main(page)), await main(page));
});

screen('jobs, backups and the commands', async ({ open, ok }) => {
  const page = await open('jobs', still);
  await page.getByRole('button', { name: 'Pause sync_crm' }).click();
  const row = page.locator('tr', { hasText: 'sync_crm' });
  ok('a job pauses', /Paused/.test(await row.innerText()) && /sync_crm is paused\. It keeps its place/.test(await said(page)));
  await page.getByRole('button', { name: 'Carry on sync_crm' }).click();
  ok('and carries on', /Running/.test(await row.innerText()) && /carries on from where it was/.test(await said(page)));
  await go(page, 'backups');
  await page.getByRole('button', { name: 'Restore a copy of everything' }).click();
  ok('a copy of everything', /A copy as of Today 14:05/.test(await main(page)), await main(page));
  const command = async (words) => {
    await page.keyboard.press('Control+k');
    await page.keyboard.type(words);
    await page.keyboard.press('Enter');
    await settle(page, 200);
  };
  await command('New agent');
  ok('a new agent from anywhere', at(page) === 'agents/new', at(page));
  await command('Turn a page');
  ok('and the settings', at(page) === 'settings/plugins', at(page));
});

screen('an agent and a server that says no', async ({ open, ok }) => {
  const page = await open('agents/new', still);
  await page.locator('.g4 button').first().click();
  await settle(page, 300);
  await go(page, `agents/${at(page).split('/')[1]}/changes`);
  const box = page.locator('.prtv').getByLabel("Write ticket.topic after a stranger's text");
  ok('only the schema can loosen it', await box.isDisabled());
  const before = await box.isChecked();
  // the screen won't let you, so this goes around it
  await box.evaluate((e) => {
    e.disabled = false;
    e.click();
  });
  await settle(page);
  ok('the server says why', /Only the schema you wrote can loosen that/.test(await said(page)), await said(page));
  ok('and it goes back', (await box.isChecked()) === before);

  await go(page, 'agents/triage/memory');
  const facts = page.locator('.fgt');
  const many = await facts.count();
  await failNext(page, 'find', 'uid');
  await facts.first().click();
  ok('nothing is forgotten', (await facts.count()) === many && DEAD.test(await said(page)), await said(page));

  await go(page, 'agents/triage/test');
  await failNext(page, 'find', 'uid');
  const run = page.locator('.c2 .go');
  await run.click();
  ok('a run that never starts', !(await page.locator('.sps li').count()) && DEAD.test(await said(page)), await said(page));
  await run.click();
  const approve = page.locator('.aks').getByRole('button', { name: 'Approve' });
  await approve.waitFor();
  await failNext(page, 'find', 'uid');
  await approve.click();
  ok('an answer that never arrives', (await approve.isVisible()) && DEAD.test(await said(page)), await said(page));

  await page.locator('.eda').getByRole('button', { name: 'Pause' }).click();
  await page.locator('.eda').getByRole('button', { name: 'Turn it back on' }).click();
  ok('it runs again', /triage is running/.test(await said(page)), await said(page));
});

screen('a sheet of the part you are on', async ({ open, ok }) => {
  // with everything moving, it scrolls to the setting instead of jumping
  const page = await open('agents/triage/tools', { height: 700 });
  await settle(page, 900);
  const picture = await page.locator('.rel canvas').boundingBox();
  // the sheets of the part you're on lie on the right
  const middle = [picture.x + picture.width * 0.74, picture.y + picture.height * 0.55];
  await page.mouse.move(...middle);
  await settle(page, 900);
  await page.mouse.click(...middle);
  const there = at(page);
  await settle(page, 900);
  await page.mouse.click(...middle);
  await settle(page, 900);
  ok('a second click stays on it', at(page) === there, [there, at(page)]);
  ok('and the setting is lit', (await page.locator('.prtv .lit').count()) === 1);
});

screen('two clicks on Approve', async ({ open, ok }) => {
  const page = await open('approvals/reply', still);
  await page.getByRole('button', { name: 'Approve' }).evaluate((e) => {
    e.click();
    e.click();
  });
  await settle(page);
  ok('count once', /2 waiting for you/.test(await main(page)), await main(page));
  ok('and you hear why', /doesn't wait for you in Acme any more/.test(await said(page)), await said(page));
});

screen('a query and a server that says no', async ({ open, ok }) => {
  const page = await open('queries/new', still);
  const editor = page.getByLabel('The query');
  const run = async (words) => {
    await editor.fill(words);
    await editor.press('Control+Enter');
    await settle(page, 60);
  };
  await run('source discount');
  await page.locator('#query-name').fill('mine');
  await failNext(page, 'some', 'about');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  ok('it is not saved', at(page) === 'queries/new' && DEAD.test(await said(page)), [at(page), await said(page)]);
  ok('and still there', (await editor.inputValue()) === 'source discount');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  ok('the next time it is', at(page) === 'queries/mine', at(page));
  await page.locator('.cfm summary').click();
  await failNext(page, 'flatMap', 'inUse');
  await page.getByRole('button', { name: 'Delete it' }).click();
  ok('it is not deleted either', at(page) === 'queries/mine' && DEAD.test(await said(page)), [at(page), await said(page)]);
  await page.keyboard.press('Escape');

  await go(page, 'queries/new');
  await page.getByLabel(/It may write/).check();
  await run('update invoice | where id != "INV-1" | set status = "open"');
  ok('many changes, and it says how many it shows', /These are the first 50 of \d+ changes/.test(await main(page)));
  await failNext(page, 'find', 'columns');
  await page.getByRole('button', { name: /^Write \d+ change/ }).click();
  ok('nothing is written', DEAD.test(await said(page)) && !/Wrote/.test(await main(page)), await said(page));
});

screen('losing data, and thinking again', async ({ open, ok }) => {
  const page = await open('schema/ticket', { ...still, scope: 'Acme@try-shorter-replies' });
  await page.getByRole('button', { name: 'Change subject', exact: true }).click();
  await page.getByRole('menu').getByText(/^Drop/).click();
  const sure = page.getByLabel(/I know this loses data/);
  for (const route of ['schema/ticket', 'branches/try-shorter-replies']) {
    await go(page, route);
    await sure.check();
    ok(`you say yes on ${route}`, /You know it loses data/.test(await said(page)));
    await sure.uncheck();
    ok(`or not on ${route}`, /It won't go in until you say yes/.test(await said(page)) && !(await sure.isChecked()));
  }
});

screen('the arrows on a pin', async ({ open, ok }) => {
  const page = await open('tables', still);
  const pin = page.getByRole('button', { name: 'Unpin Customers' });
  await pin.focus();
  await page.keyboard.press('ArrowDown');
  ok('stay where they are', (await active(page)) === 'Unpin Customers', await active(page));
});
