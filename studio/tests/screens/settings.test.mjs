// The Settings screen.
import assert from 'node:assert/strict';
import { drawn, PHONE, studios } from '../lib.mjs';

const { look, atEveryWidth } = studios('standard', 'example');
const row = ({ page }, id) => page.locator(`[data-id="${id}"]`);
const list = ({ page }) => page.getByRole('group', { name: 'Settings', exact: true });
const inside = ({ page }, id) =>
  page.waitForFunction((id) => document.activeElement.closest(`[data-id="${id}"]`), id);
const stored = ({ page }, name) => page.evaluate((n) => localStorage.getItem(`lotaki-studio-${n}`), name);
/** Runs before the page, and takes the browser's storage away. */
const BLOCKED = ({ page }) =>
  page.addInitScript(() =>
    Object.defineProperty(window, 'localStorage', {
      get() {
        throw new DOMException('Not allowed', 'SecurityError');
      },
    }),
  );

/* ---------- yours ---------- */

look('a plugin can be turned off and on', 'standard', '/settings/#Acme/plugins', async (ui) => {
  const { page } = ui;
  const tables = page.getByRole('checkbox', { name: /^Tables/ });
  assert.equal(await page.getByRole('checkbox', { name: /^Settings/ }).isDisabled(), true);
  await tables.uncheck();
  await ui.says(ui.said, 'Tables is off.');
  await ui.says(page.locator('.sw'), 'You turned it off.');
  assert.equal(await ui.menu.getByRole('link', { name: 'Tables' }).count(), 0);
  // what needs it goes with it, and the rest stays
  await ui.says(page.locator('.sw'), 'It needs Tables, which is off.');
  assert.equal(await ui.menu.getByRole('link', { name: 'Queries' }).count(), 0);
  assert.equal(await ui.menu.getByRole('link', { name: 'Runs' }).count(), 1);
  await tables.check();
  await ui.says(ui.said, 'Tables is on.');
  await tables.uncheck();
  // it's kept for the next visit
  assert.equal(await stored(ui, 'off'), 'tables');
});

look('how Studio looks changes at once, and the menu goes along', 'standard', '/settings/#Acme', async (ui) => {
  const { page } = ui;
  const pick = (name) => page.locator('.sdm').getByRole('button', { name, exact: true }).click();
  const theme = () => page.evaluate(() => document.documentElement.dataset.theme);
  await ui.says(row(ui, 'theme'), 'This is the default.');
  await pick('Light');
  await ui.says(ui.said, 'Theme is now: Light.');
  await ui.says(row(ui, 'theme'), 'You changed this. The default is My device.');
  assert.equal(await theme(), 'light');
  // the button in the menu is the same setting
  await ui.button('Dark theme').click();
  await row(ui, 'theme').locator('[aria-pressed=true]', { hasText: 'My device' }).waitFor();
  await pick('Light');
  await ui.button('Undo').click();
  await ui.says(ui.said, 'Theme is back to: My device.');
  assert.equal(await theme(), '');
  await pick('Still');
  await ui.button('Play motion').waitFor();
  assert.equal(await stored(ui, 'motion'), 'still');
  await row(ui, 'movement').getByRole('button', { name: /Put it back/ }).click();
  await ui.button('Pause motion').waitFor();
  await inside(ui, 'movement');
  await pick('Only icons');
  await page.locator('.app-shell.slim').waitFor();
}, { colorScheme: 'dark' });

look('what this browser keeps is said in words, and can all be forgotten', 'standard', '/settings/#Acme/browser', async (ui) => {
  const { page } = ui;
  const kept = page.locator('.kpt li');
  await kept.first().waitFor();
  assert.deepEqual(await kept.allTextContents(), [
    'How it looks: theme, movement and menu',
    'The tables you pinned',
    'How wide and high you pulled things',
    'Something from another page',
  ]);
  assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), 'light');
  await page.locator('.cfm summary').click();
  await ui.button('Forget it').click();
  await ui.says(ui.said, 'This browser has forgotten it.');
  await ui.says(page.locator('.nt'), 'Nothing yet.');
  assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), '');
  // what isn't Studio's stays
  assert.deepEqual(await page.evaluate(() => Object.keys(localStorage)), ['somebody-else']);
}, {
  kept: {
    'lotaki-studio-theme': 'light',
    'lotaki-studio-pins Acme': 'ticket',
    'lotaki-studio-row-width': '400',
    'lotaki-studio-of-a-plugin': '1',
    'somebody-else': '1',
  },
});

