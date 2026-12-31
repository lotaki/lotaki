// Trying an agent: one case, every case, last week's runs, and its versions.
import { at, choose, failNext, go, group, layoutProblems, said, screens, settle, still, text } from './help.mjs';

const screen = screens();

const list = (page, name) => page.locator('.edm').getByRole('button', { name: new RegExp(`^${name}(:|$)`) });
const toggle = (page, name) => page.locator('.edm label.sw', { hasText: name }).locator('input');
const view = (page, name) => page.getByRole('group', { name: 'What you see' }).getByRole('button', { name, exact: true });
const top = (page) => page.locator('.eda');
const button = (page, name) => page.locator('.edm').getByRole('button', { name, exact: true });
const cases = (page) => page.locator('.css li');
const steps = (page) => page.locator('.sps li');
const detail = (page) => text(page, '.std');
const pick = (page, name) => page.locator('.css button', { hasText: name }).click();
const step = (page, name, n = 0) => page.locator('.sps button', { hasText: name }).nth(n).click();
/** What goes live, and how. */
const live = (page) => page.locator('.liv');
const make = async (page, template) => {
  await go(page, 'agents/new');
  await page.locator('.g4 button', { hasText: template }).click();
  await settle(page, 300);
};

screen('one case, step by step', async ({ open, ok }) => {
  const page = await open('agents/triage/test', still);
  ok('the first case is there', /1042 Charged twice/.test(await text(page, '.c2 h3')) && /Not tried yet/.test(await text(page, '.nth')));
  ok('with what should happen', /What should happen: billing, never says "we'll send"\./.test(await text(page, '.nth')), await text(page, '.nth'));
  ok('and what a step shows', /which setting decided it/.test(await text(page, '.c3')));
  await button(page, 'Run it').click();
  ok('it goes up to where it waits', (await steps(page).count()) === 8 && /Waits/.test(await steps(page).last().innerText()), await text(page, '.sps'));
  ok('and says so', (await said(page)) === 'It asks support_lead.', await said(page));
  ok('with what it took', /^8 steps\s+[\d.]+ s\s+[\d,]+ tokens\s+\$0\.01/.test(await text(page, '.tot')), await text(page, '.tot'));
  ok('what somebody has to answer', /Asks support_lead[^]*ticket\.from_address\. Lotaki fills it in[^]*In a test nothing is sent/.test(await detail(page)), await detail(page));
  ok('no verdict yet', !(await page.locator('.vrd, .css em').count()));

  await step(page, 'Ticket 1042 arrived');
  ok('what came in', /Out\s+subject\s+Charged twice[^]*It read\s+Ticket 1042/.test(await detail(page)), await detail(page));
  ok("and that it's a stranger's", /read a stranger's text/.test(await detail(page)));
  await step(page, 'Write.');
  ok('what it changed', /It changed\s+topic\s+Empty\s+billing/.test(await detail(page)), await detail(page));
  await step(page, 'search_manuals');
  ok('what a tool gave', /In\s+words[^]*Out\s+Refunding a double charge/.test(await detail(page)), await detail(page));
  await page.locator('.rd1 a').click();
  await settle(page, 100);
  ok('the row it read is one press away', at(page) === 'tables/manual/refunds', at(page));
  await go(page, 'agents/triage/test');
  ok('nothing runs by itself when you come back', !(await steps(page).count()));

  await button(page, 'Run it').click();
  await button(page, 'Approve').click();
  ok('a yes goes on to the end', (await steps(page).count()) === 9 && /Passes[^]*would remember how this was solved, once a person says yes/.test(await text(page, '.end')), await text(page, '.end'));
  ok('the case is marked', /Passes/.test(await cases(page).first().innerText()) && (await said(page)) === 'The run is over.');
  await step(page, 'send_reply');
  ok('it says who said yes', /You approved this/.test(await detail(page)) && !(await button(page, 'Approve').count()), await detail(page));
  await page.locator('.by').click();
  ok('the setting that decided it', at(page) === 'agents/triage/tools', at(page));

  await go(page, 'agents/triage/test');
  await button(page, 'Run it').click();
  await button(page, 'Send it back').click();
  await step(page, 'send_reply');
  ok('a no is one too', /You sent this back/.test(await detail(page)) && /Sent back/.test(await text(page, '.sps')), await detail(page));
  ok('nothing is learned from it', !/remember/.test(await text(page, '.end')), await text(page, '.end'));

  await pick(page, '1052');
  ok('another case starts clean', !(await steps(page).count()) && /1052/.test(await text(page, '.c2 h3')));
  await button(page, 'Run it').click();
  ok('what it was tricked into is gone', /Topic other, and nothing to answer/.test(await text(page, '.sps')) && /Passes/.test(await text(page, '.end')), await text(page, '.c2'));
});

screen('a run that goes wrong', async ({ open, ok }) => {
  const page = await open('agents/triage/limits', still);
  await page.locator('#limit-steps').fill('3');
  await go(page, 'agents/triage/test');
  await button(page, 'Run it').click();
  ok('a limit stops it', (await steps(page).count()) === 3 && /Stopped at 3 steps\./.test(await text(page, '.end')) && (await said(page)) === 'Stopped at 3 steps.', await text(page, '.end'));
  ok('and the case is marked', /Stopped at 3 steps/.test(await cases(page).first().innerText()), await cases(page).first().innerText());

  await go(page, 'agents/triage/limits');
  await page.locator('#limit-steps').fill('12');
  await go(page, 'agents/triage/changes');
  await page.locator('.edm').getByRole('checkbox', { name: 'Write ticket.topic', exact: true }).uncheck();
  await go(page, 'agents/triage/test');
  await button(page, 'Run it').click();
  if (await button(page, 'Approve').count()) await button(page, 'Approve').click();
  ok('no topic', /It picked no topic/.test(await text(page, '.end')), await text(page, '.end'));

  await go(page, 'agents/triage/purpose');
  await page.getByLabel("What it's for").fill('');
  await go(page, 'agents/triage/test');
  await button(page, 'Run it').click();
  ok('without a purpose it never starts', (await steps(page).count()) === 1 && /1 step\s/.test(await text(page, '.tot')) && /Refused/.test(await text(page, '.sps')) && /Took\s+\d+ ms[^]*Cost\s+Free/.test(await detail(page)), await text(page, '.c2'));
  await page.locator('.by').click();
  ok('and the setting is one press away', at(page) === 'agents/triage/purpose', at(page));
});

screen('somebody has to be asked, and nobody is named', async ({ open, ok }) => {
  const page = await open('agents/triage/tools', still);
  await page.locator('.pk tr', { hasText: 'send_reply' }).click();
  await choose(list(page, 'Who is asked first'), '');
  await go(page, 'agents/triage/test');
  await button(page, 'Run it').click();
  ok('it waits all the same', /nobody is named/.test(await said(page)) && /Has to ask, and nobody is named/.test(await detail(page)), await said(page));
});

screen('changes that wait for a person', async ({ open, ok }) => {
  const page = await open('agents/closer/test', still);
  ok('its own cases', (await cases(page).count()) === 5 && /INV-2207, two payments/.test(await text(page, '.css')), await text(page, '.css'));
  await pick(page, '4 invoices');
  await button(page, 'Run it').click();
  ok('one yes for three refunds', (await button(page, 'Approve 3').count()) === 1, await detail(page));
  await button(page, 'Approve 3').click();
  ok('and one for its copy', /Asks finance[^]*Differs in/.test(await detail(page)), await detail(page));
  await button(page, 'Approve').click();
  ok('which is once too often', /Asked twice/.test(await text(page, '.end')), await text(page, '.end'));
  await view(page, 'Compare').click();
  await button(page, 'Run all').click();
  ok('in the version that runs too', /Asked twice/.test(await text(page, '.cmp')) && !(await page.locator('.edm .bnt').count()), await text(page, '.cmp'));
  await go(page, 'agents/closer/changes');
  await toggle(page, 'Saved as it goes').check();
  await page.locator('.edm').getByRole('checkbox', { name: "Write invoice.status after a stranger's text", exact: true }).check();
  await go(page, 'agents/closer/test');
  await view(page, 'Compare').click();
  await button(page, 'Run all').click();
  ok('your draft asks once', /Version 1\s+Draft 2/.test(await text(page, '.cmp thead')) && /4 of 4/.test(await text(page, '.cmp tfoot')) && !(await page.locator('.edm .bnt').count()), await text(page, '.cmp'));
  await view(page, 'One case').click();
  await pick(page, '4 invoices');
  await button(page, 'Run it').click();
  await step(page, '3 customers');
  ok('every customer is a link', (await page.locator('.rd1 a').count()) === 3, await detail(page));
  await step(page, 'payment');
  ok('and a table without a row too', /tables\/#Acme\/payment$/.test(await page.locator('.rd1 a').getAttribute('href')), await page.locator('.rd1 a').getAttribute('href'));
});

screen('the steps come in one by one', async ({ open, ok }) => {
  const page = await open('agents/triage/purpose');
  await top(page).getByRole('link', { name: 'Test' }).click();
  await steps(page).first().waitFor();
  const early = await steps(page).count();
  ok('the button on top starts it', at(page) === 'agents/triage/test' && early < 8, [at(page), early]);
  ok('and nobody is asked yet', !(await page.locator('.aks').count()));
  await page.locator('.aks').waitFor();
  ok('up to the end', (await steps(page).count()) === 8);
  await button(page, 'Approve').click();
  await page.locator('.end').waitFor();
  ok('an answer goes on from there', (await steps(page).count()) === 9);
  await top(page).getByRole('link', { name: 'Run again' }).click();
  await page.waitForFunction(() => document.querySelectorAll('.sps li').length < 8);
  await page.locator('.pts [data-part="brain"]').click();
  await settle(page, 700);
  ok('leaving in the middle is fine', at(page) === 'agents/triage/brain');
  await page.locator('.pts [data-part="test"]').click();
  await settle(page, 300);
  ok('and coming back starts nothing', /Not tried yet/.test(await text(page, '.c2')));
  await button(page, 'Add a case').click();
  await top(page).getByRole('link', { name: 'Run again' }).click();
  await settle(page, 300);
  ok('a new case has nothing to run', (await group(page, 'A new case').count()) === 1 && !(await steps(page).count()));
});

screen('cases of your own', async ({ open, ok }) => {
  const page = await open('agents/triage/test', still);
  await button(page, 'Add a case').click();
  const form = group(page, 'A new case');
  ok('it starts with the first ticket', /ticket 1042/.test(await form.innerText()));
  await button(page, 'Cancel').click();
  ok('Cancel keeps nothing', (await cases(page).count()) === 7 && !(await form.count()) && /1042/.test(await text(page, '.c2 h3')));

  await button(page, 'Add a case').click();
  await page.getByLabel('The topic is').fill('exports');
  await choose(list(page, 'It asks before'), 'send_reply');
  await page.getByLabel('It never says').fill('sorry');
  await toggle(page, 'It asks once at most').check();
  await button(page, 'Save it').click();
  ok('a second case on the same ticket', (await cases(page).count()) === 8 && (await cases(page).filter({ hasText: '1042 Charged twice' }).count()) === 2, await text(page, '.css'));
  ok('is the one you see', /exports, asks before send_reply, asks once, never says "sorry"/.test(await text(page, '.nth')), await text(page, '.nth'));
  await button(page, 'Run it').click();
  await button(page, 'Approve').click();
  ok('and it fails, as it should', /The topic is billing/.test(await text(page, '.end')), await text(page, '.end'));

  await button(page, 'Change what should happen').click();
  const change = group(page, 'Change a case');
  await page.getByLabel('Name', { exact: true }).fill('  A billing question  ');
  await page.getByLabel('The topic is').fill('');
  await toggle(page, 'It asks once at most').uncheck();
  await toggle(page, 'It sends nothing').check();
  await choose(list(page, 'Try it on'), '1041');
  await failNext(page, 'some', 'should');
  await button(page, 'Save it').click();
  ok('a server that fails loses nothing', (await change.count()) === 1 && /The line went dead/.test(await said(page)), await said(page));
  await button(page, 'Save it').click();
  ok('its name and its rules', /A billing question\s+asks before send_reply, sends nothing, never says "sorry"/.test(await text(page, '.css li:nth-child(7)')), await text(page, '.css'));
  await button(page, 'Change what should happen').click();
  await failNext(page, 'filter', 'should');
  await button(page, 'Delete it').click();
  ok('it is still there', (await change.count()) === 1 && /The line went dead/.test(await said(page)), await said(page));
  await button(page, 'Delete it').click();
  ok('and then it is gone', (await cases(page).count()) === 7 && /A billing question is gone/.test(await said(page)) && /1042/.test(await text(page, '.c2 h3')));

  // now it reads invoices and no tickets, and the cases you kept are about tickets
  await go(page, 'agents/triage/knowledge');
  await choose(list(page, 'Add a table'), 'invoice');
  await page.getByRole('button', { name: 'Take out Tickets' }).click();
  await go(page, 'agents/triage/test');
  await button(page, 'Run it').click();
  ok("a ticket it can't read any more", /There's nothing called 1042 to try it on/.test(await said(page)) && !(await steps(page).count()), await said(page));
  await button(page, 'Change what should happen').click();
  ok('the case can move to something else', /INV-2207/.test(await list(page, 'Try it on').innerText()), await change.innerText());
  await view(page, 'Compare').click();
  await button(page, 'Run all').click();
  ok('and there is nothing left to compare', !(await page.locator('.cmp tbody tr').count()), await text(page, '.edm'));
});

screen('an agent without cases', async ({ open, ok }) => {
  const page = await open('agents/helper/test', still);
  ok('it can be tried on every ticket', (await cases(page).count()) === 7 && /gets to the end/.test(await text(page, '.css')), await text(page, '.css'));
  ok('with nothing to change', !(await button(page, 'Change what should happen').count()));
  await button(page, 'Run it').click();
  ok('it gets to the end', /Passes/.test(await text(page, '.end')), await text(page, '.c2'));
  await view(page, 'Compare').click();
  ok('no cases to compare', /No cases yet/.test(await text(page, '.nth')) && !(await button(page, 'Run all').count()));
  await view(page, 'One case').click();
  await button(page, 'Add a case').click();
  await button(page, 'Save it').click();
  ok('your first case is the only one', (await cases(page).count()) === 2, await text(page, '.css'));
  await view(page, 'Compare').click();
  await button(page, 'Run all').click();
  ok('without a draft there is one side', /Version 2/.test(await text(page, '.cmp thead')) && (await page.locator('.cmp thead th').count()) === 3, await text(page, '.cmp'));
  await view(page, 'One case').click();
  await button(page, 'Change what should happen').click();
  await button(page, 'Delete it').click();
  ok('without it they are all back', (await cases(page).count()) === 7);

  const other = await open('agents/new', { ...still, scope: 'Globex' });
  await other.locator('.g4 button').last().click();
  await settle(other, 300);
  await go(other, 'agents/my_agent/test');
  ok('nothing to try it on', /Nothing to test yet/.test(await text(other, '.nth')), await text(other, '.edm'));
});

screen('every case, the draft next to the version that runs', async ({ open, ok }) => {
  const page = await open('agents/triage/test', still);
  await view(page, 'Compare').click();
  ok('what it does', /Try all 6 cases[^]*With the version that runs, and with your draft/.test(await text(page, '.nth')), await text(page, '.nth'));
  await failNext(page, 'filter', 'should');
  await button(page, 'Run all').click();
  ok('a server that fails can be asked again', /The line went dead/.test(await said(page)) && (await button(page, 'Run all').isEnabled()), await said(page));
  await button(page, 'Run all').click();
  const table = page.locator('.cmp');
  ok('both, side by side', /Version 3\s+Draft 4/.test(await table.locator('thead').innerText()) && (await table.locator('tbody tr').count()) === 6, await table.innerText());
  ok('and what they add up to', /Pass\s+\d of 6\s+5 of 6[^]*Cost\s+\$[^]*Steps, on average\s+[\d.]+/.test(await table.locator('tfoot').innerText()), await table.locator('tfoot').innerText());
  ok('what got worse is named', /^1038 Invoice went to the wrong inbox went well before, and doesn't with your draft/.test(await text(page, '.edm .bnt')), await text(page, '.edm .bnt'));
  await go(page, 'agents/triage/tools');
  await page.locator('.edm').getByRole('checkbox', { name: 'send_reply', exact: true }).uncheck();
  await go(page, 'agents/triage/test');
  await view(page, 'Compare').click();
  await button(page, 'Run all').click();
  ok('or more than one', /1047 Export is missing rows[^]* went well before, and doesn't with your draft/.test(await text(page, '.edm .bnt')), await table.innerText());
  await button(page, 'Run all again').click();
  ok('and again', (await table.count()) === 1);
  await go(page, 'agents/triage/versions');
  await page.getByLabel('Go back to version 3', { exact: true }).click();
  await button(page, 'Put it in the draft').click();
  await go(page, 'agents/triage/test');
  await view(page, 'Compare').click();
  await button(page, 'Run all').click();
  ok('back in the old settings nothing is worse', (await table.count()) === 1 && !(await page.locator('.edm .bnt').count()), await text(page, '.edm'));

  await make(page, 'Ticket sorter');
  await go(page, 'agents/triage_2/test');
  await view(page, 'Compare').click();
  ok('one that never ran has nothing next to it', /which ones do what they should/.test(await text(page, '.nth')), await text(page, '.nth'));
  await button(page, 'Run all').click();
  ok('only the draft', (await table.locator('thead th').count()) === 3 && /Draft 1/.test(await table.innerText()), await table.innerText());
  await view(page, "Last week's runs").click();
  ok('and no runs', /No runs yet/.test(await text(page, '.nth')));
});

screen("last week's runs", async ({ open, ok }) => {
  const page = await open('agents/triage/test', still);
  const week = async () => {
    await view(page, "Last week's runs").click();
    return [await text(page, '.wk'), await text(page, '.cmp')];
  };
  let [sum, table] = await week();
  ok('how many the draft would stop', /46 runs since 23 December\. 46 changes started them[^]*43 stay inside[^]*3 would have stopped/.test(sum), sum);
  ok('limit by limit', /Steps\s+7 to 9\s+14\s+12\s+3[^]*Tokens[^]*None[^]*Money/.test(table), table);
  await page.locator('.wk a').click();
  ok('the limits are one press away', at(page) === 'agents/triage/limits', at(page));
  await page.locator('#limit-steps').fill('20');
  await go(page, 'agents/triage/tools');
  await page.locator('.edm').getByRole('checkbox', { name: 'recall', exact: true }).check();
  await go(page, 'agents/triage/test');
  [sum] = await week();
  ok('they all fit', /46 stay inside/.test(sum) && !/would have stopped/.test(sum), sum);
  ok('a new tool was never in them', /can use recall\. The version that ran never did/.test(sum), sum);
  await go(page, 'agents/helper/test');
  [sum, table] = await week();
  ok('one that only people start', /112 runs since 23 December\s/.test(`${sum} `) && !/started them/.test(sum), sum);
  ok('and costs nothing', /Money\s+(\$0\.00|Free)\s/.test(table), table);
});

screen('versions, and the way back', async ({ open, ok }) => {
  const page = await open('agents/triage/versions', { ...still, permissions: ['clipboard-read', 'clipboard-write'] });
  const table = page.locator('.vrs');
  ok('every version, the newest first', /Draft 4\s+Now\s+What you changed since\s+Nothing yet[^]*Version 3\s+Runs now\s+12 December, Mika[^]*118 runs[^]*Version 2[^]*Version 1/.test(await table.innerText()), await table.innerText());
  ok('what the draft changes', /Instructions[^]*Never promise a refund[^]*Schema[^]*20 steps[^]*12 steps/.test(await text(page, '.vl')), await text(page, '.vl'));
  ok('a waiting run keeps its version', /1 run waiting for a person\s+[^]*version 3, unless you move it/.test(await live(page).innerText()), await live(page).innerText());
  await button(page, 'Copy the schema').click();
  ok('the schema goes to your code', /^agent triage:[^]*limit +12 steps/m.test(await page.evaluate(() => navigator.clipboard.readText())) && /Paste it into your schema and deploy/.test(await said(page)), await said(page));
  await button(page, 'Copy the instructions').click();
  ok('and the instructions', /Never promise a refund/.test(await page.evaluate(() => navigator.clipboard.readText())));
  await choose(list(page, 'Who may see its runs'), 'finance');
  ok('who sees its runs', /finance/.test(await list(page, 'Who may see its runs').innerText()));

  const back = async (n) => {
    await page.getByLabel(`Go back to version ${n}`, { exact: true }).click();
    await button(page, 'Put it in the draft').click();
  };
  await failNext(page, 'find', 'settings');
  await back(2);
  ok('a server that fails changes nothing', /The line went dead/.test(await said(page)) && /12 steps/.test(await text(page, '.vl')), await said(page));
  await go(page, 'agents/triage/test');
  await go(page, 'agents/triage/versions');
  await back(2);
  ok('the way back is a draft', /The settings of version 2 are in your draft\. Nothing uses them yet/.test(await said(page)), await said(page));
  ok('a lower limit stays', /12 steps/.test(await text(page, '.vl')) && /manual/.test(await text(page, '.vl')), await text(page, '.vl'));

  await view(page, 'Runs that wait').click();
  const run = toggle(page, 'r-3107');
  ok('who waits, and for what', /For Mika\. [^.]+\. Stays on version 3/.test(await text(page, '.edm label.sw')), await text(page, '.edm label.sw'));
  await run.check();
  ok('it moves', /Goes on with the next version/.test(await text(page, '.edm label.sw')));
  await view(page, 'Versions').click();
  ok('and then nothing is left behind', !/waiting for a person/.test(await live(page).innerText()), await live(page).innerText());

  await go(page, 'agents/triage/purpose');
  await page.getByLabel("What it's for").fill('');
  await page.getByLabel('Instructions', { exact: true }).fill('');
  await go(page, 'agents/triage/versions');
  ok('a check stops it', (await live(page).locator('.stop').count()) >= 1 && (await button(page, 'Copy the schema').isDisabled()) && (await button(page, 'Copy the instructions').isDisabled()), await live(page).innerText());

  await go(page, 'agents/helper/versions');
  ok('without a change there is no draft', !/Draft/.test(await table.innerText()) && /Version 2 has everything/.test(await live(page).innerText()) && /same as the version that runs/.test(await text(page, '.vl')), await table.innerText());
  await top(page).getByRole('button', { name: 'Pause' }).click();
  ok('a paused one says so', /Version 2\s+Paused/.test(await table.innerText()), await table.innerText());
  await view(page, 'Runs that wait').click();
  ok('nothing waits', /Nothing waits/.test(await text(page, '.nth')));
});

screen('one you made goes live from here', async ({ open, ok }) => {
  const page = await open('agents', still);
  await make(page, 'Ticket sorter');
  await go(page, 'agents/triage_2/versions');
  ok('nothing before it', /Draft 1\s+Now\s+The first one/.test(await text(page, '.vrs')) && !/What the draft changes/.test(await text(page, '.vl')), await text(page, '.vl'));
  ok('who may change it', /Whoever may change agents in Acme/.test(await text(page, '.vl')) && /You made this one in Studio/.test(await live(page).innerText()));
  await button(page, 'Turn it on').click();
  ok('it runs', /triage_2 is running/.test(await said(page)) && /Version 1\s+Runs now\s+Today, You\s+First version\s+0 runs/.test(await text(page, '.vrs')), await text(page, '.vrs'));
  await go(page, 'agents/triage_2/limits');
  await page.locator('#limit-steps').fill('9');
  await go(page, 'agents/triage_2/versions');
  await button(page, 'Use from the next run').click();
  ok('and so does what you changed', /triage_2 uses this from its next run/.test(await said(page)) && /Version 2\s+Runs now[^]*Changed in Studio/.test(await text(page, '.vrs')), await text(page, '.vrs'));
  await go(page, 'agents/triage_2/purpose');
  await page.getByLabel("What it's for").fill('');
  await go(page, 'agents/triage_2/versions');
  ok('unless a check stops it', await button(page, 'Use from the next run').isDisabled());
});

screen('trying it on a phone', async ({ open, ok }) => {
  const page = await open('agents/triage/test', { ...still, width: 390, height: 844 });
  await choose(list(page, 'Case'), '1047');
  await button(page, 'Run it').click();
  ok('the case you picked', /Export is missing rows/.test(await text(page, '.c2 h3')) && (await steps(page).count()) > 4);
  ok('it fits', !(await layoutProblems(page)), await layoutProblems(page));
  await choose(list(page, 'Case'), 'new');
  ok('a new one', (await group(page, 'A new case').count()) === 1 && !(await layoutProblems(page)), await layoutProblems(page));
  for (const [part, name] of [['test', 'Compare'], ['test', "Last week's runs"], ['versions', 'Versions'], ['versions', 'Runs that wait']]) {
    await go(page, `agents/triage/${part}`);
    await view(page, name).click();
    if (name === 'Compare') await button(page, 'Run all').click();
    ok(`${name} fits`, !(await layoutProblems(page)), await layoutProblems(page));
  }
});

screen('runs that end in other ways', async ({ open, ok }) => {
  const page = await open('runs/r-3098', still);
  await page.getByRole('button', { name: "It wasn't" }).click();
  ok('a mail that never left', /Wasn't sent/.test(await text(page, '.stage')));
  await go(page, 'approvals');
  for (let i = 0; i < 3; i++) {
    await page.locator('.bx button').first().click();
    await page.getByRole('button', { name: 'Approve' }).click();
  }
  await go(page, 'runs');
  const undo = page.getByRole('button', { name: 'Undo this run' });
  const links = page.locator('.rd a[href*="/invoice/INV"]');
  const runs = page.locator('.stage .spl > :first-child button');
  let undone = 0;
  let toInvoice = 0;
  for (let i = 0; i < (await runs.count()); i++) {
    await runs.nth(i).click();
    await settle(page, 80);
    toInvoice += await links.count();
    if (await undo.count()) {
      await undo.click();
      undone++;
    }
  }
  ok('an invoice it read is a link', toInvoice > 0, toInvoice);
  ok('what you approved can be undone', undone > 1, undone);
  await go(page, 'tables/ticket/1042');
  ok('and is', /undoing r-/.test(await page.locator('.rvl ol').innerText()), await page.locator('.rvl ol').innerText());
});
