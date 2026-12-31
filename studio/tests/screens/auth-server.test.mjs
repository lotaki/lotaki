// What the example server does with accounts, asked directly. What it refuses, a real one has to refuse too.
import assert from 'node:assert/strict';
import { test } from 'node:test';
// this lets plain Node find '@lotaki/studio' and read TypeScript
import '../../scripts/read-edition.mjs';

const { Refused } = await import('../../core/index.ts');
const { exampleConnection } = await import('../../connections/example/index.ts');

const refuses = (does, words) =>
  assert.rejects(does, (e) => {
    assert.ok(e instanceof Refused, String(e));
    assert.match(e.message, words);
    return true;
  });
const auth = (tenant = 'Acme', connection = exampleConnection()) => connection.open('auth', tenant, '');

test('every answer takes the right to it', async () => {
  const globex = auth('Globex');
  for (const ask of ['accounts', 'sessions', 'invitations', 'ways', 'services', 'attempts', 'helping']) await refuses(() => globex[ask](), /./);
  await refuses(() => globex.endSession('s-1'), /./);
  await refuses(() => globex.invite('a@b.example', 'support', 7), /./);
  await refuses(() => globex.allowHelp(false), /./);
  // what counts for the whole server takes the right for the whole server
  const umbra = auth('Umbra', exampleConnection({}, { operator: false }));
  await umbra.accounts();
  await refuses(() => umbra.setWay('email', false), /./);
  await refuses(() => umbra.setFactor(2), /./);
  await refuses(() => umbra.saveService({ name: 'X', address: 'https://x.example', client: 'x', secret: 's' }), /./);
  await refuses(() => umbra.setService('google', false), /./);
  await refuses(() => umbra.help('you', 'To see'), /./);
});