look('without storage a setting lasts until you reload', 'standard', '/settings/#Acme/browser', async (ui) => {
  const { page } = ui;
  await ui.says(page.locator('.nt'), 'Nothing yet.');
  await list(ui).getByRole('link', { name: 'Appearance' }).click();
  await page.locator('.sdm').getByRole('button', { name: 'Dark', exact: true }).click();
  await ui.says(row(ui, 'theme'), 'You changed this.');
  await list(ui).getByRole('link', { name: 'This browser' }).click();
  await ui.says(page.locator('.kpt'), 'How it looks');
  await page.locator('.cfm summary').click();
  await ui.button('Forget it').click();
  await ui.says(page.locator('.nt'), 'Nothing yet.');
}, { first: BLOCKED });

/* ---------- the tenant's ---------- */

look('a value you type is saved when you are done, and a wrong one stays with its reason', 'standard', '/settings/#Acme/limits', async (ui) => {
  const { page } = ui;
  const storage = row(ui, 'max_storage');
  const field = storage.getByRole('textbox');
  await ui.says(storage, '18 GB of 50 GB used now');
  await ui.says(storage, 'Jo changed this on 3 November. The default is 100 GB. At most 100 GB on this server.');
  // nothing typed, nothing said
  await field.focus();
  await page.keyboard.press('Tab');
  await field.fill('a lot');
  await field.press('Enter');
  await ui.says(storage.getByRole('alert'), 'Write it as 500 MB, 20 GB or 1.5 TB.');
  assert.equal(await field.getAttribute('aria-invalid'), 'true');
  await field.fill('200 GB');
  await page.keyboard.press('Tab');
  await ui.says(storage.getByRole('alert'), 'At most 100 GB on this server.');
  assert.equal(await field.inputValue(), '200 GB');
  await field.press('Escape');
  assert.equal(await field.inputValue(), '50 GB');
  assert.equal(await storage.getByRole('alert').count(), 0);
  // the same again is no change
  await field.fill('50 gb');
  await field.press('Enter');
  assert.equal(await field.inputValue(), '50 GB');
  assert.equal(await ui.said.textContent(), '');
  await field.fill('60gb');
  await page.keyboard.press('Tab');
  await ui.says(ui.said, 'Storage is now: 60 GB.');
  await ui.says(storage, 'You changed this just now.');
  await ui.button('Undo').click();
  await ui.says(ui.said, 'Storage is back to: 50 GB.');
  await ui.says(storage, '18 GB of 50 GB used now');
  await storage.getByRole('button', { name: /Put it back/ }).click();
  await ui.says(storage, 'This is the default.');
  await inside(ui, 'max_storage');
  // empty is no limit, and then there's nothing to measure against
  const live = row(ui, 'max_live');
  await ui.says(live, '9 used now');
  await live.getByRole('textbox').fill('20');
  // Enter and leaving the field right after it is one change
  await live.getByRole('textbox').evaluate((e) => {
    e.focus();
    e.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    e.blur();
  });
  await ui.says(live, '9 of 20 at once used now');
  await live.getByRole('textbox').fill('');
  await live.getByRole('textbox').press('Enter');
  await ui.says(ui.said, 'Live queries is now: No limit.');
  await ui.says(row(ui, 'max_writes'), 'Set in lotaki.toml.');
  assert.equal(await row(ui, 'max_writes').getByRole('textbox').count(), 0);
});

