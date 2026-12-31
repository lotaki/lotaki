// Auth, the plugin that is an app of its own: its menu, and everything about signing in.
import { at, choose, failNext, go, group, lineProblems, said, screens, settle, still, text, twice } from './help.mjs';

const screen = screens();
// here somebody else looks after the server
const theirs = screens('example');

const PHONE = { width: 390, height: 844, ...still };
const menu = (page) => page.locator('.rail');
const lines = (page) => menu(page).getByRole('link').evaluateAll((all) => all.map((e) => e.innerText.replace(/\s+/g, ' ').trim()));
const panel = (page) => page.locator('.dtl');
const words = (page) => panel(page).innerText();
const list = (page) => page.locator('.spt .bx');
const press = (page, name) => page.getByRole('button', { name, exact: true }).click();
const under = (page) => text(page, '.dtl .ft p');

screen('an app inside Studio', async ({ open, ok }) => {
  const page = await open('tables/ticket', still);
  const line = menu(page).getByRole('link', { name: /^Auth/ });
  ok('one line in the menu, and it says what waits', /^Auth\s*1/.test((await line.innerText()).trim()), await line.innerText());
  ok('to its first page', /^\/signing-in\/accounts\//.test(await line.getAttribute('href')));
  await line.click();
  await settle(page, 60);
  ok('it goes to the first page', at(page) === 'signing-in/accounts', at(page));
  const own = await lines(page);
  ok('a menu of its own', !own.some((l) => /^(Tables|Agents|Jobs)/.test(l)), own);
  ok('with everything in it', ['Accounts', 'Invitations', 'Sessions', 'Ways to sign in', 'Connections', 'Failed attempts', 'Help from outside'].every((n) => own.some((l) => l.startsWith(n))), own);
  ok('and a way out', own.some((l) => /^Back to Tables/.test(l)), own);
  ok('the tab says both', (await page.title()) === 'Accounts | Auth | Lotaki Studio', await page.title());
  await menu(page).getByRole('link', { name: /^Sessions/ }).click();
  await menu(page).getByRole('link', { name: /^Back to Tables/ }).click();
  await settle(page, 60);
  ok('back to where you were', at(page) === 'tables/ticket' && (await lines(page)).some((l) => /^Agents/.test(l)), at(page));
  await page.keyboard.press('ControlOrMeta+k');
  await page.keyboard.type('failed attempts');
  await page.keyboard.press('Enter');
  await settle(page, 60);
  ok('the commands know its pages', at(page) === 'signing-in/attempts', at(page));
  const straight = await open('signing-in/accounts', still);
  ok('from an address it goes to the first page of the edition', (await lines(straight)).some((l) => /^Back to Tables/.test(l)), await lines(straight));
  const globex = await open('signing-in/accounts', { ...still, scope: 'Globex' });
  ok('not without the right to it', /You can't open this in Globex/.test(await text(globex, '.crash')) && !(await menu(globex).getByRole('link', { name: /^Auth/ }).count()));
});

screen('the app on a phone', async ({ open, ok }) => {
  const page = await open('signing-in/accounts', PHONE);
  const dock = await page.locator('.dock').innerText();
  ok('the bar at the bottom is the one of the app', /Accounts[^]*Invitations[^]*Sessions/.test(dock) && !/Agents/.test(dock), dock);
  await page.locator('.dock').getByRole('link', { name: /Sessions/ }).click();
  await settle(page, 60);
  ok('it goes there', at(page) === 'signing-in/sessions', at(page));
});

screen('an account', async ({ open, ok }) => {
  const page = await open('signing-in/accounts', still);
  ok('nobody is open yet', /No account is open/.test(await text(page, '.nth')));
  ok('with what they sign in with', /Priya\s*priya@partner\.example\s*Another service/.test(await list(page).innerText()), await list(page).innerText());
  await page.getByRole('searchbox', { name: 'Find an account' }).fill('jo@');
  await list(page).getByRole('button').click();
  const jo = await words(page);
  ok('it opens', at(page) === 'signing-in/accounts/jo' && /^Jo\s*jo@acme\.example/.test(jo), jo);
  ok('how they sign in', /A password\s*Password[^]*A link to Jo's address\s*Link by email/.test(jo), jo);
  ok('where they are signed in', /Firefox on Linux[^]*Chrome on Android/.test(jo));
  ok('and what was tried', /12 wrong passwords, from 203\.0\.113\.42/.test(jo));
  // the next one moves up under the mouse
  await page.getByRole('button', { name: "End Jo's session on Firefox on Linux" }).dblclick();
  await settle(page);
  ok('one session ends', /The next request from Firefox on Linux is refused/.test(await said(page)) && !/Firefox on Linux/.test(await words(page)) && /Chrome on Android/.test(await words(page)), await words(page));
  await page.getByRole('button', { name: "End Jo's session on Chrome on Android" }).press('Enter');
  await settle(page);
  ok('with the keyboard as well', /The next request from Chrome on Android is refused/.test(await said(page)), await said(page));
  ok('and the last one', /Nowhere at the moment/.test(await words(page)));
  ok('nothing left to end', await page.getByRole('button', { name: 'End every session of Jo' }).isDisabled());
  await page.getByRole('searchbox', { name: 'Find an account' }).fill('zzz');
  ok('nothing found', /Nothing here matches “zzz”/.test(await text(page, '.spt')));

  await go(page, 'signing-in/accounts/you');
  ok('your own', /How you sign in/.test(await words(page)) && /You're here/.test(await words(page)) && !(await page.getByRole('button', { name: /^Sign in as/ }).count()));
  await press(page, 'End your other sessions');
  ok('the one you are in stays', /You're signed out everywhere else/.test(await said(page)) && /This browser/.test(await words(page)));
  await panel(page).getByRole('link', { name: 'What you may do' }).click();
  ok('what they may do is on People', at(page) === 'people/who/you', at(page));
  await go(page, 'signing-in/accounts/nobody');
  ok('an address without an account', /There's no account called nobody/.test(await text(page, '.nth')));
  const umbra = await open('signing-in/accounts', { ...still, scope: 'Umbra' });
  await umbra.locator('.spt .bx button').nth(1).click();
  await umbra.getByRole('button', { name: /^End every session of/ }).click();
  ok('it goes for others too', /is signed out everywhere/.test(await said(umbra)), await said(umbra));
});

screen('who needs a second factor', async ({ open, ok }) => {
  const page = await open('signing-in/ways', still);
  const who = group(page, 'Who needs a second factor');
  await who.getByRole('button', { name: 'Administrators' }).click();
  ok('administrators', /Administrators need a second factor from the next time/.test(await said(page)), await said(page));
  await who.getByRole('button', { name: 'Everybody' }).click();
  ok('everybody', /Everybody needs a second factor/.test(await said(page)));
  await page.getByRole('link', { name: 'See who' }).click();
  await group(page, 'Which accounts').getByRole('button', { name: /^Need a factor/ }).click();
  ok('the ones without one', /Jo[^]*Needs a second factor/.test(await list(page).innerText()) && !/Mika/.test(await list(page).innerText()), await list(page).innerText());
  await list(page).getByRole('button', { name: /^Jo/ }).click();
  ok('and what happens', /The next time they sign in, they have to add one/.test(await words(page)));
  await go(page, 'signing-in/ways');
  await who.getByRole('button', { name: 'Nobody' }).click();
  ok('or nobody', /Nobody needs a second factor now/.test(await said(page)));
  await go(page, 'signing-in/accounts/jo');
  ok('then it is fine', /None, and they don't need one/.test(await words(page)));
  await group(page, 'Which accounts').getByRole('button', { name: /^Need a factor/ }).click();
  ok('and none is left', /Everybody who needs a second factor has one/.test(await text(page, '.spt')));
});

screen('ways to sign in', async ({ open, ok }) => {
  const page = await open('signing-in/ways', still);
  const way = (name) => page.getByRole('checkbox', { name: new RegExp(`^${name}`) });
  ok('no line is off', !(await lineProblems(page)).length, await lineProblems(page));
  ok('how many use each', /Link by email[^]*Used by 2 accounts here/.test(await text(page, '.wys')), await text(page, '.wys'));
  await way('Link by email').uncheck();
  ok('off', /Link by email is off/.test(await said(page)) && !(await way('Link by email').isChecked()));
  await way('Link by email').check();
  ok('and on', /Link by email is on/.test(await said(page)));
  ok('not at once when it locks somebody out', await way('Another service').isDisabled());
  await page.locator('.wys .cfm summary').last().click();
  ok('it says how many', /accounts? here ha(s|ve) nothing else to sign in with/.test(await text(page, '.cfm[open]')), await text(page, '.cfm[open]'));
  await page.locator('.cfm[open]').getByRole('button', { name: 'Turn it off' }).click();
  ok('and then it does', /Another service is off/.test(await said(page)));
  await way('Another service').check();
  ok('on again', /Another service is on/.test(await said(page)));
  const hooli = await open('signing-in/ways', { ...still, scope: 'Hooli' });
  ok('one that nobody uses', /Password[^]*Nobody here uses it[^]*Link by email[^]*Used by 1 account here/.test(await text(hooli, '.wys')), await text(hooli, '.wys'));
});

screen('invitations', async ({ open, ok }) => {
  const page = await open('signing-in/invitations', still);
  ok('none is open', /No invitation is open/.test(await text(page, '.nth')));
  const names = await list(page).getByRole('button').evaluateAll((all) => all.map((e) => e.innerText.split(/\s/)[0]));
  ok('what needs you comes first', names[0] === 'tom@acme.example', names);
  await list(page).getByRole('button').first().click();
  ok('why', /Robin isn't in this tenant any more, so nobody stands behind this role/.test(await words(page)), await words(page));
  await press(page, 'Let them in');
  ok('in your name', /tom@acme\.example is joining as auditor, in your name/.test(await said(page)) && /auditor, from You/.test(await words(page)), await words(page));
  await go(page, 'signing-in/invitations/i-1');
  await press(page, 'Withdraw the invitation for lea@acme.example');
  ok('withdrawn', /The link for lea@acme\.example no longer works/.test(await said(page)) && /Counted until/.test(await words(page)));
  await panel(page).getByRole('link', { name: 'Invite lea@acme.example again' }).click();
  const address = page.getByLabel('Their address');
  const send = page.getByRole('button', { name: 'Send it' });
  ok('again', at(page) === 'signing-in/invitations/new/lea@acme.example' || (await address.inputValue()) === 'lea@acme.example', at(page));
  ok('it needs a role', await send.isDisabled());
  await choose(page.getByRole('button', { name: /^Role/ }), 'support');
  await address.fill('nobody');
  ok('and an address', await send.isDisabled());
  await address.fill('jo@acme.example');
  await address.press('Enter');
  ok('not somebody who is here', /in Acme already/.test(await said(page)) && /new/.test(at(page)), await said(page));
  await address.fill('eva@acme.example');
  await choose(page.getByRole('button', { name: /^Counts for/ }), '1');
  await twice(send);
  await settle(page);
  ok('sent', at(page) === 'signing-in/invitations' && /The invitation for eva@acme\.example is on its way/.test(await said(page)));
  await page.getByRole('searchbox', { name: 'Find an invitation' }).fill('eva');
  await list(page).getByRole('button').click();
  ok('for a day', /Counts until\s*30 December/.test(await words(page)), await words(page));
  await page.getByRole('searchbox', { name: 'Find an invitation' }).fill('zzz');
  ok('nothing found', /Nothing here matches “zzz”/.test(await text(page, '.spt')));
  await go(page, 'signing-in/invitations/i-99');
  ok('one that is not there', /There's no such invitation/.test(await text(page, '.nth')));

  // a role that somebody removed while an invitation was on its way
  await go(page, 'people/role/new');
  await page.getByLabel('Name').fill('night_shift');
  await page.locator('.mtx').getByRole('button', { name: 'see Tickets', exact: true }).click();
  await page.getByRole('button', { name: 'Save it' }).click();
  await go(page, 'signing-in/invitations/new');
  await address.fill('kim@acme.example');
  await choose(page.getByRole('button', { name: /^Role/ }), 'night_shift');
  await send.click();
  await go(page, 'people/role/night_shift');
  await page.locator('.dtl .cfm summary').click();
  await page.getByRole('button', { name: 'Remove it', exact: true }).last().click();
  await go(page, 'signing-in/invitations');
  ok('it says that the role is gone', /kim@acme\.example[^]*Role is gone/.test(await list(page).getByRole('button').first().innerText()), await list(page).innerText());
  await list(page).getByRole('button').first().click();
  ok('and what to do', /Withdraw it, and send one with another role/.test(await words(page)), await words(page));
  await press(page, 'Withdraw the invitation for kim@acme.example');
  ok('which you can', /The link for kim@acme\.example no longer works/.test(await said(page)));
  const umbra = await open('signing-in/invitations', { ...still, scope: 'Umbra' });
  ok('nobody yet', /Nobody was invited yet/.test(await text(umbra, '.spt')));
});

screen('sessions', async ({ open, ok }) => {
  const page = await open('signing-in/sessions', still);
  const table = group(page, 'Sessions');
  ok('who and where', /Jo\s*Firefox on Linux[^]*192\.0\.2\.14[^]*In 30 days/.test(await table.innerText()), await table.innerText());
  await page.getByRole('searchbox', { name: 'Find a person or a device' }).fill('mac');
  ok('found by the device', (await table.locator('tbody tr').count()) === 2, await table.innerText());
  await table.getByRole('link', { name: 'Mika' }).click();
  ok('to the account', at(page) === 'signing-in/accounts/mika');
  await go(page, 'signing-in/sessions');
  await page.getByRole('searchbox', { name: 'Find a person or a device' }).fill('zzz');
  ok('or not', /Nothing here matches “zzz”/.test(await text(page, '.vw')));
  ok('no line is off', !(await lineProblems(page)).length, await lineProblems(page));
});

screen('another service', async ({ open, ok }) => {
  const page = await open('signing-in/connections', still);
  ok('none is open', /No service is open/.test(await text(page, '.nth')));
  await list(page).getByRole('button', { name: /^Google/ }).click();
  ok('which facts count', /email[^]*Trusted[^]*domain[^]*Not named, so no rule can use it/.test(await words(page)));
  const save = page.getByRole('button', { name: 'Save' });
  ok('nothing to save', await save.isDisabled());
  await page.getByLabel('Client ID').fill('other');
  await save.click();
  ok('saved', /Google is saved/.test(await said(page)) && (await save.isDisabled()));
  await panel(page).locator('.cfm summary').click();
  ok('it says who that locks out', /2 accounts here have nothing else to sign in with\. They stay out/.test(await text(page, '.cfm[open]')), await text(page, '.cfm[open]'));
  await press(page, 'Turn it off');
  ok('off', /Nobody can sign in through Google now/.test(await said(page)) && /Google[^]*Off/.test(await list(page).innerText()));
  await press(page, 'Turn on Google');
  ok('and on', /Google is on the sign-in page again/.test(await said(page)));
  await go(page, 'signing-in/connections/company-login');
  await press(page, 'Turn off Company login');
  ok('at once when nobody needs it', /Nobody can sign in through Company login now/.test(await said(page)));

  await page.getByRole('link', { name: 'Connect a service' }).click();
  await page.getByLabel('Name on its button').fill('Front door');
  await page.getByLabel('Address').fill('http://door.example');
  await page.getByLabel('Client ID').fill('lotaki');
  ok('it needs a secret', await save.isDisabled());
  await page.getByLabel('Secret').fill('made-up-for-this-test');
  await save.click();
  ok('only over https', /starts with https/.test(await said(page)) && at(page) === 'signing-in/connections/new');
  await page.getByLabel('Address').fill('https://door.example');
  await twice(save);
  await settle(page);
  ok('connected', at(page) === 'signing-in/connections/front-door' && /Front door is connected/.test(await said(page)), at(page));
  ok('the secret is nowhere', !(await page.content()).includes('made-up') && (await page.getByLabel('Secret').inputValue()) === '');
  ok('it says nothing else about anybody', /Only who they are/.test(await words(page)));
  await go(page, 'signing-in/connections/nope');
  ok('one that is not there', /There's no service called nope/.test(await text(page, '.nth')));
});

screen('attempts, and help from outside', async ({ open, ok }) => {
  const page = await open('signing-in/attempts', still);
  ok('what was tried', /Sam\s*6\s*Now\s*Slowed down[^]*203\.0\.113\.42\s*340\s*Today\s*Stopped[^]*Over/.test(await text(page, '.vw')), await text(page, '.vw'));
  await page.locator('.vw').getByRole('link', { name: 'Sam' }).click();
  await press(page, 'Sign in as Sam');
  const why = page.getByLabel(/Why you need to be Sam/);
  const start = panel(page).locator('form').getByRole('button', { name: 'Sign in as Sam' });
  ok('it needs a reason', await start.isDisabled());
  await press(page, 'Cancel');
  ok('or you think again', !(await why.count()));
  await press(page, 'Sign in as Sam');
  await why.fill('A list stays empty');
  await failNext(page, 'some', 'helper');
  await start.click();
  ok('it can fail', at(page) === 'signing-in/accounts/sam' && /The line went dead/.test(await said(page)), await said(page));
  await twice(start);
  await settle(page);
  ok('you are Sam for an hour', at(page) === 'signing-in/helping' && /You're signed in as Sam for an hour/.test(await said(page)), at(page));
  const mine = page.getByRole('region', { name: /^You as Sam/ });
  ok('with the reason', /A list stays empty[^]*Ends in an hour/.test(await mine.innerText()), await mine.innerText());
  await go(page, 'signing-in/sessions');
  ok('it is a session as well', (await group(page, 'Sessions').getByText("You're signed in as Sam").count()) === 1);
  await go(page, 'signing-in/helping');
  await twice(mine.getByRole('button', { name: /^End it/ }));
  await settle(page);
  ok('ended', /^You're not signed in as Sam any more/.test(await said(page)) && /Over/.test(await mine.innerText()), await said(page));
  const noor = page.getByRole('region', { name: /^Noor as Sam/ });
  await noor.getByRole('button', { name: /^End it/ }).press('Enter');
  await settle(page);
  ok('with the keyboard as well', /^Noor is not signed in as Sam any more/.test(await said(page)) && /Over/.test(await noor.innerText()), await said(page));
  const allow = page.getByLabel(/Let whoever runs this server/);
  await allow.uncheck();
  ok('nobody may now', /Nobody from outside can sign in as your people now/.test(await said(page)) && !/Ends in/.test(await text(page, '.vw')));
  await allow.check();
  ok('or they may', /They can help you again/.test(await said(page)));

  const umbra = await open('signing-in/helping', { ...still, scope: 'Umbra' });
  ok('nobody ever did', /Nobody was ever signed in as one of your people/.test(await text(umbra, '.vw')));
  await go(umbra, 'signing-in/attempts');
  ok('nor tried', /Nobody typed too many wrong passwords/.test(await text(umbra, '.vw')));
});

theirs('what is for the whole server', async ({ open, ok }) => {
  const page = await open('signing-in/ways', still);
  ok('you only look', (await page.locator('.wys input').evaluateAll((all) => all.every((e) => e.disabled))) && /takes the right called server/.test(await text(page, '.lim')));
  ok('at who needs a second factor too', await group(page, 'Who needs a second factor').getByRole('button', { name: 'Everybody' }).isDisabled());
  await go(page, 'signing-in/connections/google');
  ok('and at the services', (await page.getByLabel('Client ID').isDisabled()) && !(await panel(page).locator('.ft').getByRole('button').count()) && !(await page.getByRole('link', { name: 'Connect a service' }).count()));
  await go(page, 'signing-in/connections/new');
  ok('there is no new one', /No service is open/.test(await text(page, '.nth')));
  await go(page, 'signing-in/accounts/jo');
  ok('and nobody to sign in as', !(await page.getByRole('button', { name: /^Sign in as/ }).count()));
});
