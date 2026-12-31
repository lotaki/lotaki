// The Jobs page: what runs by itself, when it runs next, and how it went.
import { at, choose, failNext, go, group, lineProblems, said, screens, settle, still, text, twice } from './help.mjs';

const screen = screens();
// here somebody else looks after the server
const theirs = screens('example');

const panel = (page) => page.locator('.dtl');
const words = (page) => panel(page).innerText();
const list = (page) => page.locator('.spt .bx');
const press = (page, name) => page.getByRole('button', { name, exact: true }).click();
const save = (page) => page.getByRole('button', { name: 'Turn it on' });
const under = (page) => text(page, '.dtl .ft p');

screen('what runs, and what starts next', async ({ open, ok }) => {
  const page = await open('jobs', still);
  ok('one that needs you comes first', /^sync_crm\s*A change to a customer\s*Stopped/.test((await list(page).innerText()).trim()), await list(page).innerText());
  const all = await list(page).innerText();
  for (const [what, line] of [
    ['an interval', /exchange_rates\s*Every 15 minutes\s*In 5 minutes/],
    ['cron in words', /weekly_numbers\s*At 07:30 on Mondays\s*In 6 days/],
    ['another time zone is said', /rank_customers\s*At 02:00 every day, UTC\s*Running/],
    ['one that is paused', /clear_drafts[^]*Paused/],
    ['one that is behind', /embed_tickets[^]*once it's been quiet for 30 seconds\s*4 behind/],
    ['and one that is not', /send_receipt\s*A new invoice\s*Up to date/],
  ])
    ok(what, line.test(all), all);
  const next = await words(page);
  ok('what went wrong', /Needs a look\s*sync_crm\s*The CRM answered 422[^]*embed_tickets\s*The text is too long/.test(next), next);
  ok('the next one first', /What starts next\s*exchange_rates[^]*rank_customers[^]*send_reminder\s*Once, for INV-2207[^]*Tomorrow at 09:00/.test(next), next);
  ok('a paused one is not in there', !/clear_drafts/.test(next));
  const menu = page.getByRole('navigation', { name: 'Studio' }).getByRole('link', { name: /^Jobs/ });
  ok('the menu says one waits', /1/.test(await menu.innerText()));
  await panel(page).getByRole('link', { name: /^send_reminder/ }).click();
  ok('it opens from there', at(page) === 'jobs/planned/p-31' && /^send_reminder/.test(await words(page)));
  ok('with the others that are planned', /find_late_invoices\s*Sat,? 2 January at 12:00/.test(await list(page).innerText()), await list(page).innerText());

  await page.getByRole('button', { name: /^Runs/ }).click();
  ok('another list closes it', at(page) === 'jobs' && /What starts next/.test(await words(page)));
  await page.getByRole('searchbox', { name: 'Find a job or a run' }).fill('skipped');
  ok('found by how it went', (await list(page).getByRole('button').count()) === 1);
  await list(page).getByRole('button').click();
  ok('a turn that was skipped', /Would have started[^]*17:20/.test(await words(page)) || /Skipped, j-427/.test(await words(page)), await words(page));
  ok('says why', /The run before it wasn't finished/.test(await words(page)) && !/Took/.test(await words(page)));
  await page.getByRole('searchbox', { name: 'Find a job or a run' }).fill('zzz');
  ok('nothing found', /Nothing here matches “zzz”/.test(await text(page, '.spt')));
  await page.getByRole('searchbox', { name: 'Find a job or a run' }).fill('');
  for (const [where, title] of [['jobs/jobs/nope', /There's no nope here/], ['jobs/runs/nope', /no nope here/], ['jobs/planned/nope', /no nope here/], ['jobs/odd', /There's no odd here/]]) {
    await go(page, where);
    ok(`${where} is not there`, title.test(await text(page, '.nth')), await text(page, '.nth'));
  }
  ok('no line is off', !(await lineProblems(page)).length, await lineProblems(page));
});

screen('one job', async ({ open, ok }) => {
  const page = await open('jobs/jobs/chase_invoices', still);
  const all = await words(page);
  ok('when', /Starts\s*At 09:00 on weekdays\s*0 9 \* \* 1-5\s*in Europe\/Berlin/.test(all), all);
  ok('what it may do', /find_late_invoices\s*One transaction[^]*invoice\.status[^]*job\/chase_invoices[^]*Once for each tenant\s*Comes from\s*Your code/.test(all), all);
  ok('one at a time', /If the last run is still going\s*It skips that turn/.test(all));
  ok('the next five', (await page.getByRole('list', { name: 'The next times' }).locator('li').count()) === 5 && /Tomorrow at 09:00\s*In 14 hours/.test(all));
  ok('what it did', /Today at 09:00\s*At 09:00 on weekdays\s*240 ms\s*Done/.test(all), all);
  ok('it is not yours to change', !(await panel(page).getByRole('button', { name: /^(Change|Delete)/ }).count()));

  await press(page, 'Pause chase_invoices');
  ok('paused', /chase_invoices is paused/.test(await said(page)) && /Paused\. Its turns are skipped/.test(await under(page)) && /Once it carries on/.test(await words(page)));
  await press(page, 'Carry on chase_invoices');
  ok('and on again', /runs again at its times/.test(await said(page)) && /Starts in 14 hours/.test(await under(page)), await under(page));
  // what the page draws again while you go to the button isn't the server
  await page.getByRole('button', { name: 'Run chase_invoices now' }).hover();
  await settle(page, 60);
  await failNext(page, 'find', 'actsAs');
  await press(page, 'Run chase_invoices now');
  ok('it can fail', at(page) === 'jobs/jobs/chase_invoices' && /The line went dead/.test(await said(page)), await said(page));
  // clicking twice before the server has answered is one run
  await twice(page.getByRole('button', { name: 'Run chase_invoices now' }));
  await settle(page, 60);
  ok('run by hand', at(page) === 'jobs/runs/j-432' && /You started it/.test(await words(page)), at(page));
  await page.getByRole('link', { name: 'Open chase_invoices' }).click();
  ok('and only once', (await panel(page).getByRole('link', { name: /^Just now|Today at 19:00/ }).count()) === 1, await words(page));
  ok('three runs are a small chart', (await page.getByRole('img', { name: '3 of the last 3 worked' }).count()) === 1);
  await panel(page).getByRole('link', { name: 'Yesterday at 09:00' }).click();
  ok('a run opens from it', at(page) === 'jobs/runs/j-398');

  await go(page, 'jobs/jobs/rank_customers');
  ok('not while it runs', await page.getByRole('button', { name: 'Run rank_customers now' }).isDisabled());
  await go(page, 'jobs/jobs/embed_tickets');
  const follows = await words(page);
  ok('one that follows changes', /It sets that change aside and goes on\s*Place in the log\s*4 changes behind/.test(follows) && /4 changes to go/.test(follows) && !/^Next$/m.test(follows), follows);
  await press(page, 'Pause embed_tickets');
  ok('it keeps its place', /It keeps its place in the log/.test(await under(page)));
  await press(page, 'Carry on embed_tickets');
  ok('and carries on from there', /carries on from where it was/.test(await said(page)));
  await go(page, 'jobs/jobs/send_receipt');
  ok('up to date', /It has seen every change/.test(await under(page)) && /Writes\s*Nothing/.test(await words(page)));
});

screen('a change that keeps failing', async ({ open, ok }) => {
  const page = await open('jobs/jobs/sync_crm', still);
  ok('it stopped there', /Behind it: 2 changes/.test(await words(page)) && /once that change works, or once you set it aside/.test(await under(page)), await words(page));
  await page.getByRole('link', { name: 'Look at it' }).click();
  const run = await words(page);
  ok('every try', at(page) === 'jobs/runs/j-418' && (run.match(/unknown plan “Team”/g) ?? []).length === 6 && /12 s later/.test(run), run);
  ok('and the log', /Sending Contoso to the CRM[^]*Try 5: the CRM answered 422\. Stopping here/.test(run));
  ok('what started it', /A change to Contoso\s*Mika made it[^]*Place in the log\s*48,178/.test(run), run);
  await press(page, 'Try it again');
  ok('it goes on', /It worked this time\. sync_crm goes on/.test(await said(page)) && /It worked this time/.test(await words(page)));
  await page.getByRole('link', { name: 'Open sync_crm' }).click();
  ok('with the ones behind it', /A change to Alpine Foods[^]*A change to Northwind[^]*A change to Contoso/.test(await words(page)) && !/Stopped/.test(await list(page).innerText()));

  const other = await open('jobs/runs/j-418', still);
  await press(other, 'Set it aside');
  ok('or it goes on without it', /That one is set aside\. sync_crm goes on/.test(await said(other)) && /the job went on without it/.test(await under(other)));
  await press(other, 'Try it again');
  ok('which you can still try', /^It worked this time/.test(await said(other)));

  // a paused one leaves what waits, and says so
  const paused = await open('jobs/jobs/sync_crm', still);
  await press(paused, 'Pause sync_crm');
  await go(paused, 'jobs/runs/j-418');
  await press(paused, 'Set it aside');
  ok('not while it is paused', /The rest waits until you let sync_crm carry on/.test(await said(paused)), await said(paused));
  await go(paused, 'jobs/jobs/sync_crm');
  ok('they are still behind it', /2 changes behind/.test(await words(paused)) && !/Northwind/.test(await words(paused)), await words(paused));
  await press(paused, 'Carry on sync_crm');
  ok('until it carries on', /0 changes behind/.test(await words(paused)) && /Northwind/.test(await words(paused)), await words(paused));
});

screen('one run', async ({ open, ok }) => {
  const page = await open('jobs/runs/j-415', still);
  const run = await words(page);
  ok('what it changed', /What it changed[^]*INV-22\d\d\s*status\s*Open\s*Overdue/.test(run), run);
  ok('the log has the time there', /09:00:00\s*Looking at 13 open invoices/.test(run), run);
  ok('and how it went', /How it went\s*1 invoice is overdue/.test(run) && /It's done/.test(await under(page)));
  await panel(page).getByRole('link', { name: /^INV-/ }).click();
  ok('to the row', /^tables\/invoice\/INV-/.test(at(page)), at(page));

  await go(page, 'jobs/runs/j-377');
  ok('not again while another one goes on', await page.getByRole('button', { name: 'Try it again' }).isDisabled());
  await go(page, 'jobs/runs/j-430');
  ok('one that runs', /Took\s*4 min 0 s so far/.test(await words(page)) && /nothing this try wrote is kept/.test(await under(page)), await words(page));
  await press(page, 'Stop it');
  ok('is stopped', /rank_customers is stopped/.test(await said(page)) && /It's over/.test(await under(page)) && /You stopped it/.test(await words(page)));
  await go(page, 'jobs/runs/j-431');
  ok('one that tries again', /Try 2 starts in 40 seconds/.test(await under(page)) && /Took\s*Not over yet/.test(await words(page)), await under(page));
  await press(page, 'Stop it');
  ok('is set aside', /Stopped, and set aside/.test(await said(page)) && /on the list of failed ones/.test(await under(page)));
  await go(page, 'jobs/runs/j-425');
  ok('one a clock started that went well at last', /Tries\s*The service with the rates didn't answer[^]*It worked\s*2\.5 s later/.test(await words(page)) && !/same ID/.test(await words(page)), await words(page));
  await go(page, 'jobs/runs/j-404');
  await panel(page).getByRole('link', { name: 'r-3098' }).click();
  ok('to the run of the agent that made the change', at(page) === 'runs/r-3098', at(page));
  await go(page, 'jobs/runs/j-381');
  ok('one that was planned', /Planned for 26 December by Jo/.test(await words(page)) && !(await page.getByRole('link', { name: /^Open / }).count()), await words(page));
});

screen('a schedule of your own', async ({ open, ok }) => {
  const page = await open('jobs', still);
  await page.getByRole('link', { name: 'New schedule' }).click();
  ok('a page of its own', at(page) === 'jobs/jobs/new');
  ok('no line is off in the times', !(await lineProblems(page)).length, await lineProblems(page));
  ok('it needs a name', await save(page).isDisabled());
  const name = page.getByLabel('Name', { exact: true });
  const cron = page.getByLabel('Times, as cron');
  await name.fill('new');
  ok('not that one', await save(page).isDisabled());
  await name.fill('Late ones!');
  ok('the way it will be called', /It'll be called late_ones\./.test(await words(page)));
  await cron.fill('0 25 * * *');
  ok('says what is wrong', /The hour goes from 0 to 23, and 25 isn't in there/.test(await under(page)) && (await save(page).isDisabled()) && (await cron.getAttribute('aria-invalid')) === 'true');
  await cron.fill('0 6');
  ok('no parts to show', /·\s*minute/.test(await words(page)));
  await press(page, 'At 07:00 on Mondays');
  ok('one to begin with', (await cron.inputValue()) === '0 7 * * 1' && /At 07:00 on Mondays\./.test(await under(page)) && /7\s*hour/.test(await words(page)));
  const next = page.getByRole('list', { name: 'The next times' });
  ok('and when that is', /Mon,? 4 January at 07:00\s*In 6 days/.test(await next.innerText()), await next.innerText());
  await choose(page.getByRole('button', { name: /^Time zone/ }), 'Asia/Tokyo');
  ok('over there', /In 5 days/.test(await next.innerText()), await next.innerText());
  await page.getByLabel('Start even if').check();
  await choose(page.getByRole('button', { name: /^What to run/ }), 'forget_old_drafts');
  await save(page).click();
  ok('it is on', at(page) === 'jobs/jobs/late_ones' && /late_ones is on/.test(await said(page)), at(page));
  const made = await words(page);
  ok('and yours', /Made in Studio/.test(made) && /It starts anyway/.test(made) && /in Asia\/Tokyo/.test(made) && /It hasn't run yet/.test(made), made);

  await press(page, 'Change late_ones');
  ok('it starts with what it is', (await cron.inputValue()) === '0 7 * * 1');
  await press(page, 'Cancel');
  ok('nothing changed', /Made in Studio/.test(await words(page)));
  await press(page, 'Change late_ones');
  await press(page, 'Every so often');
  await page.getByLabel('Every', { exact: true }).fill('0');
  ok('a whole number', /Every how many\?/.test(await under(page)) && (await page.getByRole('button', { name: 'Save' }).isDisabled()));
  await page.getByLabel('Every', { exact: true }).fill('2');
  await choose(page.getByRole('button', { name: /^Unit/ }), 'hour');
  ok('counted from now', /Today at 21:00\s*In 2 hours/.test(await next.innerText()), await next.innerText());
  await name.fill('sync_crm');
  await press(page, 'Save');
  ok('not a name that is taken', /There's a job called sync_crm already/.test(await said(page)) && (await name.inputValue()) === 'sync_crm');
  await name.fill('every_two');
  await press(page, 'Save');
  ok('changed', at(page) === 'jobs/jobs/every_two' && /Every 2 hours/.test(await words(page)) && !/late_ones/.test(await list(page).innerText()), at(page));
  await press(page, 'Change every_two');
  ok('an interval starts with what it is', (await page.getByLabel('Every', { exact: true }).inputValue()) === '2');
  await press(page, 'Cancel');

  const gone = async () => {
    await page.locator('.dtl .cfm summary').click();
    await press(page, 'Delete it');
  };
  await failNext(page, 'filter', 'actsAs');
  await gone();
  ok('deleting it can fail', at(page) === 'jobs/jobs/every_two' && /The line went dead/.test(await said(page)), await said(page));
  await press(page, 'Delete it');
  ok('gone', at(page) === 'jobs' && !/every_two/.test(await list(page).innerText()));
  await page.getByRole('link', { name: 'New schedule' }).click();
  await press(page, 'Cancel');
  ok('or never made', at(page) === 'jobs');
});

screen('one run that is planned', async ({ open, ok }) => {
  const page = await open('jobs', still);
  await page.getByRole('link', { name: 'Plan one run' }).click();
  const moment = page.getByLabel('Day and time');
  const plan = page.getByRole('button', { name: 'Plan it' });
  ok('an hour from now', (await moment.inputValue()) === '2026-12-29T20:00' && /Starts today at 20:00, in 1 hour\./.test(await under(page)), await under(page));
  await moment.fill('');
  ok('it needs a moment', /Pick a day and a time/.test(await under(page)) && (await plan.isDisabled()));
  await moment.fill('2026-12-29T18:59');
  ok('one that is still to come', /over already/.test(await under(page)) && (await plan.isDisabled()));
  await moment.fill('2027-01-04T06:00');
  await choose(page.getByRole('button', { name: /^What to run/ }), 'send_reminder');
  ok('and what it is for', /Type which invoice it's for/.test(await under(page)) && (await plan.isDisabled()));
  await page.getByLabel('Which invoice').fill('INV-2271');
  await choose(page.getByRole('button', { name: /^Time zone/ }), 'UTC');
  ok('the time there', /Starts Mon,? 4 January at 06:00, in 6 days/.test(await under(page)), await under(page));
  await failNext(page, 'find', 'outside');
  await plan.click();
  ok('it can fail', at(page) === 'jobs/planned/new' && /The line went dead/.test(await said(page)), await said(page));
  // clicking twice before the server has answered plans it once
  await twice(plan);
  await settle(page, 60);
  ok('it is planned', at(page) === 'jobs/planned/p-33' && /For\s*INV-2271[^]*Planned by\s*You, today at 18:00/.test(await words(page)), await words(page));
  const move = page.getByRole('button', { name: 'Move it' });
  ok('nothing to move yet', (await move.isDisabled()) && /Starts in 6 days/.test(await under(page)));
  await moment.fill('2026-12-01T06:00');
  ok('not to the past', (await move.isDisabled()) && /over already/.test(await under(page)));
  await moment.fill('2026-12-30T06:00');
  ok('what it would be', /It'd start tomorrow at 06:00, in 12 hours/.test(await under(page)));
  await move.click();
  ok('moved', /send_reminder starts tomorrow at 06:00/.test(await said(page)) && (await move.isDisabled()));
  // when the moment changes on the server, that's the one you see, and not what you were typing
  await moment.fill('2026-12-30T07:00');
  await moment.evaluate((e) => {
    e.form.requestSubmit();
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(e, '2026-12-31T08:00');
    e.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await settle(page, 200);
  ok('it follows the server', (await moment.inputValue()) === '2026-12-30T07:00' && (await move.isDisabled()), await moment.inputValue());
  await page.locator('.dtl .cfm summary').click();
  await failNext(page, 'filter', 'made');
  await press(page, 'Cancel it');
  ok('cancelling can fail', at(page) === 'jobs/planned/p-33', await said(page));
  await press(page, 'Cancel it');
  ok('it never starts', at(page) === 'jobs' && /send_reminder won't start/.test(await said(page)));
  await go(page, 'jobs/planned/p-32');
  ok('one without an input', /^find_late_invoices/.test(await words(page)) && !/^For$/m.test(await words(page)));
  await go(page, 'jobs/planned/new');
  await press(page, 'Cancel');
  ok('or never planned', at(page) === 'jobs');
});

screen('in a branch, and in other tenants', async ({ open, ok }) => {
  const page = await open('jobs', { ...still, scope: 'Acme@new-pricing' });
  ok('a changed row starts nothing', /Changed rows start nothing yet/.test(await text(page, '.vw')));
  // the buttons are there with the heading, and don't wait for the answer
  await go(page, 'keys');
  await page.evaluate(() => {
    window.bare = 0;
    new MutationObserver(() => {
      const heading = document.querySelector('.vw .hd1:not(.wait *)');
      if (heading?.textContent.startsWith('Jobs.') && !heading.querySelector('.btn')) window.bare++;
    }).observe(document.querySelector('.stage'), { childList: true, subtree: true });
  });
  await go(page, 'jobs');
  ok('never a heading without its buttons', (await page.locator('.hd1 .btn').count()) === 2 && !(await page.evaluate(() => window.bare)));
  const globex = await open('jobs/jobs/new', { ...still, scope: 'Globex' });
  ok('nothing to run', /There's no new here/.test(await text(globex, '.nth')) && !(await globex.getByRole('link', { name: 'New schedule' }).count()));
  await go(globex, 'jobs/planned/new');
  ok('nor to plan', /There's no new here/.test(await text(globex, '.nth')));
  await go(globex, 'jobs');
  ok('and it says so', /Nothing runs by itself yet/.test(await text(globex, '.nth')));
  for (const [name, says] of [[/^Jobs/, /Nothing runs by itself here yet/], [/^Planned/, /Nothing is planned/], [/^Runs/, /Nothing ran yet/]]) {
    await group(globex, 'What to look at').getByRole('button', { name }).click();
    ok(String(name), says.test(await text(globex, '.spt')));
  }
  const phone = await open('jobs/jobs/chase_invoices', { ...still, width: 390, height: 844 });
  await phone.getByRole('link', { name: 'Every job' }).click();
  await settle(phone);
  ok('back to the list on a phone', at(phone) === 'jobs' && (await list(phone).isVisible()));
});

theirs('a job for the whole server', async ({ open, ok }) => {
  const page = await open('jobs/jobs/exchange_rates', still);
  ok('is not yours', /it takes|takes the right called server/.test(await under(page)) && !(await panel(page).locator('.ft').getByRole('button').count()), await under(page));
  ok('and says so', /Once for the whole server/.test(await words(page)));
  await go(page, 'jobs/runs/j-429');
  ok('nor are its runs', !(await panel(page).locator('.ft').getByRole('button').count()));
  await go(page, 'jobs/jobs/chase_invoices');
  ok('the others are', (await panel(page).locator('.ft').getByRole('button').count()) === 2);
});
