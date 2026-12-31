// The People page: who has which role, what they can reach, and why.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import '../../scripts/read-edition.mjs';
import { active, at, choose, failNext, go, group, lineProblems, said, screens, settle, still, text } from './help.mjs';

const { exampleConnection } = await import('../../connections/example/index.ts');
const screen = screens();

const panel = (page) => page.locator('.dtl');
const list = (page, name = 'People') => group(page, name).getByRole('button');
const answer = (page) => page.locator('.ans').innerText();
/** Asks the question on somebody's page, and gives what it says. */
const ask = async (page, verb, table, key) => {
  const [does, where, which] = [0, 1, 2].map((i) => page.locator('.ask .slt').nth(i));
  await choose(does, verb);
  await choose(where, table);
  if (key) await choose(which, key);
  await settle(page, 60);
  return answer(page);
};
const reach = (page, table) => page.locator('.mtx tr', { hasText: table }).first().innerText();

screen('somebody and what decides what they may do', async ({ open, ok }) => {
  const page = await open('people', still);
  ok('nobody is open yet', /Nothing is open[^]*Pick somebody/.test(await text(page, '.nth')));
  ok('everybody is listed', (await list(page).count()) === 9);
  const link = page.getByRole('navigation', { name: 'Studio' }).getByRole('link', { name: /^People/ });
  ok('and the menu counts the same', /\b9$/.test((await link.innerText()).trim()), await link.innerText());
  ok('with their roles', /Sam\s*support_lead and support/.test(await list(page).nth(3).innerText()), await list(page).nth(3).innerText());
  ok('and who is from outside', /From outside/.test(await list(page).filter({ hasText: 'Noor' }).innerText()));
  await list(page).filter({ hasText: 'Sam' }).click();
  ok('it is in the address', at(page) === 'people/who/sam', at(page));
  ok('the answer is there at once', /^Yes\. Sam can see Tickets\./.test(await answer(page)), await answer(page));
  ok('with who gave the role, and until when', /They have that role from Mika, until 8 January\./.test(await answer(page)));
  const no = await ask(page, 'update', 'invoice');
  ok('a no says what is missing', /^No\. Sam can't change Invoices\.[^]*None of their roles[^]*invoice\.update/.test(no), no);
  ok('and who can', /Who else can\s*Jo\s*billing-run/.test(no), no);
  const nobody = await ask(page, 'delete', 'ticket');
  ok('some things nobody may', /Nobody may delete Tickets\.[^]*no role can/.test(nobody) && !/Who else/.test(nobody), nobody);
  ok('no line is off', !(await lineProblems(page)).length, await lineProblems(page));

  await page.locator('.ans a', { hasText: 'Jo' }).count();
  await ask(page, 'update', 'invoice');
  await page.locator('.ans a', { hasText: 'Jo' }).click();
  ok('a name goes to them', at(page) === 'people/who/jo' && /^Jo/.test(await panel(page).innerText()), at(page));
  await go(page, 'people/who/mika');
  const factor = await ask(page, 'insert', 'refund');
  ok('it can depend on a second factor', /^It depends\. Mika can, with a second factor\.[^]*second_factor within 15 minutes/.test(factor), factor);
  const team = await ask(page, 'read', 'ticket');
  ok('a team can be why', /Mika can see Tickets/.test(team), team);
  await go(page, 'people/who/you');
  ok('you are "you"', /May you …/.test(await panel(page).innerText()) && /You have that role from/.test(await answer(page)), await answer(page));
  await failNext(page, 'find', 'teams');
  await choose(page.locator('.ask .slt').first(), 'insert');
  await settle(page, 60);
  ok('no answer says so', /The line went dead/.test(await answer(page)), await answer(page));
  await failNext(page, 'flatMap', 'columns');
  await go(page, 'people/who/jo');
  ok('nor what they reach', /The line went dead/.test(await panel(page).locator('.rch').innerText()));
  await go(page, 'people/who/nobody');
  ok('somebody who is not there', /There's no one called nobody/.test(await text(page, '.nth')), await text(page, '.nth'));
});

screen('a role for one customer only', async ({ open, ok }) => {
  const page = await open('people/who/priya', still);
  ok('some rows', /^Partly\. Priya can see some of Tickets\.[^]*belongs to Northwind\./.test(await answer(page)), await answer(page));
  const theirs = await ask(page, 'read', 'ticket', '1042');
  ok('one of theirs', /^Yes\.[^]*and this does\./.test(theirs), theirs);
  const other = await ask(page, 'read', 'ticket', '1041');
  ok('and one that is not', /^No\.[^]*and this doesn't\./.test(other), other);
  const customer = await ask(page, 'read', 'customer', '14');
  ok('the customer too', /^Yes\. Priya can see Northwind/.test(customer), customer);
  ok('what they reach says so', /Some rows/.test(await reach(page, 'Tickets')) && /Every row/.test(await reach(page, 'Invoices')), [await reach(page, 'Tickets'), await reach(page, 'Invoices')]);
  await page.locator('.mtx .lk').first().click();
  ok('a table opens', /^tables\//.test(at(page)), at(page));
});

screen('giving a role and taking it away', async ({ open, ok }) => {
  const page = await open('people/who/web-app', still);
  const roles = () => page.locator('.rls').innerText();
  const button = page.getByRole('button', { name: 'Give a role' });
  await button.click();
  ok('it asks which one first', await page.locator('.pkr').isVisible());
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Cancel' }).click();
  ok('Cancel leaves it', await button.isVisible());
  await button.click();
  await page.locator('.pkr [data-value="auditor"]').click();
  const form = group(page, 'Give web-app a role');
  await choose(form.locator('.slt').nth(1), '14');
  await choose(form.locator('.slt').nth(2), '7');
  await form.getByRole('button', { name: 'Give it' }).click();
  ok('they have it, there and until then', /auditor\s*What belongs to Northwind\s*5 January\s*You/.test(await roles()), await roles());
  ok('it says so', /web-app has auditor now/.test(await said(page)));
  await button.click();
  await page.locator('.pkr [data-value="auditor"]').click();
  await choose(form.locator('.slt').nth(1), '14');
  await form.getByRole('button', { name: 'Give it' }).click();
  ok('not twice', /web-app has auditor there already/.test(await said(page)) && (await form.isVisible()), await said(page));
  await form.getByRole('button', { name: 'Cancel' }).click();
  await page.getByRole('button', { name: 'Take auditor from web-app' }).click();
  ok('it is gone', !/auditor/.test(await roles()) && /no longer has auditor\. It counts from the next request/.test(await said(page)));
  await page.locator('.said').getByRole('button', { name: 'Undo' }).click();
  ok('and back, the same as it was', /auditor\s*What belongs to Northwind\s*5 January/.test(await roles()), await roles());
  await page.getByRole('button', { name: 'Take auditor from web-app' }).click();
  await page.getByRole('button', { name: 'Take app from web-app' }).click();
  ok('without a role everything is closed', /No role yet, so everything is closed/.test(await panel(page).innerText()) && /Nothing at all/.test(await panel(page).innerText()));
  ok('the list says it', /No role yet/.test(await list(page).filter({ hasText: 'web-app' }).innerText()));

  await go(page, 'people/who/sam');
  await page.getByRole('link', { name: 'support comes from a team' }).click();
  ok('a role from a team leads there', at(page) === 'people/who/support-team', at(page));
  ok('which lists who is in it', /Who's in it\s*Mika\s*Jo\s*Sam/.test(await panel(page).innerText()));
  ok('and says what a role does here', /Everybody in the team gets/.test(await panel(page).innerText()));
  await page.locator('.rls .lk').click();
  ok('the role opens', at(page) === 'people/role/support', at(page));

  // yourself, as long as somebody else is left
  await go(page, 'people/who/mika');
  await page.getByRole('button', { name: 'Take administrator from Mika' }).click();
  await go(page, 'people/who/you');
  await page.getByRole('button', { name: 'Take administrator from You' }).click();
  ok('not the last administrator', /Acme always needs an administrator/.test(await said(page)), await said(page));
  await button.click();
  await page.locator('.pkr [data-value="billing"]').click();
  await group(page, 'Give You a role').getByRole('button', { name: 'Give it' }).click();
  ok('you have it', /You have billing now/.test(await said(page)), await said(page));
  await page.getByRole('button', { name: 'Take billing from You' }).click();
  ok('and no longer', /You no longer have billing/.test(await said(page)), await said(page));
  await page.locator('.said').getByRole('button', { name: 'Undo' }).click();
  ok('and again', /You have billing again/.test(await said(page)), await said(page));
});

screen('roles', async ({ open, ok }) => {
  const page = await open('people', still);
  const views = group(page, 'What to list').getByRole('button');
  await views.nth(1).click();
  ok('the other list, with nothing open', at(page) === 'people' && /Pick a role/.test(await text(page, '.nth')));
  ok('all of them', (await list(page, 'Roles').count()) === 7);
  await list(page, 'Roles').filter({ hasText: 'administrator' }).click();
  ok('one from the schema is only to read', /change it in your code/.test(await panel(page).innerText()) && !(await page.locator('.chk').count()));
  ok('what it includes', /It includes\s*support/.test(await panel(page).innerText()));
  await page.locator('.wls a', { hasText: 'support' }).click();
  ok('leads to that one', at(page) === 'people/role/support', at(page));
  await list(page, 'Roles').filter({ hasText: 'helpdesk' }).click();
  ok('one from outside says who made it', /Whoever runs this server made it/.test(await panel(page).innerText()));
  await go(page, 'people/role/nothing');
  ok('one that is not there', /There's no role called nothing/.test(await text(page, '.nth')));
  await views.nth(0).click();
  ok('the first list closes a role', at(page) === 'people', at(page));

  await go(page, 'people/role/auditor');
  const foot = page.locator('.dtl .ft');
  const cell = (name) => page.locator('.mtx').getByRole('button', { name, exact: true });
  ok('nothing to save yet', !(await page.getByRole('button', { name: 'Save it' }).count()));
  ok('some things nobody can give', (await page.locator('.mine [data-tip="You may not give this"]').count()) > 0);
  await cell('see Tickets').click();
  ok('it says who gains before you save', /Priya would get more\./.test(await foot.innerText()), await foot.innerText());
  await cell('see Invoices').click();
  ok('and who loses', /Priya would get more, and Priya would lose something\./.test(await foot.innerText()), await foot.innerText());
  await page.getByRole('button', { name: 'Put it back' }).click();
  ok('it goes back', (await cell('see Invoices').getAttribute('aria-pressed')) === 'true' && !(await page.getByRole('button', { name: 'Put it back' }).count()));
  await failNext(page, 'some', 'gives');
  await cell('see Tickets').click();
  ok('no answer says so', /The line went dead|get more/.test(await foot.innerText()), await foot.innerText());
  await failNext(page, 'some', 'gives');
  await page.getByRole('button', { name: 'Save it' }).click();
  ok('what you changed stays when saving fails', /The line went dead/.test(await said(page)) && (await cell('see Tickets').getAttribute('aria-pressed')) === 'true', await said(page));
  await page.getByRole('button', { name: 'Save it' }).click();
  ok('saved', /Saved auditor/.test(await said(page)) && /4 permissions/.test(await panel(page).innerText()));
  await page.getByRole('button', { name: 'Remove it' }).or(page.locator('.dtl .cfm summary')).first().click();
  ok('not while somebody has it', /Priya has it\. Take it away from them first/.test(await foot.innerText()), await foot.innerText());
  await page.keyboard.press('Escape');
});

screen('a role of your own', async ({ open, ok }) => {
  const page = await open('people', still);
  await page.getByRole('link', { name: 'New role' }).click();
  ok('a form', at(page) === 'people/role/new' && /A role does nothing until somebody has it/.test(await panel(page).innerText()));
  const save = page.getByRole('button', { name: 'Save it' });
  const name = page.getByLabel('Name');
  ok('it needs a name', await save.isDisabled());
  await name.fill('support');
  ok('one that is free', /There's a role called support already/.test(await panel(page).innerText()) && (await save.isDisabled()));
  await name.fill('new');
  ok('and "new" is the form', (await name.inputValue()) === '');
  await name.fill('night_shift');
  await page.locator('.mtx').getByRole('button', { name: 'see Tickets', exact: true }).click();
  await save.click();
  ok('it opens', at(page) === 'people/role/night_shift' && /night_shift is there\. Nobody has it yet/.test(await said(page)), at(page));
  ok('nobody has it', /Nobody yet\. You give it/.test(await panel(page).innerText()));
  ok('the list says so', /Nobody has it/.test(await list(page, 'Roles').last().innerText()));
  await page.locator('.mtx').getByRole('button', { name: 'see Invoices', exact: true }).click();
  ok('a change touches nobody', /Nobody would notice/.test(await page.locator('.dtl .ft').innerText()));
  await page.getByRole('button', { name: 'Put it back' }).click();
  await page.locator('.dtl .cfm summary').click();
  ok('removing asks once more', /nobody loses anything/.test(await page.locator('.dtl .ft').innerText()));
  await page.getByRole('button', { name: 'Remove it', exact: true }).last().click();
  ok('then it is gone', at(page) === 'people' && /night_shift is gone/.test(await said(page)), [at(page), await said(page)]);
});

screen('a company with 120 people', async ({ open, ok }) => {
  const page = await open('people', { ...still, scope: 'Umbra' });
  ok('all in the list', (await list(page).count()) === 122, await list(page).count());
  const field = page.locator('.spt input');
  await field.fill('person billing bauer');
  const some = await list(page).count();
  ok('every word narrows it', some > 0 && some < 10, some);
  await list(page).first().click();
  await field.fill('nobody has this name');
  ok('nothing found', /Nothing here matches “nobody has this name”/.test(await text(page, '.spt')));
  await page.getByRole('button', { name: /^Close / }).click();
  ok('closing what the search left out goes to the field', /Find/.test(await active(page)) || (await field.evaluate((e) => e === document.activeElement)));
  await field.fill('');
  await go(page, 'people/who/support-team');
  ok('a big team shows the first dozen', /and 68 more/.test(await panel(page).innerText()), (await panel(page).innerText()).slice(-300));
  ok('and who else can stays short', /and \d+ more/.test(await answer(page)));
  await go(page, 'people/role/auditor');
  await page.locator('.dtl .cfm summary').click();
  const foot = await page.locator('.dtl .ft').innerText();
  ok('three names are enough to say who has a role', /Dov Adler, Jun Adler and \d+ more have it\. Take it away/.test(foot), foot);
});

screen('a tenant with nobody else in it', async ({ open, ok }) => {
  const page = await open('people/who/you', { ...still, scope: 'Hooli' });
  ok('there is nothing to ask about', !(await page.locator('.ask').count()) && /Nothing at all/.test(await panel(page).innerText()));
  await page.getByRole('button', { name: 'Give a role' }).click();
  await page.keyboard.press('Escape');
  await group(page, 'Give You a role').locator('.slt').nth(1).click();
  ok('and nowhere but everywhere', (await page.locator('.pkr [data-value]').count()) === 1);
});

screen('people on a phone', async ({ open, ok }) => {
  const page = await open('people', { ...still, width: 390, height: 844 });
  ok('the list first', (await list(page).count()) === 9 && !(await page.locator('.nth').count()));
  await list(page).filter({ hasText: 'Jo' }).click();
  ok('then one', /^Jo/.test(await panel(page).innerText()) && !(await list(page).first().isVisible().catch(() => false)));
  await page.getByRole('button', { name: 'Everyone' }).or(page.getByRole('link', { name: 'Everyone' })).first().click();
  ok('and back', at(page) === 'people' && (await list(page).first().isVisible()), at(page));
});

test('the example server decides by itself who may give what', async () => {
  const connection = exampleConnection();
  const people = connection.open('people', 'Acme', '');
  const ask = (more) => people.why({ who: 'priya', verb: 'read', table: 'ticket', ...more });
  await assert.rejects(connection.open('people', 'Globex', '').list(), /access|open|may/i);
  await assert.rejects(people.reach('nobody'), /There's nobody called nobody in Acme/);
  await assert.rejects(people.rows('nothing'), /There's no table called nothing/);
  await assert.rejects(ask({ key: 'nothing' }), /There's no nothing in Tickets/);
  await assert.rejects(people.give('sam', 'helpdesk', {}), /You can't give helpdesk/);
  await assert.rejects(people.give('sam', 'nothing', {}), /You can't give nothing/);
  await assert.rejects(people.take(999), /don't have that role any more/);
  await assert.rejects(people.saveRole({ id: 'support', may: [] }, false), /isn't one of yours/);
  await assert.rejects(people.saveRole({ id: 'support', may: [] }, true), /already/);
  await assert.rejects(people.saveRole({ id: 'gone', may: [] }, false), /no role called gone/);
  await assert.rejects(people.saveRole({ id: 'Not A Name', may: [] }, true), /needs a name like/);
  await assert.rejects(people.saveRole({ id: '', may: [] }, true), /needs a name like/);
  await assert.rejects(people.tryRole({ id: 'auditor', may: ['ticket.delete'] }), /You can't give ticket\.delete/);
  await assert.rejects(people.removeRole('auditor'), /Somebody still has auditor/);

  await assert.rejects(people.give('you', 'administrator', {}), /You have administrator there already/);
  const mine = await people.why({ who: 'you', verb: 'insert', table: 'invoice' });
  assert.deepEqual([mine.is, mine.because[0].words], ['no', 'None of your roles has this permission.']);
  // the rows of a table without a title go by their keys
  const [{ key, name }] = await people.rows('payment');
  assert.equal(name, key);
  assert.equal((await people.why({ who: 'jo', verb: 'read', table: 'payment', key })).words, `Jo can see ${key}.`);

  // a program has no second factor to ask for
  await people.give('billing-run', 'administrator', {});
  const refund = { verb: 'insert', table: 'refund' };
  assert.equal((await people.why({ who: 'mika', ...refund })).is, 'depends');
  assert.equal((await people.why({ who: 'billing-run', ...refund })).is, 'yes');

  // somebody with a place in a table that has no way to it
  await people.give('web-app', 'administrator', { at: { table: 'customer', key: '14' } });
  const { tables } = await people.list();
  const answers = await Promise.all(tables.map(({ id }) => people.why({ who: 'web-app', verb: 'read', table: id })));
  assert.ok(answers.some((a) => a.is === 'no' && a.because.some((b) => /only counts for what belongs to Northwind, and this doesn't/.test(b.words))));

  // an administrator who takes the role from themselves is out at once
  const { whos } = await people.list();
  await people.take(whos.find((w) => w.id === 'you').held[0].id);
  await assert.rejects(people.list(), /You aren't an administrator of Acme any more/);
});