look('a risky change asks first', 'standard', '/settings/#Acme/access-log', async (ui) => {
  const { page } = ui;
  const keep = row(ui, 'access.keep');
  const field = keep.getByRole('textbox');
  await field.fill('120 days');
  await field.press('Enter');
  await ui.says(keep, 'New entries go after 120 days.');
  await page.waitForFunction(() => document.activeElement.textContent === 'Leave it');
  await page.keyboard.press('Enter');
  await inside(ui, 'access.keep');
  assert.equal(await field.inputValue(), '2 years');
  // you went on to something else, so the question waits and doesn't pull you back
  await field.fill('120 days');
  await page.keyboard.press('Tab');
  await ui.says(keep, 'New entries go after 120 days.');
  assert.match(await ui.focus(), /^Put it back/);
  await keep.getByRole('button', { name: 'Keep them shorter' }).click();
  await ui.says(ui.said, "How long it's kept is now: 120 days.");
  await inside(ui, 'access.keep');
  // longer is no risk, and neither is putting back a value that is the default already
  await field.fill('1 year');
  await field.press('Enter');
  await ui.says(keep, 'You changed this just now. The default is 1 year.');
  await keep.getByRole('button', { name: /Put it back/ }).click();
  await ui.says(keep, 'This is the default.');

  const reads = row(ui, 'access.reads');
  await reads.getByRole('switch').click();
  await ui.says(reads, 'From then on nobody can look up who saw a row.');
  assert.equal(await reads.getByRole('switch').isChecked(), true);
  await reads.getByRole('button', { name: 'Turn it off' }).click();
  await ui.says(ui.said, 'Reads is now: Off.');
  await reads.getByRole('switch').click();
  await ui.says(ui.said, 'Reads is now: On.');
  await row(ui, 'access.refused').getByRole('switch').click();
  await ui.says(row(ui, 'access.refused'), 'who is trying doors');
  await row(ui, 'access.sure').getByRole('button', { name: 'Wait' }).click();
  await ui.says(ui.said, 'How sure it has to be is now: Wait.');
  // the server needs this one, so there's nothing to press
  await ui.says(row(ui, 'access.edits'), "It's on for every tenant on this server.");
  assert.equal(await row(ui, 'access.edits').getByRole('switch').count(), 0);
});

look('the server can say no to what looked fine', 'standard', '/settings/#Acme/agents', async (ui) => {
  const part = row(ui, 'agents.customers');
  await part.getByRole('textbox').fill('$50');
  await part.getByRole('textbox').press('Enter');
  await ui.says(part.getByRole('alert'), "can't have more than all agents together");
  assert.equal(await part.getByRole('textbox').inputValue(), '$50');
  await part.getByRole('textbox').fill('10');
  await part.getByRole('textbox').press('Enter');
  await ui.says(part, '$2 of $10 a day used now');
  const paused = row(ui, 'agents.paused');
  await paused.getByRole('switch').press('Space');
  await ui.says(paused, 'stops before its next step');
  await paused.getByRole('button', { name: 'Pause them all' }).click();
  await ui.says(ui.said, 'Pause all agents is now: On.');
});

look('a long list of choices can be searched', 'standard', '/settings/#Acme/general', async (ui) => {
  const { page } = ui;
  await ui.says(row(ui, 'tenant.name'), "can't be changed in here yet");
  await row(ui, 'tenant.zone').getByRole('button', { name: 'Time zone: Europe/Berlin' }).click();
  await page.keyboard.type('new york');
  await page.keyboard.press('Enter');
  await ui.says(ui.said, 'Time zone is now: America/New York.');
});

look('without the right you may look and not change', 'standard', '/settings/#Globex/agents', async (ui) => {
  const { page } = ui;
  await ui.says(page.locator('.bnt'), "The right you'd need in Globex is called settings.");
  assert.equal(await page.locator('.set').getByRole('button').count(), 0);
  assert.equal(await page.locator('.set').getByRole('textbox').count(), 0);
  await ui.says(row(ui, 'agents.budget'), 'No limit');
  // yours are yours in every tenant
  await list(ui).getByRole('link', { name: 'Appearance' }).click();
  await page.locator('.sdm').getByRole('button', { name: 'Light' }).click();
  await ui.says(ui.said, 'Theme is now: Light.');
});

/* ---------- the whole server ---------- */

const FROM_THE_FILE = [
  "ChangesTenants' minimums", "How long it's keptTenants' minimums", 'MemoryPerformance', 'Threads for jobsPerformance',
];

