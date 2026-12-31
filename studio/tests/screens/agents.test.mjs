// The Agents screens: the gallery, and building one part by part.
import { at, choose, difference, focused, go, group, holdSaves, layoutProblems, lineProblems, pixels, said, screens, settle, still, text } from './help.mjs';

const screen = screens();
const PARTS = ['purpose', 'start', 'brain', 'knowledge', 'memory', 'tools', 'changes', 'limits', 'test', 'versions'];

const main = (page) => text(page, '.stage');
const place = (locator) => locator.evaluate((e) => e.getBoundingClientRect().toJSON());
/** The tick with exactly this name, in the settings. */
const tick = (page, name) => page.locator('.edm').getByRole('checkbox', { name, exact: true });
/** A switch, by the start of its words. */
const toggle = (page, name) => page.locator('.edm label.sw', { hasText: name }).locator('input');
/** The button of a list to pick from. */
const list = (page, name) => page.locator('.edm').getByRole('button', { name: new RegExp(`^${name}(:|$)`) });
const below = (page) => page.getByRole('region', { name: 'Checks and code' });
const look = (page, view) => below(page).getByRole('button', { name: new RegExp(`^${view}`) }).click();
const code = async (page) => {
  const box = page.locator('.cdl, .rs1').first();
  // without the numbers of the lines
  const words = await box.evaluate((e) => {
    const lines = [...e.querySelectorAll('p')].map((p) => [...p.querySelectorAll('strong, b, span')].map((x) => x.textContent).join(' '));
    return lines.length ? lines.join('\n') : e.textContent;
  });
  return `${words.replace(/\s+/g, ' ')} `;
};
/** How things stand, at the top. */
const state = (page) => text(page, '.ste');
const about = (page) => text(page, '.sts');
const name = (page) => text(page, '.tab.on b');
const sheets = (page) => page.locator('.rel canvas').getAttribute('data-sheets').then(Number);
const top = (page) => page.locator('.eda');
/** A setting with a number. */
const number = (page, id, value) => page.locator(`#${id}`).fill(String(value));

