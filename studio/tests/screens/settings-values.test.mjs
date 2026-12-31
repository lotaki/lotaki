// What a setting can be, and what the example server lets you change. Without a screen.
import assert from 'node:assert/strict';
import { test } from 'node:test';
// this lets plain Node find '@lotaki/studio' and read TypeScript
import '../../scripts/read-edition.mjs';

const { Refused } = await import('../../core/index.ts');
const { exampleConnection } = await import('../../connections/example/index.ts');
const { OPERATOR, phrase, problem, rank, read, SECTIONS, SETTINGS } = await import('../../plugins/settings/share/index.ts');

const SWITCH = { type: 'switch' };
const SURE = { type: 'choice', options: [{ value: 'soon', name: 'Soon' }, { value: 'wait', name: 'Wait' }] };
const TIME = { type: 'time', least: '1 day', most: '10 years' };
const SIZE = { type: 'size', none: 'No limit' };
const MONEY = { type: 'number', before: '$', after: 'a day', least: '1', none: 'No limit' };
const COUNT = { type: 'number' };
const WORDS = { type: 'words', letters: 5 };

test('what you type becomes a value, or a sentence on how to write it', () => {
  const value = (kind, typed) => read(kind, typed).value;
  const wrong = (kind, typed) => read(kind, typed).wrong;
  assert.equal(value(TIME, ' 90 Days '), '90 days');
  assert.equal(value(TIME, '1year'), '1 year');
  assert.equal(value(TIME, '01 weeks'), '1 week');
  assert.match(wrong(TIME, '90'), /90 days, 6 months or 1 year/);
  assert.match(wrong(TIME, '-3 days'), /Write it as/);
  assert.equal(value(SIZE, '1.50 tb'), '1.5 TB');
  assert.match(wrong(SIZE, '20 gigs'), /500 MB/);
  assert.equal(value(MONEY, '$1,250 a day'), '1250');
  assert.equal(value(MONEY, '40'), '40');
  assert.equal(value(COUNT, '007'), '7');
  // in some places a comma is for a half, so this isn't taken for 15
  for (const typed of ['1,5', '1.5', '-1', 'ten', '1234567890123']) assert.match(wrong(COUNT, typed), /whole number/, typed);
  assert.equal(value(WORDS, ' Acme '), 'Acme');
  assert.match(wrong(WORDS, 'Umbrella'), /At most 5 letters/);
  // empty is a value of its own only where that means something
  assert.equal(value(MONEY, '  '), 'none');
  assert.match(wrong(COUNT, ''), /can't be empty/);
  assert.match(wrong(WORDS, ''), /can't be empty/);
});

test('a value is written out for a person', () => {
  assert.deepEqual([phrase(SWITCH, 'on'), phrase(SWITCH, 'off')], ['On', 'Off']);
  assert.deepEqual([phrase(SURE, 'wait'), phrase(SURE, 'other')], ['Wait', 'other']);
  assert.equal(phrase(WORDS, 'Acme'), 'Acme');
  assert.equal(phrase(TIME, '90 days'), '90 days');
  assert.equal(phrase(MONEY, '1250'), '$1,250 a day');
  assert.equal(phrase(COUNT, '1250'), '1,250');
  assert.deepEqual([phrase(SIZE, 'none'), phrase(COUNT, 'none')], ['No limit', 'none']);
});

test('two values can be compared', () => {
  const rising = (kind, ...values) =>
    values.slice(1).forEach((v, i) => assert.ok(rank(kind, values[i]) < rank(kind, v), `${values[i]} < ${v}`));
  rising(SWITCH, 'off', 'on');
  rising(SURE, 'soon', 'wait');
  rising(TIME, '30 seconds', '1 minute', '59 minutes', '1 hour', '23 hours', '1 day', '6 days', '1 week', '29 days', '1 month', '11 months', '1 year', '366 days', '2 years');
  rising(SIZE, '900 KB', '1 MB', '999 MB', '1 GB', '20 GB', '1 TB', 'none');
  rising(COUNT, '9', '10');
});

test('a value that is not allowed gets a reason', () => {
  assert.equal(problem(TIME, '90 days'), undefined);
  assert.equal(problem(TIME, '0 days'), 'At least 1 day.');
  assert.equal(problem(TIME, '11 years'), 'At most 10 years.');
  assert.equal(problem(TIME, '30 days', { least: '90 days' }), 'At least 90 days on this server.');
  assert.equal(problem(SIZE, 'none', { most: '100 GB' }), 'At most 100 GB on this server.');
  assert.equal(problem(SIZE, 'none'), undefined);
  assert.equal(problem(MONEY, '$5'), "That isn't a value it can have.");
  assert.equal(problem(SURE, 'never'), "That isn't a value it can have.");
  assert.equal(problem(SURE, 'soon', { least: 'wait' }), 'At least Wait on this server.');
  assert.equal(problem(SWITCH, 'off', { least: 'on' }), "It's on for every tenant on this server.");
  assert.equal(problem(SWITCH, 'on', { most: 'off' }), "It's off for every tenant on this server.");
  assert.equal(problem(SWITCH, 'maybe'), "That isn't a value it can have.");
  assert.equal(problem(WORDS, 'Acme'), undefined);
});

test('every setting has a section, and the server has every one it should', async () => {
  const settings = exampleConnection().open('settings', 'Acme', '');
  const tenants = Object.keys(await settings.list());
  const servers = Object.keys((await settings.server()).values);
  for (const { id, in: at, keeps } of SETTINGS) {
    const { group } = SECTIONS.find((s) => s.id === at);
    assert.equal(tenants.includes(id), group === 'tenant', id);
    assert.equal(servers.includes(id), group === 'server', id);
    assert.equal(!!keeps, group === 'you', id);
  }
  assert.equal(tenants.length + servers.length, SETTINGS.filter((s) => !s.keeps).length);
});

test("the server's own values say where they come from, and agree with what a tenant sees", async () => {
  const settings = exampleConnection().open('settings', 'Acme', '');
  const { values, version } = await settings.server();
  const acme = await settings.list();
  for (const [id, { is, default: standard, by, locked, line }] of Object.entries(values)) {
    const { kind } = SETTINGS.find((s) => s.id === id);
    assert.ok(phrase(kind, is), id);
    // what's in the file says so, and the rest is the default
    assert.equal(is === standard, !by, id);
    assert.equal(locked, by ? 'Set in lotaki.toml.' : 'This is the default.', id);
    if (id.startsWith('least.')) {
      // there's no name for it in the docs yet, so there's no line to copy
      assert.equal(line, undefined, id);
      const { least } = acme[id.slice('least.'.length)];
      assert.equal(by ? is : undefined, least, id);
    } else {
      // the line says the name, and the value as the file writes it
      const [name, value] = line.split(' = ');
      assert.equal(name, id);
      const written = value.replaceAll('"', '').replace('%', '');
      const same = { '4GB': '4 GB', '256MB': '256 MB', '30s': '30 seconds' }[written] ?? written;
      assert.equal(same, is, id);
    }
  }
  // no version that doesn't exist
  assert.match(version, /still in design/);
});

test('only who looks after the server gets to see it, whatever the tenant', async () => {
  const mine = exampleConnection();
  const notMine = exampleConnection({}, { operator: false });
  assert.deepEqual((await mine.session()).rights, [OPERATOR]);
  assert.deepEqual((await notMine.session()).rights, []);
  for (const tenant of ['Acme', 'Globex']) {
    assert.ok((await mine.open('settings', tenant, '').server()).providers.length);
    const settings = notMine.open('settings', tenant, '');
    const no = (asked) => assert.rejects(asked, (e) => e instanceof Refused && /"server" on this server/.test(e.message));
    await no(settings.server());
    await no(settings.setKey('openai-style', 'x'));
    await no(settings.set('memory', '1 GB'));
  }
});

test('a key goes in and never comes out', async () => {
  const connection = exampleConnection();
  const settings = connection.open('settings', 'Acme', '');
  const no = (id, key, why) => assert.rejects(settings.setKey(id, key), (e) => e instanceof Refused && why.test(e.message));
  await no('nobody', 'x', /no provider called nobody/);
  await no('ollama', 'x', /needs no key/);
  await no('anthropic', '  ', /Type the key first/);
  await no('anthropic', 'two words', /no spaces/);
  let told = 0;
  connection.onChange(() => told++);
  await settings.setKey('anthropic', ' made-up-for-this-test ');
  assert.equal(told, 1);
  // every tenant on the server has it, and nobody can read it
  for (const tenant of ['Acme', 'Globex']) {
    const all = await connection.open('settings', tenant, '').server();
    const { key, since } = all.providers.find((p) => p.id === 'anthropic');
    assert.deepEqual([key, since], ['set', 'just now']);
    assert.ok(!JSON.stringify(all).includes('made-up'));
  }
  const other = await exampleConnection().open('settings', 'Acme', '').server();
  assert.equal(other.providers.find((p) => p.id === 'anthropic').key, 'missing');
});

test('the example server refuses by itself, whatever the screen shows', async () => {
  const connection = exampleConnection();
  const settings = (tenant) => connection.open('settings', tenant, '');
  const no = (tenant, id, to, why) =>
    assert.rejects(settings(tenant).set(id, to), (e) => e instanceof Refused && why.test(e.message), `${id} ${to}`);
  // everybody may look
  assert.equal((await settings('Globex').list())['tenant.zone'].is, 'UTC');
  await no('Globex', 'tenant.zone', 'Asia/Tokyo', /the right "settings"/);
  await no('Initech', 'access.reads', 'off', /the right "access"/);
  await no('Acme', 'access.keep', '30 days', /At least 90 days/);
  await no('Acme', 'access.edits', 'off', /on for every tenant/);
  await no('Acme', 'max_writes', '900', /lotaki\.toml/);
  await no('Acme', 'tenant.name', 'Other', /every address/);
  await no('Acme', 'theme', 'dark', /no setting called theme/);
  await no('Acme', 'nothing', '1', /no setting called nothing/);
  // the server's own are for the file, also for whoever looks after it
  await no('Acme', 'memory', '1 GB', /whole server/);
  await no('Acme', 'least.access.keep', '1 day', /whole server/);
  // a part can't be more than the whole, whichever of the two you change
  await no('Acme', 'agents.customers', '41', /more than all agents/);
  await settings('Acme').set('agents.customers', '10');
  await no('Acme', 'agents.budget', '9', /more than all agents/);
  await settings('Acme').set('agents.budget', null);

  await settings('Acme').set('access.keep', '3 years');
  const { is, by, when } = (await settings('Acme').list())['access.keep'];
  assert.deepEqual({ is, by, when }, { is: '3 years', by: 'You', when: 'just now' });
  await settings('Acme').set('access.keep', null);
  const back = (await settings('Acme').list())['access.keep'];
  assert.deepEqual([back.is, back.by], ['1 year', undefined]);
  // another tenant and another visit don't notice
  assert.equal((await settings('Initech').list())['access.keep'].by, undefined);
  assert.equal((await exampleConnection().open('settings', 'Acme', '').list())['access.keep'].is, '2 years');
});