look('the server shows what it runs with, and the line for the file', 'standard', '/settings/#Globex/performance', async (ui) => {
  const { page } = ui;
  const clip = () => page.evaluate(() => navigator.clipboard.readText());
  await ui.says(ui.heading, "Yours, Globex's and the server's.");
  const memory = row(ui, 'memory');
  await ui.says(memory.locator('.lkd'), '4 GB');
  await ui.says(memory, "Set in lotaki.toml. The default is a quarter of what's available.");
  await ui.says(memory.locator('.lin'), 'edit this line:');
  await memory.getByRole('button', { name: 'Copy the line for Memory' }).click();
  await ui.says(ui.said, 'The line is copied.');
  assert.equal(await clip(), 'memory = "4GB"');
  const time = row(ui, 'query.time');
  await ui.says(time, 'This is the default.');
  await ui.says(time.locator('.lin'), 'add this line with your own value:');
  // you can look and copy, and there's nothing else to press
  assert.equal(await page.locator('.set').getByRole('button').count(), 8);
  assert.equal(await page.locator('.set').getByRole('button', { name: /^Copy the line/ }).count(), 8);
  assert.equal(await page.locator('.set').getByRole('textbox').count(), 0);
  await page.evaluate(() => (navigator.clipboard.writeText = () => Promise.reject(new Error('no'))));
  await time.getByRole('button').click();
  await ui.says(ui.said, "Your browser didn't allow copying.");
  // a page without https has no clipboard at all
  await page.evaluate(() => Object.defineProperty(navigator, 'clipboard', { value: undefined }));
  await memory.getByRole('button').click();
  await page.locator('.said', { hasText: "didn't allow" }).waitFor();
}, { permissions: ['clipboard-read', 'clipboard-write'] });

look("the tenants' minimums are the ones a tenant runs into", 'standard', '/settings/#Acme/minimums', async (ui) => {
  await ui.says(row(ui, 'least.access.keep').locator('.lkd'), '90 days');
  await ui.says(row(ui, 'least.access.edits').locator('.lkd'), 'On');
  await ui.says(row(ui, 'least.access.reads').locator('.lkd'), 'Off');
  await ui.says(row(ui, 'least.access.max_size'), 'No minimum');
  // there's no name for these in the docs yet, so no line either
  assert.equal(await ui.page.locator('.lin').count(), 0);
  await list(ui).getByRole('link', { name: 'Access log' }).click();
  await ui.says(row(ui, 'access.keep'), 'At least 90 days on this server.');
});

look('a key can be replaced, and nobody can read one', 'standard', '/settings/#Acme/providers', async (ui) => {
  const { page } = ui;
  const one = (name) => page.getByRole('region', { name, exact: true });
  const [api, other, local] = ['An OpenAI-style API', 'Anthropic', 'Ollama'].map(one);
  const field = page.getByLabel('New key');
  await ui.says(api, 'Its key is set, on 3 November');
  await ui.says(api.getByRole('listitem').first(), 'small$0.004 a call');
  await ui.says(local, 'It needs no key');
  await ui.says(local, 'Costs nothing');
  assert.equal(await local.getByRole('button').count(), 0);
  await ui.says(other, 'It has no key');
  await ui.says(other, 'No agent uses a model from here.');

  const add = other.getByRole('button', { name: 'Add a key of Anthropic' });
  await add.click();
  assert.equal(await field.getAttribute('type'), 'password');
  assert.equal(await field.evaluate((e) => e === document.activeElement), true);
  await ui.says(other, "don't type a real key");
  // there's no old one to lose
  assert.equal(await other.getByText('The old one is gone').count(), 0);
  await page.keyboard.press('Enter');
  await ui.says(other.getByRole('alert'), 'Type the key first.');
  assert.equal(await field.getAttribute('aria-invalid'), 'true');
  // three ways to leave it, and each one puts you back on the button
  const back = async () => {
    await field.waitFor({ state: 'detached' });
    assert.equal(await add.evaluate((e) => e === document.activeElement), true);
  };
  await page.keyboard.press('Escape');
  await back();
  await add.click();
  assert.equal(await other.getByRole('alert').count(), 0);
  await other.getByRole('button', { name: 'Leave it' }).click();
  await back();
  await add.click();
  await add.click();
  await back();
  await add.click();
  await field.fill('made-up-for-this-test');
  await other.getByRole('button', { name: 'Save the key' }).click();
  await ui.says(ui.said, 'Anthropic has a new key.');
  await ui.says(other, 'Its key is set, just now');
  await other.getByRole('button', { name: 'Replace the key of Anthropic' }).click();
  await ui.says(other, 'The old one is gone then.');
  assert.equal(await field.inputValue(), '');
  // it's nowhere: not on the page, and not in what the browser keeps
  assert.ok(!(await page.content()).includes('made-up'));
  assert.ok(!(await page.evaluate(() => JSON.stringify({ ...localStorage, ...sessionStorage }))).includes('made-up'));
});