screen('build an agent from nothing', async ({ open, ok }) => {
  const page = await open('agents');
  await page.getByRole('link', { name: 'New agent' }).click();
  await settle(page);
  await page.locator('.g4 button').last().click();
  await settle(page, 300);
  ok('a blank agent is one sheet', (await sheets(page)) === 1, await sheets(page));
  const live = top(page).getByRole('button', { name: 'Go live' });
  ok("can't go live yet", (await live.isDisabled()) && /Say what it's for/.test(await live.getAttribute('data-tip')));
  ok('it is a draft', (await state(page)) === 'Draft. Nothing runs' && /belongs to Acme/.test(await about(page)), await about(page));
  ok('and there is nothing to pause', !(await top(page).getByRole('button', { name: 'Pause' }).count()));
  ok('the list has it apart from yours', /Made in Studio\s+my_agent/.test(await text(page, '.tll')), await text(page, '.tll'));

  await page.getByLabel("What it's for").fill('Answers people who were <b>"charged twice"</b>');
  ok('a purpose adds a sheet', (await sheets(page)) === 2);
  await look(page, 'Schema');
  ok('shown as typed', (await code(page)).includes("<b>'charged twice'</b>"), await code(page));
  ok('what it would say, because it is not in yours', /would say in a schema/.test(await below(page).innerText()));

  const field = page.getByLabel('Name', { exact: true });
  await field.fill('Refund Helper!');
  await field.blur();
  ok('the name is made safe', /agent refund_helper_?:/.test(await code(page)), await code(page));
  ok('and is in the address', /^agents\/refund_helper_?(\/purpose)?$/.test(at(page)), at(page));
  for (const taken of ['triage', 'new', '', '123']) {
    await field.fill(taken);
    ok(`"${taken}" is refused`, (await field.getAttribute('aria-invalid')) === 'true' && /agent refund_helper/.test(await code(page)));
  }
  ok('and says why', /at least one.*still called refund_helper/.test(await text(page, '#name-problem')), await text(page, '#name-problem'));
  await field.blur();
  ok('leaving puts the last good one back', /^refund_helper/.test(await field.inputValue()) && (await field.getAttribute('aria-invalid')) === 'false');
  await page.getByLabel('Instructions', { exact: true }).fill('Read the invoice. Use start_refund for the later payment.');
  ok('instructions are counted', /About 15 tokens/.test(await text(page, '.prtv')), await text(page, '.prtv'));

  const to = async (part, title) => {
    await page.locator(`.pts [data-part="${part}"]`).click();
    // every part is a file of its own, and its name is there before the file is
    await page.locator('.prtv .wait').waitFor({ state: 'detached' });
    await settle(page);
    ok(`the list goes to ${title}`, (await text(page, '.prtv .ph')).startsWith(`${title}.`));
  };
  await to('start', 'Start');
  await toggle(page, 'A change in your data').check();
  await choose(list(page, 'Table'), 'ticket');
  ok('it starts by itself', /start on insert ticket where status == "new"/.test(await code(page)), await code(page));
  ok('as whoever owns it', /Whoever owns it/.test(await text(page, '.prtv')) && !/service/.test(await code(page)));

  await to('brain', 'Brain');
  await tick(page, 'local').check();
  ok('a second model', /small, then local/.test(await code(page)), await code(page));
  await page.getByRole('button', { name: 'Try local earlier' }).click();
  ok('a new order', /local, then small/.test(await code(page)));
  ok('focus goes with the model', await focused(page, '#model-local'));
  await tick(page, 'large').check();
  await page.getByRole('button', { name: 'Try large earlier' }).click();
  ok('focus stays on the button', await page.getByRole('button', { name: 'Try large earlier' }).evaluate((e) => e === document.activeElement));
  await tick(page, 'large').uncheck();
  await tick(page, 'small').uncheck();
  ok('one again', /model local harness/.test(await code(page)), await code(page));

  await to('knowledge', 'Knowledge');
  ok('it reads nothing', /can't read anything yet/.test(await text(page, '.prtv')));
  await choose(list(page, 'Add a table'), 'ticket');
  await choose(list(page, 'Add a table'), 'customer');
  const email = tick(page, 'Read customer.email');
  ok('emails start sealed', !(await email.isChecked()));
  await email.check();
  ok('a local model may see them', /customer\(name, plan, email, joined\)|customer,|customer /.test(await code(page)) && (await email.isChecked()), await code(page));
  ok('and only your schema can trust text', (await tick(page, 'Trust ticket.body').isDisabled()) && /only the schema you wrote can say/.test(await text(page, '.prtv')));

  await to('memory', 'Memory');
  ok('it forgets', /knowing nothing about the last one/.test(await text(page, '.prtv')));
  await toggle(page, 'Facts about a customer').check();
  ok('its memory is a table', /refund_helper_?_memory/.test(await code(page)) && /What it learns goes in a table/.test(await text(page, '.prtv')));
  ok('and a person says yes to each fact', await toggle(page, 'Save what it learned').isDisabled());

  await to('tools', 'Tools');
  await tick(page, 'send_reply').check();
  ok('nobody is named', (await live.isDisabled()) && /nobody is named/.test(await live.getAttribute('data-tip')));
  await choose(list(page, 'Who is asked first'), 'support_lead');
  ok('it asks first', /ask support_lead before send_reply/.test(await code(page)), await code(page));

  await to('changes', 'Changes');
  ok("can't save straight away", await page.getByRole('radio', { name: /^Saved as it goes/ }).isDisabled());
  await tick(page, 'Write ticket.draft').check();
  ok('or loosen the rule about outside text', await tick(page, "Write ticket.draft after a stranger's text").isDisabled());
  await choose(list(page, 'Who approves the copy'), 'finance');
  ok('it is in the schema', /write ticket\.draft, .* changes propose/.test(await code(page)), await code(page));

  await to('limits', 'Limits');
  // what it used so far comes from the server, a moment after the part itself
  await page.locator('.prtv').getByText("hasn't run yet").waitFor();
  ok('nothing to compare with yet', /hasn't run yet/.test(await text(page, '.prtv')));
  await number(page, 'limit-dollars', 0.05);
  ok('money goes down to five cents', /0\.05 USD/.test(await code(page)));

  await top(page).getByRole('link', { name: 'Go live' }).click();
  await settle(page);
  ok('nothing is in the way', /No check stops it/.test(await text(page, '.liv')), await text(page, '.liv'));
  await page.getByRole('button', { name: 'Turn it on' }).click();
  ok('it is on', (await state(page)) === 'Version 1 runs' && /is running/.test(await said(page)), await state(page));
  ok('and there is nothing left to use', /Version 1 has everything/.test(await text(page, '.liv')));
  await go(page, 'agents');
  ok('it is in the list', (await page.locator('.gal > li').count()) === 4 && /4 running/.test(await main(page)));
  await go(page, 'schema');
  await page.locator('.tll').getByRole('link', { name: /^refund_helper/ }).click();
  await settle(page);
  ok('and in the schema', /agent refund_helper/.test(await text(page, '.sch')));
});

screen('every part of an agent', async ({ open, ok }) => {
  const page = await open('agents/triage/purpose', still);
  for (const id of PARTS) {
    await go(page, `agents/triage/${id}`);
    ok(`${id} is where you are`, (await page.locator('.pts [aria-current="step"]').getAttribute('data-part')) === id);
    ok(`${id} shows something`, (await text(page, '.edm')).length > 120);
  }
  // an address without a part is for the part you were at
  await go(page, 'agents/triage/brain');
  await go(page, 'agents/triage');
  ok('the part you were at', (await page.locator('.pts .on a').getAttribute('data-part')) === 'brain');
  await page.locator('.tll').getByRole('link', { name: /^closer/ }).click();
  await settle(page);
  ok('another agent opens at the same part', at(page) === 'agents/closer/brain' && (await page.locator('.tab').count()) === 2, at(page));
  await page.getByLabel('Find an agent').fill('sources');
  ok('found by what it is for', /helper/.test(await text(page, '.tll')) && !/triage/.test(await text(page, '.tll')));
  await page.getByLabel('Find an agent').fill('zzz');
  ok('or not at all', /No agent is called that/.test(await text(page, '.tll')));
  await page.getByRole('button', { name: 'Close closer' }).click();
  await settle(page);
  ok('closing a tab goes to the one next to it', /^agents\/triage/.test(at(page)), at(page));
});

screen('what the checks say', async ({ open, ok }) => {
  const page = await open('agents/triage/purpose', still);
  const all = () => below(page).innerText();
  ok('two things to look at', /Checks2/.test((await all()).replace(/\s/g, '')) && /Nothing stops it/.test(await all()), await all());
  await below(page).getByRole('link', { name: 'Memory' }).click();
  await settle(page);
  ok('one leads to its part', at(page) === 'agents/triage/memory');
  ok('and there it is only words', !(await below(page).getByRole('link', { name: 'Memory' }).count()));
  await below(page).getByRole('button', { name: 'Let it save' }).click();
  ok('a press puts it right', !/What it learns waits/.test(await all()) && (await toggle(page, 'Save what it learned').isChecked()));
  await go(page, 'agents/triage/tools');
  await choose(list(page, 'Who is asked first'), '');
  ok('one that stops it comes first', /can't go live yet/.test(await all()) && (await below(page).locator('.chk li').first().getAttribute('class')) === 'stop');
  ok('the list marks the part', /Has to be fixed/.test(await page.locator('.pts [data-part="tools"]').innerText()));
  ok('and the button on top says why', await top(page).getByRole('button', { name: 'Go live' }).isDisabled());
  await below(page).getByRole('button', { name: 'Ask support_lead' }).click();
  ok('until somebody is named', await top(page).getByRole('link', { name: 'Go live' }).isVisible());
  await go(page, 'agents/helper/purpose');
  await go(page, 'agents/helper/memory');
  for (const kind of ['What people prefer']) await toggle(page, kind).uncheck();
  ok('or nothing at all', /All 21 checks are fine/.test(await all()), await all());
});

screen('the schema next to the settings', async ({ open, ok }) => {
  const page = await open('agents/triage/limits', { ...still, permissions: ['clipboard-read', 'clipboard-write'] });
  await look(page, 'Schema');
  ok('it says whose words these are', /What the draft says/.test(await below(page).innerText()));
  ok('the lines of this part are lit', /limit\s+12 steps/.test(await text(page, '.cdl .hot')), await text(page, '.cdl .hot'));
  ok('and what has no word yet is in plain ones', /Not in the schema language yet[^]*Waits 30 days for a person/.test(await text(page, '.nw')));
  await number(page, 'limit-steps', 25);
  ok('a change shows at once', /25 steps/.test(await text(page, '.cdl .hot')));
  await below(page).getByRole('button', { name: 'Copy the schema' }).click();
  const copied = await page.evaluate(() => navigator.clipboard.readText());
  ok('all of it can be copied', /^agent triage:\n[^]*25 steps[^]*tool send_reply:/.test(copied) && /Paste it into your schema/.test(await said(page)), copied);
  await go(page, 'agents/triage/test');
  await go(page, 'agents/triage/memory');
  ok('without a line of its own it starts at the top', (await page.locator('.cdl .hot').count()) === 0);
  await look(page, 'Rust');
  ok('Rust', /let triage = Agent::new\("triage"\)[^]*Look at ticket 1042/.test(await code(page)), await code(page));
  await go(page, 'agents/closer/memory');
  await look(page, 'Schema');
  ok('without a draft they are the ones in your schema', /What your schema says/.test(await below(page).innerText()), await below(page).innerText());
  await look(page, 'Rust');
  await below(page).locator('.rs1').waitFor();
  ok('with its own first question', /INV-2207/.test(await code(page)) && /plans first/.test(await code(page)));
});

screen('what starts it, and how often', async ({ open, ok }) => {
  const page = await open('agents/triage/start', still);
  await look(page, 'Schema');
  ok('it has an identity of its own', /service triage/.test(await text(page, '.prtv')) && /as service triage/.test(await code(page)));
  await group(page, 'When a row is').getByRole('button', { name: 'Changed' }).click();
  await choose(list(page, 'Value'), 'open');
  // the language only has a word for a new row
  ok('when a row changes', !/start on/.test(await code(page)) && /Starts when a row of ticket is changed and its status is "open"/.test(await text(page, '.nw')), await text(page, '.nw'));
  await group(page, 'When a row is').getByRole('button', { name: 'Added' }).click();
  await choose(list(page, 'Column'), 'topic');
  ok('another column', /ticket where topic == /.test(await code(page)), await code(page));
  await choose(list(page, 'Table'), 'invoice');
  ok('another table', /insert invoice where status/.test(await code(page)) && !/sender/.test(await code(page)), await code(page));
  await choose(list(page, 'Table'), 'ticket');
  ok('nobody says who sent it', /For each row/.test(await text(page, '.prtv')));
  await choose(list(page, 'Who sent it'), 'ticket.from_address');
  ok('now a column does', /sender ticket\.from_address/.test(await code(page)) && /For each sender/.test(await text(page, '.prtv')));
  await choose(list(page, 'Who may ask it'), 'finance');
  await choose(list(page, 'Put together'), '1');
  await number(page, 'start-each', 3);
  await number(page, 'start-hourly', 90);
  await number(page, 'start-queue', 1);
  const plain = await text(page, '.nw');
  ok('the rest is said in plain words', /Who may ask it: finance[^]*90 runs an hour, 3 for each[^]*Wait 1 minute[^]*1 runs? may wait/.test(plain), plain);
  ok('with one waiting', /With 1 run waiting/.test(await text(page, '.prtv')));
  await toggle(page, 'A change in your data').uncheck();
  ok('or only when somebody asks', !/ start on /.test(await code(page)) && !/too often/.test(await text(page, '.prtv')), await code(page));
  await go(page, 'agents/triage/knowledge');
  await go(page, 'agents/triage/start');
  await toggle(page, 'A change in your data').check();
  ok('it starts with a table it reads', /on insert ticket/.test(await code(page)), await code(page));
});

screen('a start that is gone', async ({ open, ok }) => {
  // the column it starts on is dropped in the schema, and nobody told the agent
  const page = await open('schema/ticket', still);
  await go(page, 'agents/triage/start');
  await page.evaluate(() => {
    const find = Array.prototype.find;
    Array.prototype.find = function (...args) {
      const found = find.apply(this, args);
      return found?.id === 'ticket' && found.columns ? { ...found, columns: found.columns.filter((c) => c.id !== 'status') } : found;
    };
  });
  await go(page, 'agents/closer/start');
  await go(page, 'agents/triage/start');
  ok('says so', /There's no ticket\.status any more, so nothing ever starts it/.test(await below(page).innerText()), await below(page).innerText());
  ok('and shows what it was', /status/.test(await list(page, 'Column').innerText()) && /new/.test(await list(page, 'Value').innerText()));
});

screen('which model thinks, and with how much room', async ({ open, ok }) => {
  const page = await open('agents/triage/brain', still);
  ok('it tries them in this order', /tries them in this order/.test(await text(page, '.prtv')));
  await group(page, 'How it works').getByRole('button', { name: 'Plans first' }).click();
  await number(page, 'brain-answer', 1200);
  await number(page, 'brain-context', 1);
  ok('too little is refused', (await page.locator('#brain-context').getAttribute('aria-invalid')) === 'true');
  await page.locator('#brain-context').blur();
  ok('and becomes the least there is', (await page.locator('#brain-context').inputValue()) === '2');
  await page.locator('#brain-context').fill('lots');
  await page.keyboard.press('Enter');
  ok('words are no number', (await page.locator('#brain-context').inputValue()) === '2');
  await page.locator('#brain-context').fill('');
  await page.locator('#brain-context').blur();
  ok('nor is nothing', (await page.locator('#brain-context').inputValue()) === '2');
  ok('what fills it', /Instructions\s+\d+[^]*A row of each table\s+540[^]*Left for its steps/.test(await text(page, '.cbl')), await text(page, '.cbl'));
  await choose(list(page, 'When it gets long'), '2');
  await choose(list(page, 'In and out'), '2');
  await look(page, 'Schema');
  const plain = await text(page, '.nw');
  ok('all of it in plain words', /Plans first[^]*Longest answer, 1,200 tokens[^]*2,000 tokens\. Stops and asks support_lead when it gets long[^]*hide card numbers and addresses/.test(plain), plain);
  await go(page, 'agents/triage/knowledge');
  await tick(page, 'Read ticket.arrived').check();
  await go(page, 'agents/triage/brain');
  ok('a model that may not see what it reads', /Not 1 column it reads/.test(await text(page, '.prtv')), await text(page, '.prtv'));
  await look(page, 'Checks');
  await below(page).getByRole('button', { name: 'Leave it out' }).first().click();
  ok('until you leave it out', !/Not 1 column/.test(await text(page, '.prtv')));
  await tick(page, 'large').uncheck();
  ok('only one', /what this one may see/.test(await text(page, '.prtv')));
  await tick(page, 'small').uncheck();
  ok('or none', /needs one before it can do anything/.test(await text(page, '.prtv')) && /Pick a model/.test(await below(page).innerText()));
});

screen('what it may read', async ({ open, ok }) => {
  const page = await open('agents/triage/knowledge', still);
  await look(page, 'Schema');
  ok('a stranger can write some of it', /text that a stranger can write/.test(await text(page, '.prtv')));
  ok('sealed stays sealed', (await tick(page, 'Read customer.email').isDisabled()) && /never reach a model that runs somewhere else/.test(await text(page, '.prtv')));
  await tick(page, 'Read ticket.body').uncheck();
  ok('a closed column', /read ticket\(subject, status\)/.test(await code(page)), await code(page));
  ok('has nothing to trust', !(await tick(page, 'Trust ticket.body').count()));
  await tick(page, 'Trust ticket.subject').check();
  ok('text you trust', /Trusted: .*ticket\.subject/.test(await text(page, '.nw')));
  // nobody watches what starts it, and a key is text too
  for (const place of ['ticket.key', 'customer.key', 'customer.name', 'customer.plan', 'manual.key', 'manual.tags']) {
    const trust = tick(page, `Trust ${place}`);
    if (await trust.count()) await trust.check();
  }
  ok('with all of it trusted nobody has to say yes', !/text that a stranger can write/.test(await text(page, '.prtv')), await text(page, '.prtv'));
  await tick(page, 'Trust ticket.key').uncheck();
  ok('a key counts', /text that a stranger can write/.test(await text(page, '.prtv')));
  await go(page, 'agents/closer/knowledge');
  ok('and so does a link to one', /customer Yes, a key is text/.test((await text(page, '.prtv')).replace(/\s+/g, ' ')), await text(page, '.prtv'));
  await go(page, 'agents/triage/knowledge');
  await page.getByRole('button', { name: 'Take out Manuals' }).click();
  ok('a table less', !/manual,/.test((await code(page)).split(' write ')[0]) && (await focused(page, '.ad')), await code(page));
  for (const way of ['Words', 'Meaning', 'Relationships']) await toggle(page, way).click();
  ok('how it finds things', /Finds things by meaning, relationships/.test(await text(page, '.nw')), await text(page, '.nw'));
  // every table there is, and then there is none left to add
  const add = list(page, 'Add a table');
  while (await add.count()) {
    await add.click();
    await page.locator('.pkr [data-value]').first().click();
  }
  ok('all 30', (await page.locator('.knt').count()) === 30, await page.locator('.knt').count());
  const all = await sheets(page);
  ok('the picture still has every other part', all > 14 && all < 20, all);

  await go(page, 'agents/helper/knowledge');
  ok('somebody watches what they ask, so a key is no news', !(await tick(page, 'Trust ticket.key').count()));
  const email = tick(page, 'Read customer.email');
  ok('open for a model of your own', (await email.isChecked()) && (await email.isEnabled()));
  await go(page, 'agents/helper/brain');
  await tick(page, 'small').check();
  await go(page, 'agents/helper/knowledge');
  ok('sealed once another model joins', !(await email.isChecked()) && (await email.isDisabled()));
});

screen('the square of the open part stands out in the light theme', async ({ open, ok }) => {
  const page = await open('agents/triage/purpose', { ...still, colorScheme: 'light' });
  for (const part of ['purpose', 'start', 'brain', 'tools', 'limits', 'test']) {
    await go(page, `agents/triage/${part}`);
    const ratio = await page.locator(`.pts [data-part="${part}"] > i`).evaluate((square) => {
      const g = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d', { willReadFrequently: true });
      const paint = (color) => {
        g.fillStyle = color;
        g.fillRect(0, 0, 1, 1);
        const [r, b, c] = [...g.getImageData(0, 0, 1, 1).data].map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
        return 0.2126 * r + 0.7152 * b + 0.0722 * c + 0.05;
      };
      const boxes = [];
      for (let e = square.parentElement; e; e = e.parentElement) boxes.unshift(getComputedStyle(e).backgroundColor);
      const row = boxes.map(paint).at(-1);
      const edge = paint(getComputedStyle(square).borderTopColor);
      return Math.max(row, edge) / Math.min(row, edge);
    });
    ok(`${part} is easy to see`, ratio > 2, ratio);
  }
});

screen('memory', async ({ open, ok }) => {
  const page = await open('agents/triage/memory', still);
  const facts = page.locator('.facts li');
  const day = page.locator('#belief-day');
  await day.focus();
  await page.keyboard.press('Home');
  ok('what it believed then', (await facts.count()) === 2);
  ok('and nothing to forget there', !(await page.locator('.fgt').count()) && /Known/.test(await text(page, '.facts')));
  await page.keyboard.press('End');
  const before = await facts.count();
  ok('something newer took its place', /Replaced on/.test(await text(page, '.facts')));
  await page.locator('.fgt').first().click();
  ok('a forgotten fact is gone', (await facts.count()) === before - 1 && /The row is deleted/.test(await said(page)));
  ok('focus stays close', await focused(page, '.facts'));
  await page.locator('#agent-sure').focus();
  await page.keyboard.press('End');
  ok('unsure facts are marked', (await page.locator('.facts .low').count()) > 1);
  while (await page.locator('.fgt').count()) await page.locator('.fgt').first().click();
  const own = toggle(page, "Save what it learned from a stranger's text");
  await own.check();
  ok('what it learned may save itself', (await own.isChecked()) && !/What it learns waits/.test(await text(page, '.edm')));
  await own.uncheck();
  ok('forgetting all of them works', await focused(page, '.prtv'), await page.evaluate(() => document.activeElement.outerHTML.slice(0, 80)));
  for (const kind of ['Facts about a customer', 'How something was solved']) await toggle(page, kind).uncheck();
  ok('without any it forgets', !(await facts.count()) && /knowing nothing about the last one/.test(await text(page, '.prtv')));
});

screen('one tool at a time', async ({ open, ok }) => {
  const page = await open('agents/triage/tools', still);
  const settings = async () => (await page.locator('.prtv .se').last().innerText()).replace(/\s+/g, ' ');
  const pick = (of) => page.getByRole('button', { name: `Settings of ${of}` }).click();
  ok('starts with the one that reaches outside', /^send_reply Emails the customer\. It reaches outside Lotaki/.test(await settings()), await settings());
  ok('and everything about it', /4 people are in it now[^]*ticket\.from_address[^]*ticket\.status changes[^]*Sent again with the same key/.test(await settings()), await settings());
  await choose(list(page, 'Who is asked first'), 'finance');
  ok('one person', /1 person is in it now/.test(await settings()), await settings());
  await choose(list(page, 'Who is asked first'), 'legal');
  ok('a group with nobody', /Nobody is in it now/.test(await settings()), await settings());
  await choose(list(page, 'Who is asked first'), '');
  ok('somebody has to say yes', /read a stranger's text, so somebody has to say yes/.test(await settings()));
  await pick('search_manuals');
  ok('one that stays inside', /stays inside Lotaki, so nothing leaves/.test(await settings()) && !(await list(page, 'Who is asked first').count()));
  await pick('start_refund');
  ok('one it does not have', /triage doesn't know about this one/.test(await settings()));
  await tick(page, 'start_refund').check();
  ok('and now it does', /invoice\.status payment\.state change/.test(await settings()), await settings());

  await go(page, 'agents/closer/start');
  await toggle(page, 'A change in your data').uncheck();
  await go(page, 'agents/closer/tools');
  await choose(list(page, 'Who is asked first'), '');
  ok('it works in a copy, and a call outside is no copy', /Its changes wait in a private copy, and a call outside can't, so somebody has to say yes/.test(await settings()), await settings());
  await go(page, 'agents/closer/changes');
  await page.getByRole('radio', { name: /^Saved as it goes/ }).check();
  await go(page, 'agents/closer/tools');
  ok("it may not be sent what it reads", /It reads customer\.name and customer\.plan, which start_refund may not be sent, so somebody has to say yes/.test(await settings()), await settings());
  await go(page, 'agents/closer/knowledge');
  await page.getByRole('button', { name: 'Take out Customers' }).click();
  await go(page, 'agents/closer/tools');
  ok('one nobody is asked about', /goes out as soon as the agent wants it/.test(await settings()) && /Nobody/.test(await text(page, '.pk')), await settings());
  // without any tool it shows the first there is
  await go(page, 'agents/new');
  await page.locator('.g4 button').last().click();
  await settle(page);
  await go(page, 'agents/my_agent/tools');
  ok('without any', /^recall Finds the best context/.test(await settings()), await settings());
});

screen('what it may write', async ({ open, ok }) => {
  const page = await open('agents/triage/changes', still);
  await look(page, 'Schema');
  const table = async () => (await text(page, '.wr')).replace(/\s+/g, ' ');
  ok('a choice holds nothing of a stranger', /ticket\.topic Topic Write \S+ after a stranger's text Nobody outside/.test(await table()), await table());
  ok('text can', /ticket\.draft Draft reply Write \S+ after a stranger's text ticket\.subject, ticket\.body and \d+ more/.test(await table()), await table());
  await tick(page, "Write ticket.draft after a stranger's text").uncheck();
  ok('the draft waits for a person', /after outside text write ticket\.topic limit/.test(await code(page)), await code(page));
  await tick(page, 'Write ticket.topic').uncheck();
  ok('it may not write that', /write ticket\.draft, triage_memory/.test(await code(page)), await code(page));
  await page.getByRole('radio', { name: /^To a private copy/ }).check();
  await choose(list(page, 'Who approves the copy'), 'support');
  ok('somebody approves the copy', /changes propose/.test(await code(page)) && /support approves its private copy/.test(await text(page, '.nw')));
  await look(page, 'Checks');
  await below(page).getByRole('button', { name: 'Ask once' }).click();
  ok('asking once is saving as it goes', await page.getByRole('radio', { name: /^Saved as it goes/ }).isChecked());
  ok('and then somebody approves the rest', !(await list(page, 'Who approves the copy').count()));
  await look(page, 'Schema');
  await choose(list(page, 'Who approves the rest'), 'legal');
  ok('which is said', /legal approves what it can't save after a stranger's text/.test(await text(page, '.nw')), await text(page, '.nw'));
  await look(page, 'Checks');
  ok('and checked', /Nobody is in legal, so what it can't save after a stranger's text would wait/.test(await below(page).innerText()), await below(page).innerText());
  // with fewer it reads there's less it can hold
  await go(page, 'agents/triage/knowledge');
  for (const table of ['Customers', 'Manuals']) await page.getByRole('button', { name: `Take out ${table}` }).click();
  await go(page, 'agents/triage/changes');
  ok('or two', /ticket\.subject, ticket\.body and ticket\.key/.test(await table()), await table());

  // a tenant whose tables have nothing an agent may write
  const other = await open('agents/new', { ...still, scope: 'Initech' });
  await other.locator('.g4 button').last().click();
  await settle(other);
  await go(other, `${at(other).split('/').slice(0, 2).join('/')}/changes`);
  ok('nothing to write', /None of these tables has a column that agents may write/.test(await text(other, '.prtv')), await text(other, '.prtv'));
  await go(other, `${at(other).split('/').slice(0, 2).join('/')}/start`);
  ok('or to start on', /only those can start it/.test(await text(other, '.prtv')) && (await toggle(other, 'A change in your data').isDisabled()));
  await go(other, 'agents/my_agent/test');
  ok('or to try it on', /There is nothing in these tables to try it on/.test(await text(other, '.nth')), await text(other, '.edm'));
});

screen('the limits, next to what it used', async ({ open, ok }) => {
  const page = await open('agents/triage/limits', still);
  await page.locator('.prtv').getByText(/From 46 runs/).first().waitFor();
  ok('from last week', /From 46 runs since 23 December/.test(await text(page, '.prtv')) && /7 to 9 mostly, and 14 at most/.test(await text(page, '.prtv')), await text(page, '.prtv'));
  await go(page, 'agents/helper/limits');
  await page.locator('.prtv').getByText(/\$0\.00 at most/).first().waitFor();
  ok('always the same', /\$0\.00 mostly, and \$0\.00 at most/.test(await text(page, '.prtv')), await text(page, '.prtv'));
  await go(page, 'agents/triage/limits');
  const steps = page.locator('#limit-steps');
  const first = await steps.inputValue();
  // only the server looks an agent up by its number
  await page.evaluate(() => {
    const real = Array.prototype.find;
    Array.prototype.find = function (is, ...rest) {
      if (!/\.uid ===/.test(is)) return real.call(this, is, ...rest);
      Array.prototype.find = real;
      throw new Error('The line went dead.');
    };
  });
  await go(page, 'agents/closer/limits');
  await page.locator('.prtv').getByText(/The line went dead/).waitFor();
  ok("without an answer it doesn't say that it never ran", !/hasn't run yet/.test(await text(page, '.prtv')), await text(page, '.prtv'));
  await go(page, 'agents/triage/limits');
  await steps.fill('500');
  ok('more than there is', (await steps.getAttribute('aria-invalid')) === 'true');
  await steps.blur();
  ok('becomes the most there is', (await steps.inputValue()) === '100');
  ok('no run would stop', !/more than 100 steps/.test(await below(page).innerText()));
  await steps.fill(first);
  await number(page, 'wait-days', 14);
  await number(page, 'wait-many', 20);
  await look(page, 'Schema');
  ok('waiting for a person', /Waits 14 days for a person at most, with 20 runs/.test(await text(page, '.nw')));
  for (const [id, low, high] of [['steps', 1, 100], ['tokens', 1, 500], ['minutes', 1, 60], ['dollars', 0.01, 20]]) {
    const usual = await page.locator(`#limit-${id}`).inputValue();
    await number(page, `limit-${id}`, low);
    await settle(page, 500);
    const small = await pixels(page, '.rel canvas');
    await number(page, `limit-${id}`, high);
    await settle(page, 500);
    ok(`${id} moves the fence`, difference(small, await pixels(page, '.rel canvas')) > 0.05);
    await number(page, `limit-${id}`, usual);
  }
});

screen('Back, reload and odd addresses', async ({ open, ok }) => {
  const page = await open('agents/triage/brain');
  const here = () => text(page, '.prtv .ph');
  await page.locator('.pts [data-part="memory"]').click();
  await settle(page);
  ok('memory', /^Memory/.test(await here()));
  await page.goBack();
  await settle(page);
  ok('Back goes to the brain', /^Brain/.test(await here()));
  await page.reload();
  await settle(page, 600);
  ok('a reload stays there', /^Brain/.test(await here()));
  for (const odd of ['%', '%E0%A4%A', 'constructor', '__proto__', 'triage/nothing', 'nobody/brain', '', 'toString']) {
    await go(page, `agents/${odd}`);
    ok(`"${odd}" shows something`, (await text(page, 'h1')).length > 3);
  }
  await go(page, 'agents/nobody');
  ok('nobody by that name', /None of them is called nobody/.test(await main(page)));
  await page.getByRole('link', { name: 'See all of them' }).click();
  await settle(page);
  ok('and back to all', (await page.locator('.gal').count()) === 1);
});

screen('renaming', async ({ open, ok }) => {
  const page = await open('agents/triage/purpose', { height: 700 });
  const field = page.getByLabel('Name', { exact: true });
  await field.click();
  await page.locator('#agent-about').click();
  ok('looking at it changes nothing', (await field.inputValue()) === 'triage' && !(await said(page)), await said(page));
  await field.click();
  await page.keyboard.press('End');
  await page.keyboard.type('_two');
  ok('the address waits until you leave the field', at(page) === 'agents/triage/purpose');
  ok('you can keep typing', (await field.inputValue()) === 'triage_two' && (await focused(page, '#agent-name')));
  await page.keyboard.press('Enter');
  ok('Enter is enough', (await name(page)) === 'triage_two' && /called triage_two now/.test(await said(page)));
  ok('the address follows', at(page) === 'agents/triage_two/purpose', at(page));
  ok('and its tab', (await page.locator('.tab').count()) === 1);
  await page.locator('.pts [data-part="brain"]').click();
  await settle(page);
  ok('links follow too', at(page) === 'agents/triage_two/brain');
  await go(page, 'agents/triage/tools');
  ok('an old address goes on', at(page) === 'agents/triage_two/tools' && (await page.locator('.tab').count()) === 1, at(page));
  await go(page, 'agents/triage');
  ok('without a part too', at(page) === 'agents/triage_two', at(page));
});

screen('a refused name', async ({ open, ok }) => {
  const page = await open('agents/triage/purpose', still);
  const field = page.getByLabel('Name', { exact: true });
  for (const refused of ['helper', 'new']) {
    await field.fill(refused);
    ok(`"${refused}" is refused`, /still called triage\./.test(await text(page, '#name-problem')), await text(page, '#name-problem'));
    await field.blur();
    ok('and it keeps its name', (await name(page)) === 'triage' && at(page) === 'agents/triage/purpose', at(page));
  }
  await field.fill('sorter');
  await field.blur();
  await go(page, 'schema/agent/sorter');
  ok('a good one counts at once', /agent sorter/.test(await text(page, '.sch')));
  await go(page, 'runs');
  ok('its runs have the new name', /sorter, Mika asked/.test(await main(page)));
  await go(page, 'agents/closer/purpose');
  await field.fill('triage');
  ok('and nobody can take the old one', /used to be called that/.test(await text(page, '#name-problem')), await text(page, '#name-problem'));
  await field.blur();
  ok("an old one isn't free", (await name(page)) === 'closer');
  await go(page, 'agents/new');
  await page.locator('.g4 button').first().click();
  await settle(page, 300);
  ok('a new one gets another name', (await name(page)) === 'triage_2');
  await go(page, 'agents/triage_2/memory');
  ok('and knows nothing yet', !(await page.locator('.facts').count()));
});

screen('changes that are not in use', async ({ open, ok }) => {
  const page = await open('agents/helper/start', still);
  ok('starts in use', (await state(page)) === 'Version 2 runs' && /with exactly these settings\. Change one/.test(await about(page)), await about(page));
  const live = top(page).getByRole('button', { name: 'Go live' });
  ok('so there is nothing to put live', (await live.isDisabled()) && /same settings/.test(await live.getAttribute('data-tip')));
  await toggle(page, 'A change in your data').check();
  ok('a change is saved, and not in use', (await state(page)) === 'Saved. Version 2 runs' && /changing draft 3, and nothing uses it yet/.test(await about(page)), await about(page));
  await go(page, 'schema/agent/helper');
  ok('the schema has the old one', !/on insert/.test(await text(page, '.sch')));
  await go(page, 'agents/helper/start');
  await toggle(page, 'A change in your data').uncheck();
  ok('putting it back is no change', (await state(page)) === 'Version 2 runs');
  await top(page).getByRole('button', { name: 'Pause' }).click();
  ok('it can be paused', (await state(page)) === 'Version 2 is paused' && /starts nothing new/.test(await said(page)));
  ok('the list says so', /helper\s+Paused/.test(await text(page, '.tll')), await text(page, '.tll'));
  await top(page).getByRole('button', { name: 'Turn it back on' }).click();
  ok('and turned back on', (await state(page)) === 'Version 2 runs');

  const picture = () => page.locator('.gal > li', { hasText: 'triage' }).locator('canvas').getAttribute('data-sheets');
  await go(page, 'agents');
  const before = await picture();
  await go(page, 'agents/triage/knowledge');
  await page.getByRole('button', { name: 'Take out Customers' }).click();
  await go(page, 'agents/triage/purpose');
  await page.getByLabel("What it's for").fill('');
  await go(page, 'agents');
  ok('the list shows what is in use', (await picture()) === before && !/No purpose yet/.test(await text(page, '.gal')), [before, await picture()]);
  ok('and says there is more', /changes that aren't in use/.test(await text(page, '.gal')));
});

screen('skills', async ({ open, ok }) => {
  const page = await open('agents/triage/purpose', still);
  const skills = page.locator('.prtv .se').last();
  await page.getByRole('button', { name: 'Take out refund_questions' }).click();
  ok('one less', !(await skills.locator('.lns').count()) && (await focused(page, '.ad')));
  for (const skill of ['refund_questions', 'tone_of_voice']) await choose(list(page, 'Add a skill'), skill);
  ok('both, and none left to add', (await skills.locator('.ln').count()) === 2 && !(await list(page, 'Add a skill').count()));
  await page.getByLabel('Instructions', { exact: true }).fill('');
  ok('no instructions', /what it must never do/.test(await text(page, '.prtv')));
});

screen('focus', async ({ open, ok }) => {
  const page = await open('agents/triage/brain');
  const plan = group(page, 'How it works').getByRole('button').nth(1);
  await plan.focus();
  await page.keyboard.press('Enter');
  ok('stays on what you pressed', await plan.evaluate((e) => e === document.activeElement));
  await page.locator('.rail').getByRole('link', { name: 'Runs' }).click();
  await settle(page);
  ok('a new screen gets it', await page.evaluate(() => document.activeElement.id === 'main'));
});

screen('what you are on can go away', async ({ open, ok }) => {
  const page = await open('agents/triage/memory', still);
  await below(page).getByRole('button', { name: 'Let it save' }).focus();
  await page.keyboard.press('Enter');
  ok('a fix that worked leaves you with the checks', (await page.evaluate(() => document.activeElement.getAttribute('aria-label'))) === 'Checks and code', await page.evaluate(() => document.activeElement.outerHTML.slice(0, 80)));
  // the focus you gave to something else stays there
  await page.locator('#agent-sure').focus();
  await toggle(page, 'Facts about a customer').uncheck();
  ok('and nothing else moves it', await toggle(page, 'Facts about a customer').evaluate((e) => e === document.activeElement));
  // you can also be on nothing, and what you were on is still there
  await page.evaluate(async () => {
    document.activeElement.blur();
    document.querySelector('.prtv').append(document.createElement('i'));
    await new Promise((done) => setTimeout(done, 50));
    document.querySelector('.prtv > i:last-child').remove();
  });
  const nowhere = await page.evaluate(() => document.activeElement === document.body);
  // with nothing around it left that has a name, it's the editor itself
  const near = await page.evaluate(async () => {
    const gone = document.createElement('button');
    document.querySelector('.bld').append(gone);
    gone.focus();
    gone.remove();
    await new Promise((done) => setTimeout(done, 50));
    return document.activeElement === document.querySelector('.bld').firstElementChild;
  });
  ok('or the editor', near);
  ok('nor does it go anywhere by itself', nowhere);

  await go(page, 'agents/new');
  await page.locator('.g4 button', { hasText: 'Ticket sorter' }).click();
  await settle(page, 300);
  await go(page, 'agents/triage_2/versions');
  await page.getByRole('button', { name: 'Turn it on' }).focus();
  await page.keyboard.press('Enter');
  await page.locator('.liv').getByText('Version 1 has everything').waitFor();
  ok('the button that turned it on is gone, and you are still there', await focused(page, '.liv'), await page.evaluate(() => document.activeElement.outerHTML.slice(0, 80)));
});

screen('who is asked when its prompt is full', async ({ open, ok }) => {
  const settings = async (page) => (await text(page, '.prtv')).replace(/\s+/g, ' ');
  const page = await open('agents/closer/brain', still);
  await choose(list(page, 'When it gets long'), '2');
  ok('it says who', /It asks finance\. You pick who that is under Changes/.test(await settings(page)), await settings(page));
  await go(page, 'agents/closer/changes');
  ok('next to the copy', /Who approves the copy[^]*approve exactly that\. They're also asked when its prompt is full/.test(await settings(page)), await settings(page));
  await go(page, 'agents/triage/memory');
  for (const kind of ['Facts about a customer', 'How something was solved']) await toggle(page, kind).uncheck();
  await go(page, 'agents/triage/changes');
  ok('nobody is asked anything', !/Who approves|Who it asks/.test(await settings(page)), await settings(page));
  await go(page, 'agents/triage/brain');
  await choose(list(page, 'When it gets long'), '2');
  await go(page, 'agents/triage/changes');
  ok('or only that', /Who it asks[^]*They're asked when its prompt is full/.test(await settings(page)), await settings(page));
  await choose(list(page, 'Who it asks'), 'legal');
  await look(page, 'Checks');
  ok('and it is checked', /Nobody is in legal, so a run stops once its prompt is full/.test(await below(page).innerText()), await below(page).innerText());
});

screen('while something is being saved', async ({ open, ok }) => {
  const page = await open('agents/triage/limits', still);
  const save = await holdSaves(page);
  await number(page, 'limit-steps', 3);
  ok("it doesn't say that it's saved", (await state(page)) === 'Saving', await state(page));
  await go(page, 'agents/closer/limits');
  ok('and another agent has nothing to save', (await state(page)) === 'Version 1 runs', await state(page));
  await go(page, 'agents/triage/test');
  await page.locator('.edm').getByRole('button', { name: 'Run it', exact: true }).click();
  await settle(page, 200);
  ok('a run waits for it', !(await page.locator('.sps li').count()));
  await save();
  await page.locator('.end').waitFor();
  ok('and then goes by it', /Stopped at 3 steps/.test(await text(page, '.end')) && (await state(page)) === 'Saved. Version 3 runs', [await text(page, '.end'), await state(page)]);
});

screen('what a plugin looks at counts too', async ({ open, ok }) => {
  // no part of this edition brings a check of its own, so one goes in where they come together
  const init = () => {
    const real = Object.fromEntries;
    Object.fromEntries = (entries) => {
      const all = [...entries];
      if (all[0]?.[0] === 'purpose' && Array.isArray(all[0][1])) all[0] = ['purpose', [() => [{ level: 'stop', words: 'A plugin says no.' }]]];
      return real(all);
    };
  };
  const page = await open('agents/new', { ...still, init });
  await page.locator('.g4 button', { hasText: 'Ticket sorter' }).click();
  await settle(page, 300);
  ok('it is with the others', /A plugin says no/.test(await below(page).innerText()), await below(page).innerText());
  await go(page, 'agents/triage_2/versions');
  ok('and it stops it from going live', /A plugin says no/.test(await text(page, '.liv')) && (await page.getByRole('button', { name: 'Turn it on' }).isDisabled()), await text(page, '.liv'));
});

screen('on a phone', async ({ open, ok }) => {
  const page = await open('agents/triage', { width: 390, height: 844 });
  ok('every part is on one screen', (await page.locator('.phl .pts [data-part]').count()) === 11, await page.locator('.phl .pts [data-part]').count());
  ok('with what to look at', /2 things to look at/.test(await text(page, '.phc')), await text(page, '.phc'));
  await page.locator('.phc').click();
  await settle(page);
  ok('which leads there', /^agents\/triage\/\w+/.test(at(page)), at(page));
  ok('it starts at its top, with the focus on the way back', (await focused(page, '.bk')) && (await page.evaluate(() => scrollY)) === 0);
  const from = at(page).split('/')[2];
  await page.locator('.bk').click();
  await settle(page);
  ok('back you are at the part you came from', at(page) === 'agents/triage' && (await focused(page, `[data-part="${from}"]`)), at(page));
  await page.locator('.phl [data-part="schema"]').click();
  await settle(page);
  ok('the schema is a screen of its own', /agent triage/.test(await text(page, '.cdl')) && (await text(page, '.hd2')) === 'Schema', await text(page, '.hd2'));
  await page.locator('.bk').click();
  await settle(page);
  await page.locator('.phl [data-part="tools"]').click();
  await settle(page);
  ok('a part has its name on top', (await text(page, '.hd2')) === 'Tools');
  await choose(list(page, 'Who is asked first'), '');
  await page.locator('.bk').click();
  await settle(page);
  ok('what has to be fixed comes first', /1 thing to fix before it can go live/.test(await text(page, '.phc')), await text(page, '.phc'));
  await page.locator('.bk').click();
  await settle(page);
  ok('and back to every agent', at(page) === 'agents', at(page));
  await go(page, 'agents/helper/memory');
  await toggle(page, 'What people prefer').uncheck();
  await page.locator('.bk').click();
  await settle(page);
  ok('nothing to look at', !(await page.locator('.phc').count()));

  const menu = page.getByRole('button', { name: 'Menu' });
  const nav = page.locator('.rn nav');
  await menu.click();
  ok('the menu opens', await nav.isVisible());
  await page.keyboard.press('Escape');
  ok('Escape closes it', !(await nav.isVisible()) && (await menu.evaluate((e) => e === document.activeElement)));
  for (let i = 0; i < 2; i++) {
    await menu.click();
    await nav.getByRole('link', { name: 'Runs' }).click();
    await settle(page);
    ok('so does a pick, even the one you are on', !(await nav.isVisible()) && at(page) === 'runs');
  }
});

screen('one long word', async ({ open, ok }) => {
  for (const width of [360, 1440]) {
    const page = await open('agents/triage/purpose', { width, ...still });
    await page.getByLabel('Name', { exact: true }).fill('mwmwmwmwmwmwmwmwmw');
    await page.keyboard.press('Enter');
    await page.getByLabel("What it's for").fill(`https://example.test/${'long'.repeat(17)}`);
    for (const route of [...['', '/start', '/versions', '/test'].map((p) => `agents/mwmwmwmwmwmwmwmwmw${p}`), 'agents', 'approvals', 'runs']) {
      await go(page, route);
      const problems = await layoutProblems(page, width < 700 ? 44 : 34);
      ok(`${route} at ${width}`, !problems, problems);
    }
  }
});

for (const width of [390, 850, 1440])
  screen(`every line of an agent meets at ${width}`, async ({ open, ok }) => {
    const page = await open('agents/triage/purpose', { ...still, width });
    for (const id of ['', ...PARTS]) {
      await go(page, id ? `agents/triage/${id}` : 'agents/triage');
      const wrong = await lineProblems(page);
      ok(id || 'overview', !wrong.length, wrong.slice(0, 6));
    }
    if (width < 700) return;
    for (const view of ['Schema', 'Rust']) {
      await go(page, 'agents/triage/brain');
      await look(page, view);
      const wrong = await lineProblems(page);
      ok(view, !wrong.length, wrong.slice(0, 6));
    }
  });

screen('the picture and the settings', async ({ open, ok }) => {
  const page = await open('agents/triage/tools', still);
  await settle(page, 600);
  const caption = () => text(page, '.rel p');
  const plain = await caption();
  ok('what the sheets of this part are', plain === 'A sheet for each tool.', plain);
  const setting = page.locator('.prtv [data-sheet="tools send_reply"]');
  await setting.hover();
  await settle(page, 300);
  ok('pointing at a setting is in the caption', /send_reply\. It asks support_lead/.test(await caption()), await caption());
  ok('and lights it up', (await page.locator('.prtv .lit').count()) === 1);
  await page.mouse.move(700, 5);
  await settle(page);
  ok('and it goes away', (await caption()) === plain && !(await page.locator('.prtv .lit').count()));
  await tick(page, 'recall').focus();
  await settle(page);
  ok('the keyboard shows it too', /recall\. It doesn't know about this one/.test(await caption()), await caption());
  await page.locator('#agent-list').focus();
  await settle(page);
  ok('until you leave', (await caption()) === plain);

  // the middle of the picture is always paper
  const box = await page.locator('.rel canvas').boundingBox();
  const middle = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.move(...middle);
  await page.mouse.move(middle[0] + 2, middle[1]);
  await settle(page, 700);
  ok('pointing at a sheet names it', (await caption()) !== plain, await caption());
  const from = at(page);
  let went = false;
  for (const dx of [0, 0.12, 0.2, 0.28, 0.34]) {
    await page.mouse.click(middle[0] + dx * box.width, middle[1]);
    await settle(page, 400);
    went ||= at(page) !== from;
  }
  ok('a click goes to its part', went, at(page));
});

screen('an agent with nothing in it', async ({ open, ok }) => {
  const page = await open('agents/new', still);
  await page.locator('.g4 button').last().click();
  await settle(page);
  await go(page, 'agents');
  const card = await page.locator('.gal > li', { hasText: 'my_agent' }).innerText();
  ok('the list says so', /Draft/.test(card) && /No purpose yet/.test(card), card);
  await go(page, 'schema');
  ok("it isn't in the schema", !(await page.locator('.tll').innerText()).includes('my_agent'));
  await go(page, 'agents/my_agent/brain');
  await tick(page, 'small').uncheck();
  await look(page, 'Rust');
  ok('no model in Rust either', /none yet/.test(await code(page)) && /What can you do\?/.test(await code(page)), await code(page));

  /** Points all over the picture until its caption says `words`. */
  const points = async (words) => {
    const box = await page.locator('.rel canvas').boundingBox();
    for (const y of [0.5, 0.35, 0.65, 0.2, 0.8])
      for (const x of [0.5, 0.3, 0.7, 0.15, 0.85]) {
        await page.mouse.move(box.x + box.width * x, box.y + box.height * y);
        await settle(page, 80);
        if (words.test(await text(page, '.rel p'))) return true;
      }
    return false;
  };
  for (const [part, words] of [['brain', /No model yet/], ['knowledge', /No tables yet/], ['memory', /No memory yet/], ['tools', /No tools yet/]]) {
    await page.mouse.move(700, 5);
    await go(page, `agents/my_agent/${part}`);
    await settle(page, 300);
    ok(`the empty place for its ${part}`, await points(words), await text(page, '.rel p'));
  }
  await go(page, 'agents');
  ok('the list says it has no model', /No model yet/.test(await text(page, '.gal')));
});

screen('an agent that reads no table', async ({ open, ok }) => {
  const page = await open('agents/new', still);
  await page.locator('.g4 button').last().click();
  await settle(page);
  await page.getByLabel("What it's for").fill('Says hello');
  await go(page, 'agents/my_agent/versions');
  await page.getByRole('button', { name: 'Turn it on' }).click();
  await go(page, 'schema/agent/my_agent');
  ok('says so', /It only knows what a run gives it/.test(await text(page, '.edm')), await text(page, '.edm'));
});

screen('a new screen', async ({ open, ok }) => {
  const page = await open('agents', { width: 390, height: 700, ...still });
  await page.evaluate(() => scrollTo(0, 500));
  await page.evaluate(() => document.querySelector('.gal a').click());
  await settle(page, 300);
  ok('starts at its top', (await page.evaluate(() => scrollY)) === 0);
});

screen('100 agents', async ({ open, ok }) => {
  const page = await open('agents', { scope: 'Umbra', ...still });
  const lines = page.locator('.agl tbody tr');
  const find = page.getByLabel('Find an agent');
  const states = group(page, 'Which agents').getByRole('button');
  ok('starts as a list', (await lines.count()) === 100, await lines.count());
  ok('a new one is at the top', (await place(page.getByRole('link', { name: 'New agent' }))).bottom < 150);
  const counts = (await states.allInnerTexts()).map((t) => +/\d+/.exec(t)[0]);
  ok('says how many there are of each', counts[0] === 100 && counts[1] + counts[2] + counts[3] === 100 && counts.every((n) => n > 0), counts);

  await states.nth(2).click();
  const paused = await lines.allInnerTexts();
  ok('only the paused ones', paused.length === counts[2] && paused.every((t) => /Paused/.test(t)), paused.length);
  await find.fill('Poland ticket');
  await settle(page);
  const both = await lines.allInnerTexts();
  ok('every word counts, together with the state', both.length > 0 && both.length < paused.length && both.every((t) => /Poland/.test(t) && /Paused/.test(t)), both);
  await find.fill('zzz');
  ok('nothing found says so', /None of the 100 matches/.test(await text(page, '.nth')));
  await page.getByRole('button', { name: 'See all of them' }).click();
  ok('and goes back to all', (await lines.count()) === 100 && (await find.inputValue()) === '');

  await find.fill('invoice');
  await page.evaluate(() => scrollTo(0, 700));
  await settle(page);
  ok('what you look for stays in view', (await place(find)).top >= 0 && (await place(find)).bottom < 80, await place(find));
  const line = lines.nth(14);
  const box = await place(line);
  await page.mouse.click(box.right - 40, (box.top + box.bottom) / 2);
  await settle(page);
  ok('a press anywhere in a line opens it', /^agents\/\w+/.test(at(page)), at(page));
  ok('at its top', (await page.evaluate(() => scrollY)) === 0);
  await page.goBack();
  await settle(page);
  ok('and back you are where you were', (await find.inputValue()) === 'invoice' && Math.abs((await page.evaluate(() => scrollY)) - 700) < 3, await page.evaluate(() => scrollY));
});

screen('cards or a list', async ({ open, ok }) => {
  const page = await open('agents', still);
  const how = group(page, 'How to show them');
  ok('a few are cards', (await page.locator('.gal > li').count()) === 3 && !(await page.locator('.agl').count()));
  const parts = await page.locator('.gal > li').evaluateAll((all) =>
    all.map((e) => [...e.children].map((c) => Math.round(c.getBoundingClientRect().top))));
  ok('their parts line up', parts.every((p) => String(p) === String(parts[0])), parts);
  const card = page.locator('.gal > li').first();
  ok('says what it is made of', /A new ticket\s+small, then large\s+3 tables, 2 tools/.test(await card.innerText()), await card.innerText());
  await how.getByRole('button', { name: 'List' }).click();
  ok('or a list', (await page.locator('.agl tbody tr').count()) === 3);
  await page.reload();
  await page.locator('.agb').waitFor();
  ok('and it stays that way', (await page.locator('.agl tbody tr').count()) === 3);
  await how.getByRole('button', { name: 'Cards' }).click();
  const box = await place(card);
  await page.mouse.click((box.left + box.right) / 2, box.top + 60);
  await settle(page);
  ok('a press on the picture opens it', at(page) === 'agents/triage/purpose' || at(page) === 'agents/triage', at(page));
});

screen('no agents yet', async ({ open, ok }) => {
  const page = await open('agents', { scope: 'Globex', ...still });
  ok('shows what to start from', /Build the first one/.test(await main(page)) && (await page.locator('.g4 button').count()) === 4);
  ok('and nothing to search', !(await page.locator('.agb').count()));
  await page.locator('.g4 button').last().click();
  await settle(page);
  ok('a press makes one', /^agents\/my_agent/.test(at(page)), at(page));
});

screen('the filters by touch', async ({ open, ok }) => {
  for (const width of [390, 1024]) {
    const page = await open('agents', { width, hasTouch: true, isMobile: true, ...still });
    const high = await page.locator('.agb :is(input, button), .scp summary').evaluateAll((all) =>
      all.map((e) => e.getBoundingClientRect().height));
    ok(`high enough at ${width}`, high.length > 7 && high.every((h) => h >= 44), high);
  }
});