test('sessions', async () => {
  const service = auth();
  const ids = async () => (await service.sessions()).map((s) => s.id);
  await refuses(() => service.endSession('s-1'), /the session you're in/);
  await refuses(() => service.endSession('s-99'), /no session called s-99 in Acme/);
  await service.endSession('s-4');
  assert.deepEqual(await ids(), ['s-1', 's-2', 's-3', 's-5', 's-6', 's-7']);
  // all of yours, and the one you're in stays
  await service.endAll('you');
  assert.deepEqual(await ids(), ['s-1', 's-3', 's-5', 's-6', 's-7']);
  // the session of somebody who helps ends the help as well
  assert.ok((await service.helping()).all[0].until);
  await service.endSession('s-7');
  assert.equal((await service.helping()).all[0].until, undefined);
  await refuses(() => service.endAll('nobody'), /no account called nobody/);
  const other = auth();
  await other.endAll('sam');
  assert.equal((await other.helping()).all[0].until, undefined);
  assert.equal((await other.sessions()).some((s) => s.who === 'sam'), false);
});

test('invitations', async () => {
  const service = auth();
  const one = async (id) => (await service.invitations()).all.find((i) => i.id === id);
  await service.invite('new@acme.example', 'support', 7);
  const [made] = (await service.invitations()).all;
  assert.deepEqual([made.email, made.state, made.until, made.by], ['new@acme.example', 'waiting', '5 January', 'You']);
  await refuses(() => service.invite('new@acme.example', 'support', 7), /open invitation for new@acme.example already/);
  await refuses(() => service.invite('jo@acme.example', 'support', 7), /in Acme already. You can give them a role on People/);
  // an address is the same in capitals
  await refuses(() => service.invite('JO@Acme.example', 'support', 7), /in Acme already/);
  await refuses(() => service.invite('Lea@acme.example', 'support', 7), /open invitation/);
  for (const wrong of ['', 'jo', 'jo@acme', 'a b@acme.example']) await refuses(() => service.invite(wrong, 'support', 7), /isn't an address/);
  await refuses(() => service.invite('other@acme.example', 'nothing', 7), /You can't give nothing to anybody/);
  for (const days of [-5, 0, 1.5, 366, NaN]) await refuses(() => service.invite('other@acme.example', 'support', days), /1 to 365 days/);
  await service.withdraw(made.id);
  assert.equal((await one(made.id)).state, 'withdrawn');
  await refuses(() => service.withdraw(made.id), /isn't open any more/);
  for (const id of ['i-3', 'i-4', 'i-5']) await refuses(() => service.withdraw(id), /isn't open any more/);
  await service.invite('new@acme.example', 'support', 7);

  await refuses(() => service.confirm('i-1'), /hasn't accepted yet/);
  await refuses(() => service.confirm('i-99'), /no invitation called i-99/);
  await service.confirm('i-2');
  assert.deepEqual([(await one('i-2')).state, (await one('i-2')).by], ['joining', 'You']);

  // a role that went while somebody was on their way in
  const connection = exampleConnection();
  const people = connection.open('people', 'Acme', '');
  const held = (await people.list()).whos.flatMap((w) => w.held);
  for (const one of held.filter((h) => h.role === 'auditor')) await people.take(one.id);
  await people.removeRole('auditor');
  const late = auth('Acme', connection);
  await refuses(() => late.confirm('i-2'), /You can't give auditor to anybody/);
  // it says so, and all you can do is withdraw it. One that's over stays what it was
  const state = async (id) => (await late.invitations()).all.find((i) => i.id === id).state;
  assert.deepEqual([await state('i-2'), await state('i-1'), await state('i-5')], ['lost', 'waiting', 'joined']);
  await late.withdraw('i-2');
  assert.equal(await state('i-2'), 'withdrawn');
  // the same for one that was on its way in already, so that address can get another one
  const again = exampleConnection();
  const [roles, joins] = [again.open('people', 'Acme', ''), auth('Acme', again)];
  await joins.confirm('i-2');
  for (const one of held.filter((h) => h.role === 'auditor')) await roles.take(one.id);
  await roles.removeRole('auditor');
  assert.equal((await joins.invitations()).all.find((i) => i.id === 'i-2').state, 'lost');
  await refuses(() => joins.confirm('i-2'), /You can't give auditor to anybody/);
  await joins.withdraw('i-2');
  await joins.invite('tom@acme.example', 'support', 365);
});

test('a second factor', async () => {
  const service = auth();
  const owing = async () => (await service.accounts()).filter((a) => a.owes).map((a) => a.id);
  await service.setFactor(0);
  assert.deepEqual(await owing(), []);
  await service.setFactor(2);
  const { accounts, withFactor, factor } = await service.ways();
  assert.equal(factor, 2);
  assert.equal((await owing()).length, accounts - withFactor);
  for (const who of [3, 0.5, 'length']) await refuses(() => service.setFactor(who), /nobody the server knows/);

  // a role from a team counts as much as one of your own
  const connection = exampleConnection();
  const admins = auth('Acme', connection);
  await admins.setFactor(1);
  const sam = async () => (await admins.accounts()).find((a) => a.id === 'sam').owes;
  assert.equal(await sam(), undefined);
  await connection.open('people', 'Acme', '').give('support-team', 'administrator', {});
  assert.equal(await sam(), true);
});

test('ways to sign in', async () => {
  const connection = exampleConnection();
  const service = auth('Acme', connection);
  const way = async (kind) => (await service.ways()).ways.find((w) => w.kind === kind);
  assert.deepEqual(await way('email'), { kind: 'email', on: true, used: 2, only: 0 });
  const { only } = await way('password');
  await service.setWay('email', false);
  // Jo had that one next to a password
  assert.equal((await way('password')).only, only + 1);
  // it's the same for every tenant on the server
  assert.equal((await auth('Umbra', connection).ways()).ways.find((w) => w.kind === 'email').on, false);
  await service.setWay('email', false);
  await service.setWay('email', true);
  assert.equal((await way('email')).on, true);
  await refuses(() => service.setWay('bogus', false), /Nobody can sign in with bogus/);
  for (const kind of ['passkey', 'password', 'service']) await service.setWay(kind, false);
  await refuses(() => service.setWay('email', false), /One way to sign in has to stay on/);
  assert.equal((await way('email')).on, true);

  // another service only counts while one is on
  await service.setWay('service', true);
  await service.setWay('email', false);
  await service.setService('google', false);
  await refuses(() => service.setService('company-login', false), /One way to sign in has to stay on/);
  assert.deepEqual((await service.services()).map((s) => s.on), [false, true]);
  await service.setWay('email', true);
  await service.setService('company-login', false);
  await refuses(() => service.setWay('email', false), /One way to sign in has to stay on/);
});

test('who has nothing else', async () => {
  const service = auth();
  const google = async () => (({ used, only }) => [used, only])((await service.services())[0]);
  const way = async (kind) => (({ used, only }) => [used, only])((await service.ways()).ways.find((w) => w.kind === kind));
  assert.deepEqual([await google(), await way('service')], [[2, 2], [2, 2]]);
  // it's off by now, so nobody gets in with it
  await service.setService('google', false);
  assert.deepEqual(await way('service'), [0, 0]);
  await service.setService('google', true);
  await service.setWay('email', false);
  assert.deepEqual(await google(), [2, 2]);
  await service.setWay('email', true);
  // with every service off, turning off this one locks out nobody else
  await service.setWay('service', false);
  assert.deepEqual(await google(), [2, 0]);
  await service.setWay('service', true);
  await service.setService('google', false);
  // Mika has a passkey and a password, and Jo a password and a link
  assert.deepEqual(await way('password'), [2, 0]);
  await service.setWay('email', false);
  assert.deepEqual(await way('password'), [2, 1]);
});

test('other services', async () => {
  const service = auth();
  const one = { name: 'Office door', address: 'https://door.example', client: 'lotaki', secret: 'x' };
  const all = () => service.services();
  await service.saveService(one);
  const made = (await all()).at(-1);
  assert.deepEqual([made.id, made.on, made.facts, 'secret' in made], ['office-door', true, [], false]);
  for (const [parts, words] of [
    [{}, /There's a service called Office door already/],
    [{ name: 'office  DOOR' }, /There's a service called office  DOOR already/],
    [{ name: 'Other', client: ' ' }, /needs a name and a client ID/],
    [{ name: 'Other', address: 'https://me:secret@door.example' }, /Leave the name and the password out/],
    [{ name: 'Other', address: 'https://me@door.example' }, /Leave the name and the password out/],
    [{ name: 'Google', id: 'office-door' }, /There's a service called Google already/],
    [{ name: '', id: 'office-door' }, /needs a name and a client ID/],
    [{ name: 'New' }, /There's a service called New already/],
    [{ name: '  ' }, /needs a name and a client ID/],
    [{ name: 'Other', secret: '' }, /A new service needs a secret/],
    [{ name: 'Other', address: 'http://door.example' }, /starts with https/],
    [{ name: 'Other', address: 'door' }, /starts with https/],
    [{ id: 'nothing' }, /no service called nothing/],
  ])
    await refuses(() => service.saveService({ ...one, ...parts }), words);
  // without a secret it keeps the one it has, and it never comes back
  await service.saveService({ id: 'office-door', name: 'Front door', address: one.address, client: 'other' });
  await service.setService('office-door', false);
  const { name, client, on } = (await all()).at(-1);
  assert.deepEqual([name, client, on], ['Front door', 'other', false]);
  await refuses(() => service.setService('nothing', false), /no service called nothing/);
  // a new name is still the same service, so whoever used it still does
  const google = (await all())[0];
  assert.equal(google.used, 2);
  assert.equal(await service.saveService({ ...google, name: 'Google Workspace' }), 'google');
  assert.equal((await all())[0].used, 2);
  assert.equal((await service.accounts()).find((a) => a.id === 'sam').ways[0].name, 'Google Workspace');
  // and another one can have the old name, but not the id
  const other = await service.saveService({ ...one, name: 'Google' });
  assert.notEqual(other, 'google');
  assert.equal((await all()).find((s) => s.id === other).used, 0);
});

test('help from outside', async () => {
  const service = auth();
  await refuses(() => service.help('jo', '  '), /You have to say why/);
  await refuses(() => service.help('you', 'To see'), /That's you already/);
  await refuses(() => service.help('nobody', 'To see'), /no account called nobody/);
  await service.help('jo', ' A list stays empty ');
  const [now] = (await service.helping()).all;
  assert.deepEqual([now.helper, now.name, now.why, now.until], ['You', 'Jo', 'A list stays empty', 'in an hour']);
  assert.equal((await service.sessions()).at(-1).helper, 'You');
  await refuses(() => service.help('jo', 'Again'), /signed in as Jo already/);
  await service.endHelp(now.id);
  assert.equal((await service.sessions()).some((s) => s.helper === 'You'), false);
  await refuses(() => service.endHelp('h-99'), /no visit called h-99/);
  // one that's over can't end the next one
  await service.help('jo', 'Another list');
  await refuses(() => service.endHelp(now.id), /That visit to Jo is over already/);
  const next = (await service.sessions()).at(-1);
  assert.equal(next.helper, 'You');
  await service.endSession(next.id);
  assert.ok((await service.helping()).all.filter((h) => h.helper === 'You').every((h) => !h.until));
  // two can help the same person, and one of them stops
  await service.help('sam', 'To see the same list');
  await service.endHelp((await service.helping()).all.find((h) => h.helper === 'You' && h.until).id);
  assert.deepEqual((await service.sessions()).filter((s) => s.who === 'sam' && s.helper).map((s) => s.helper), ['Noor']);
  // turning it off ends what's going on
  await service.help('jo', 'Once more');
  await service.allowHelp(false);
  assert.ok((await service.helping()).all.every((h) => !h.until));
  assert.equal((await service.sessions()).some((s) => s.helper), false);
  await refuses(() => service.help('jo', 'Again'), /doesn't let anybody from outside/);
  await service.allowHelp(true);
  await service.help('jo', 'Again');
  assert.equal((await service.attempts()).length, 3);
});