look('about says what runs, and makes up no version', 'standard', '/settings/#Acme/about', async (ui) => {
  const about = ui.page.locator('.abt');
  await ui.says(about, 'None yet. Lotaki is still in design.');
  await ui.says(about, 'Lotaki Studio');
  await ui.says(about, 'Agents, Approvals, Runs, Tables, Queries, Functions, Schema, Branches, People, Keys, Auth, Jobs, Plugins, Backups, Settings');
  await ui.says(about, 'This runs on example data.');
});

look("who doesn't look after the server has no part for it", 'example', '/settings/#Acme/performance', async (ui) => {
  const { page } = ui;
  await ui.says(page.locator('.emp'), 'This part is for the whole server, and it takes the right called server.');
  await ui.says(ui.heading, "Yours, and Acme's.");
  assert.equal(await list(ui).getByText('This server').count(), 0);
  assert.equal(await list(ui).getByRole('link', { name: 'Performance' }).count(), 0);
  await ui.field.fill('memory');
  await ui.says(list(ui), 'No setting has those words.');
  await page.keyboard.press('Control+k');
  const dialog = page.getByRole('dialog', { name: 'Go to' });
  await dialog.getByRole('searchbox').fill('limits: ');
  await dialog.getByRole('listitem').first().waitFor();
  for (const words of ['performance', 'about', 'providers', 'minimums']) {
    await dialog.getByRole('searchbox').fill(words);
    await dialog.getByRole('listitem').first().waitFor({ state: 'detached' });
  }
});

/* ---------- finding one ---------- */

look('the search knows names, sentences and what the engine calls it', 'standard', '/settings/#Acme', async (ui) => {
  const { page } = ui;
  const found = () => list(ui).getByRole('link').allTextContents();
  await list(ui).getByRole('link', { name: 'Limits' }).waitFor();
  assert.deepEqual(await found(), [
    'Appearance', 'Pages', 'This browser', 'General', 'Access log', 'Agents and money', 'Limits',
    "Tenants' minimums", 'Model providers', 'Performance', 'About',
  ]);
  await ui.field.fill('access.keep');
  assert.deepEqual(await found(), ["How long it's keptAccess log", "How long it's keptTenants' minimums"]);
  await list(ui).getByRole('link').first().click();
  assert.equal(await ui.at(), '/settings/#Acme/access-log/access.keep');
  await inside(ui, 'access.keep');
  assert.match(await row(ui, 'access.keep').getAttribute('class'), /\bon\b/);
  await ui.field.fill('your next visit');
  assert.deepEqual(await found(), ['This browser']);
  await ui.field.fill('zebra');
  await ui.says(list(ui), 'No setting has those words.');
  await ui.field.fill('');
  await ui.button('Changed from the default').click();
  assert.deepEqual(await found(), [
    'Time zoneGeneral', "How long it's keptAccess log", 'Budget for all agentsAgents and money', 'StorageLimits',
    ...FROM_THE_FILE,
  ]);
  // you're sent to a tenant where nobody changed anything
  await ui.scope('Tenant').click();
  await ui.button('Initech').click();
  await ui.button('Changed from the default').click();
  // what's in lotaki.toml is there in every tenant
  await list(ui).getByRole('link', { name: 'Time zone' }).waitFor({ state: 'detached' });
  assert.deepEqual(await found(), FROM_THE_FILE);
});

for (const [how, options] of [['with a mouse', {}], ['on a phone', PHONE]])
  look(`the filter is an icon you always see, next to the first name of a group, ${how}`, 'standard', '/settings/#Acme', async (ui) => {
    const filter = ui.button('Changed from the default');
    const pressed = () => filter.getAttribute('aria-pressed');
    const name = list(ui).getByRole('heading', { name: 'You' });
    await name.waitFor();
    assert.equal(await filter.textContent(), '');
    assert.equal(await filter.evaluate((e) => getComputedStyle(e).opacity), '1');
    const [button, heading, first] = await Promise.all(
      [filter, name, list(ui).getByRole('listitem').first()].map((one) => one.boundingBox()),
    );
    assert.equal(button.y, heading.y);
    assert.equal(button.x + button.width, heading.x + heading.width);
    assert.ok(button.y + button.height <= first.y, 'it covers the first part');
    assert.equal(await pressed(), 'false');
    await filter.click();
    assert.equal(await pressed(), 'true');
    await filter.click();
    assert.equal(await pressed(), 'false');
    await list(ui).getByRole('link', { name: 'Appearance' }).waitFor();
  }, options);

look('when nobody changed anything the list says so', 'example', '/settings/#Initech', async (ui) => {
  await ui.button('Changed from the default').click();
  await ui.says(list(ui), 'Everything is the way it started.');
});

look('every setting is on Cmd K', 'standard', '/tables/#Acme', async (ui) => {
  const { page } = ui;
  await page.getByRole('grid').waitFor();
  const go = async (words) => {
    const dialog = page.getByRole('dialog', { name: 'Go to' });
    await page.keyboard.press('Control+k');
    await dialog.getByRole('searchbox').fill(words);
    await dialog.getByRole('listitem').nth(1).waitFor({ state: 'detached' });
    await page.keyboard.press('Enter');
    await dialog.waitFor({ state: 'hidden' });
  };
  await go('access log: how long');
  await inside(ui, 'access.keep');
  assert.equal(await ui.at(), '/settings/#Acme/access-log/access.keep');
  await go('settings: limits');
  await ui.says(page.locator('h2'), 'Limits');
  await go('performance: memory for one');
  await inside(ui, 'query.memory');
  await go('turn a page');
  await page.getByRole('checkbox', { name: /^Tables/ }).waitFor();
});

look('an address can name a part that is not there', 'standard', '/settings/#Acme/nothing', async (ui) => {
  await ui.says(ui.page.locator('.emp'), 'Settings has no part called nothing.');
});

look('on a phone the list is the page, and a part opens over it', 'standard', '/settings/#Acme', async (ui) => {
  const { page } = ui;
  assert.equal(await page.locator('.set').count(), 0);
  await list(ui).getByRole('link', { name: 'Access log' }).click();
  await row(ui, 'access.reads').waitFor();
  assert.equal(await list(ui).isVisible(), false);
  await ui.link('All settings').click();
  await list(ui).waitFor();
  assert.equal(await ui.focus(), 'Access log');
}, PHONE);

/* ---------- from another plugin ---------- */

look('a plugin adds settings without writing a screen', 'example', '/settings/#Acme/appearance/example.sign', async (ui) => {
  const sign = row(ui, 'example.sign');
  await inside(ui, 'example.sign');
  await sign.getByRole('textbox').fill('Until next time, and then some more');
  await sign.getByRole('textbox').press('Enter');
  await ui.says(sign.getByRole('alert'), 'At most 20 letters.');
  await sign.getByRole('textbox').fill('Bye');
  await sign.getByRole('textbox').press('Enter');
  await ui.says(ui.said, 'Name under your notes is now: Bye.');
  assert.equal(await stored(ui, 'example-sign'), 'Bye');
  // a server that's older than the plugin doesn't have this one yet
  await list(ui).getByRole('link', { name: 'Limits' }).click();
  await ui.says(row(ui, 'example.notes'), "The server doesn't know this one.");
  // next to settings you may change, the ones you may not say so themselves
  await ui.scope('Tenant').click();
  await ui.button('Globex').click();
  await list(ui).getByRole('link', { name: 'Appearance' }).click();
  await ui.says(sign, 'Changing it takes the right called settings in Globex.');
  assert.equal(await sign.getByRole('textbox').count(), 0);
  assert.ok((await row(ui, 'movement').getByRole('button').count()) >= 2);
});

look('an edition decides the theme for everybody', 'example', '/settings/#Acme/appearance', async (ui) => {
  const { page } = ui;
  const theme = row(ui, 'theme');
  // from the first frame, on a dark computer, with another one kept from before
  assert.equal(await page.evaluate(() => window.first), 'rgb(247, 247, 248)');
  assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), 'light');
  await ui.says(theme.locator('.lkd'), 'Light');
  await ui.says(theme, 'Example Studio decided this for everybody.');
  assert.equal(await theme.getByRole('button').count(), 0);
  await ui.button('Pause motion').waitFor();
  assert.equal(await ui.button(/^(Light|Dark) theme$/).count(), 0);
  // the ones next to it are still yours
  await row(ui, 'movement').getByRole('button', { name: 'Still' }).click();
  await ui.button('Play motion').waitFor();
  // your own choice is still there for a Studio that leaves it to you
  assert.equal(await stored(ui, 'theme'), 'dark');
}, {
  colorScheme: 'dark',
  kept: { 'lotaki-studio-theme': 'dark' },
  first: ({ page }) =>
    page.addInitScript(() => {
      // the first frame that's drawn. The page is there a moment earlier, without its styles
      const look = () => {
        if (!document.querySelector('.studio')) return requestAnimationFrame(look);
        window.first = getComputedStyle(document.documentElement).backgroundColor;
      };
      requestAnimationFrame(look);
    }),
});

look('a plugin adds a part with a screen of its own', 'example', '/settings/#Acme', async (ui) => {
  const { page } = ui;
  await list(ui).getByRole('link', { name: 'Notes' }).click();
  const screen = page.locator('.sdm');
  await ui.says(screen, 'Acme has no note yet.');
  await screen.getByRole('link', { name: 'Open the note' }).click();
  await page.getByLabel('A note for this tenant').fill('Call them');
  await ui.button('Save').click();
  await page.goBack();
  await ui.says(screen, 'The note of Acme has 9 letters.');
  await page.keyboard.press('Control+k');
  await page.getByRole('dialog', { name: 'Go to' }).getByRole('searchbox').fill('settings: notes');
  await page.getByRole('dialog', { name: 'Go to' }).getByRole('listitem').first().waitFor();
});

for (const at of ['', '/access-log', '/agents', '/general', '/limits', '/browser', '/plugins'])
  atEveryWidth('standard', `/settings/#Acme${at}`, undefined, { kept: { 'lotaki-studio-pins Acme': 'ticket' } });
atEveryWidth('standard', '/settings/#Initech/access-log');
for (const at of ['minimums', 'performance', 'about']) atEveryWidth('standard', `/settings/#Acme/${at}`);
atEveryWidth('standard', '/settings/#Acme/providers', async ({ page }, note, width) => {
  await note(width);
  const open = page.getByRole('button', { name: /^Replace the key/ });
  await open.click();
  await page.keyboard.press('Enter');
  await page.locator('.kyf').getByRole('alert').waitFor();
  await note(`${width}, asking for a key`);
  await open.click();
});
for (const at of ['appearance', 'notes']) atEveryWidth('example', `/settings/#Acme/${at}`);
atEveryWidth('standard', '/settings/#Acme/limits', async ({ page }, note, width) => {
  // with everything it can say open: a reason, a question and a message
  const field = page.locator('[data-id="max_storage"]').getByRole('textbox');
  if (!(await field.isVisible())) return;
  await field.fill('a lot');
  await field.press('Enter');
  await drawn(page);
  await note(`${width}, wrong`);
  await field.press('Escape');
}, { name: 'limits with a reason' });
atEveryWidth('standard', '/settings/#Acme/access-log', async ({ page }, note, width) => {
  const keep = page.locator('[data-id="access.keep"]');
  await keep.getByRole('textbox').fill('120 days');
  await keep.getByRole('textbox').press('Enter');
  await keep.getByRole('button', { name: 'Leave it' }).waitFor();
  await note(`${width}, asking`);
  await keep.getByRole('button', { name: 'Leave it' }).click();
  await page.locator('[data-id="access.sure"]').getByRole('button', { name: 'Wait' }).click();
  await page.getByRole('button', { name: 'Undo' }).waitFor();
  await note(`${width}, with a message`);
  await page.getByRole('button', { name: 'Undo' }).click();
}, { name: 'the access log while it asks and tells' });
