// The example data, asked directly and without a screen. What it refuses, a real server has to refuse too.
import assert from 'node:assert/strict';
import { test } from 'node:test';
// this lets plain Node find '@lotaki/studio' and read TypeScript
import '../../scripts/read-edition.mjs';

const { Refused } = await import('../../core/index.ts');
const { exampleConnection } = await import('../../connections/example/index.ts');
const { cantMerge } = await import('../../plugins/branches/share/index.ts');

test('the example server refuses by itself, whatever the screen shows', async () => {
  const connection = exampleConnection();
  assert.throws(() => connection.open('keys', 'Umbrella', ''), Refused);
  assert.throws(() => connection.open('nothing', 'Acme', ''), /has nothing for "nothing"/);
  await assert.rejects(connection.open('keys', 'Globex', '').list(), Refused);
  await assert.rejects(connection.open('keys', 'Globex', '').setRevoked('reports', true), Refused);
  await assert.rejects(async () => connection.open('tables', 'Acme', '').read('nothing'), Refused);
  await assert.rejects(async () => connection.open('tables', 'Initech', '').read('ticket'), Refused);
  // a branch it doesn't have is never taken for the main one
  await assert.rejects(async () => connection.open('tables', 'Acme', 'nothing').list(), Refused);

  let times = 0;
  const stop = connection.onChange(() => times++);
  const keys = connection.open('keys', 'Acme', '');
  await keys.setRevoked('billing', true);
  assert.deepEqual((await keys.list()).map((k) => k.revoked), [false, true, false]);
  stop();
  await keys.setRevoked('billing', false);
  await connection.open('keys', 'Initech', '').setRevoked('nothing', true);
  assert.deepEqual(await connection.open('keys', 'Initech', '').list(), []);
  assert.equal(times, 1);
});

test('a sealed column has no values in what the server sends', async () => {
  const service = exampleConnection().open('tables', 'Acme', '');
  let sealed = 0;
  for (const { id } of await service.list()) {
    const { tables, rows } = await service.read(id);
    for (const table of tables)
      for (const { id: column } of table.columns.filter((c) => c.sealed)) {
        sealed++;
        assert.ok((rows[table.id] ?? []).every((row) => !(column in row)), `${table.id}.${column}`);
      }
  }
  assert.ok(sealed > 0);
});

test('what was in a personal column stays on the server when you drop it', async () => {
  const connection = exampleConnection();
  await connection.open('branches', 'Acme', '').make({ name: 'less', parent: null, days: null });
  const schema = connection.open('schema', 'Acme', 'less');
  const drops = { table: 'customer', kind: 'drop', id: 'email' };
  const seals = { table: 'ticket', kind: 'seal', id: 'topic' };
  await schema.change([drops, seals, { table: 'ticket', kind: 'drop', id: 'topic' }]);
  const tables = connection.open('tables', 'Acme', 'less');
  const { rows, log } = await tables.read('customer');
  assert.ok(rows.customer.length && rows.customer.every((row) => !('email' in row)));
  assert.ok(rows.ticket.length && rows.ticket.every((row) => !('topic' in row)));
  assert.ok(log.every(({ row = {} }) => !('email' in row) && !('topic' in row)));
  const { history } = await tables.story('ticket', '1041');
  const topics = history.filter((c) => c.field === 'topic');
  assert.ok(topics.length && topics.every((c) => c.from === null && c.to === null));
  // a new one with that name would open it up again
  const email = { id: 'email', name: 'Email', kind: 'text', width: 150, edit: true };
  await assert.rejects(schema.change([drops, { table: 'customer', kind: 'add', field: email }]), /email is taken already/);
});

/** A branch with a new text column on discounts, and something in it. */
async function noted(connection, name, parent, words) {
  await connection.open('branches', 'Acme', '').make({ name, parent, days: null });
  const schema = connection.open('schema', 'Acme', name);
  if (!parent)
    await schema.change([
      { table: 'discount', kind: 'add', field: { id: 'code', name: 'Code', kind: 'text', width: 150, edit: true } },
    ]);
  for (const [key, to] of Object.entries(words)) await coded(connection, name, key, to);
}
/** Puts something in that column, over what's in it. */
async function coded(connection, branch, key, to) {
  const tables = connection.open('tables', 'Acme', branch);
  const { rows } = await tables.read('discount');
  const from = rows.discount.find((r) => r.key === key).code ?? null;
  await tables.write({ table: 'discount', key, field: 'code', from, to });
}
const branchCalled = async (connection, name) =>
  (await connection.open('branches', 'Acme', '').list()).branches.find((b) => b.name === name);

test('a plan looks at the rows as they are after the change', async () => {
  const connection = exampleConnection();
  await noted(connection, 'codes', null, { 1: 'SPRING' });
  await noted(connection, 'more', 'codes', { 2: 'SPRING' });
  await connection.open('schema', 'Acme', 'more').change([{ table: 'discount', kind: 'unique', id: 'code' }]);
  // one is in the branch and the other in the one it came from
  const twice = /^In there more than once: SPRING\./;
  assert.match((await connection.open('schema', 'Acme', 'more').read()).plan[0].effect, twice);
  assert.match((await branchCalled(connection, 'more')).plan[0].effect, twice);
  // a value the other side got since counts too, and only the merge can see it
  await coded(connection, 'more', '2', 'SUMMER');
  assert.match((await branchCalled(connection, 'more')).plan[0].effect, /no value is there twice/);
  await coded(connection, 'codes', '3', 'SUMMER');
  assert.match((await connection.open('schema', 'Acme', 'more').read()).plan[0].effect, /no value is there twice/);
  assert.match((await branchCalled(connection, 'more')).plan[0].effect, /more than once: SUMMER/);
});

test('a column can go while a branch still has something in it', async () => {
  const connection = exampleConnection();
  await noted(connection, 'codes', null, {});
  await noted(connection, 'more', 'codes', { 2: 'SPRING' });
  await connection.open('schema', 'Acme', 'more').change([{ table: 'discount', kind: 'unique', id: 'code' }]);
  await connection.open('schema', 'Acme', 'codes').change([]);
  const { difference, plan } = await branchCalled(connection, 'more');
  assert.equal(difference[0].cells[0].mine, 'SPRING');
  assert.equal(plan.length, 1);
});

test('a row you put back in a branch is no different', async () => {
  const connection = exampleConnection();
  await noted(connection, 'back', null, { 1: 'SPRING' });
  assert.equal((await branchCalled(connection, 'back')).difference.length, 1);
  await coded(connection, 'back', '1', null);
  assert.deepEqual((await branchCalled(connection, 'back')).difference, []);
});

test('a query that agents use can not go with a branch', () => {
  const query = { id: 'query:find', name: 'find', usedBy: ['triage'], clash: false };
  const branch = { name: 'b', parent: null, difference: [], queries: [query], plan: [], picks: {} };
  const why = (more = {}) => cantMerge([], { ...branch, ...more });
  assert.equal(why(), "triage uses find, and this branch deletes it. Take it off that agent's tools first.");
  // fine when it stays, when nobody uses it, or when what main has wins
  assert.equal(why({ queries: [{ ...query, mine: {} }] }), '');
  assert.equal(why({ queries: [{ ...query, usedBy: [] }] }), '');
  assert.equal(why({ queries: [{ ...query, clash: true }], picks: { 'query:find': 'theirs' } }), '');
  // and what's on main doesn't change yet
  assert.equal(why({ parent: 'other' }), '');
});

test('everything it refuses, it refuses in words', async () => {
  const connection = exampleConnection();
  const of = (service, branch = '', tenant = 'Acme') => connection.open(service, tenant, branch);
  const refuses = (what, words) => assert.rejects(async () => what(), (e) => e instanceof Refused && words.test(e.message), `${words}`);
  const { agents } = await of('agents').list();
  const uid = (name) => agents.find((a) => a.name === name).uid;

  await refuses(() => of('agents').setRunning(999, true), /That agent isn't in Acme any more/);
  await refuses(() => of('agents').make('Nothing'), /no template called Nothing/);
  await refuses(() => of('agents').rename(uid('closer'), 'triage'), /has that name/);
  await refuses(() => of('agents').use(uid('closer')), /closer is in your schema, and your schema is in your code/);
  await refuses(() => of('agents').goBack(uid('closer'), 99), /closer never had a version 99/);
  await refuses(() => of('agents').move(uid('closer'), 'r-1', true), /r-1 doesn't wait for anybody any more/);
  await refuses(() => of('agents').test(uid('triage'), 'nothing', {}), /nothing called nothing to try it on/);
  // one you made yourself starts out careful, and only the schema can change that
  const { templates } = await of('agents').list();
  const made = await of('agents').make(templates[0].name);
  const mine = (await of('agents').list()).agents.find((a) => a.name === made);
  await refuses(() => of('agents').change(mine.uid, { writesAfter: ['ticket.topic'] }), /Only the schema you wrote/);
  await refuses(() => of('agents').change(mine.uid, { tools: ['nothing'] }), /nothing called nothing for an agent to use/);
  await refuses(() => of('agents').change(mine.uid, { models: ['huge'] }), /nothing called huge for an agent to use/);
  await of('agents').change(mine.uid, { models: [] });
  await refuses(() => of('agents').use(mine.uid), /model/i);

  await refuses(() => of('approvals').answer('nothing', true), /doesn't wait for you in Acme any more/);
  await refuses(() => of('runs').judge('r-1', 'Undone'), /no run r-1 in Acme/);
  await refuses(() => of('backups').restore('Tomorrow', 'everything'), /no backup from Tomorrow/);
  await refuses(() => of('backups', '', 'Initech').restore('Today 14:05', 'everything'), /no backup/);

  const branches = of('branches');
  await refuses(() => branches.keep('nothing', 7), /no branch called nothing in Acme/);
  await refuses(() => branches.throwAway('december-refunds'), /december-refunds waits for your answer/);
  for (const name of ['main', 'new', 'new-pricing'])
    await refuses(() => branches.make({ name, parent: null, days: null }), /already, or Studio uses that word/);
  await refuses(() => branches.make({ name: '', parent: null, days: null }), /can't be called “”/);
  await refuses(() => branches.bringBack('new-pricing'), /new-pricing wasn't thrown away/);
  await branches.make({ name: 'kid', parent: 'new-pricing', days: null });
  await refuses(() => branches.throwAway('new-pricing'), /yearly-only was made from it, so it has to go first/);
  await refuses(() => branches.refresh('new-pricing'), /yearly-only/);
  await refuses(() => branches.merge('kid'), /Nothing has changed in it yet/);

  const tables = of('tables');
  await refuses(() => of('tables', 'december-refunds').undo('invoice', 'INV-2207'), /\w/);
  const write = (branch, field, from, to) =>
    of('tables', branch).write({ table: 'ticket', key: '1042', field, from, to });
  await refuses(() => write('december-refunds', 'topic', null, 'billing'), /waits for your answer, so nothing in it changes/);
  await refuses(() => write('', 'arrived', null, '2026-01-01'), /can't change arrived of ticket/);
  await refuses(() => write('', 'status', 'Solved', 'Open'), /Somebody made Status of 1042 In progress while you were typing/);
  await refuses(() => tables.undo('ticket', '1042'), /Somebody changed it after you/);
  await write('', 'draft', (await tables.read('ticket')).rows.ticket.find((r) => r.key === '1042').draft, null);
  await refuses(() => write('', 'draft', 'We found it', 'Hello'), /made Draft of 1042 empty while/);
  const ticket = (await tables.read('ticket')).rows.ticket.find((r) => r.key === '1042');
  await refuses(() => write('', 'status', ticket.status, 'Shut'), /Status can't be Shut/);
  await refuses(() => write('', 'customer', ticket.customer, '9999'), /Customer can't be 9999/);
  const { amount } = (await tables.read('invoice')).rows.invoice.find((r) => r.key === 'INV-2207');
  const owes = (to) => tables.write({ table: 'invoice', key: 'INV-2207', field: 'amount', from: amount, to });
  await refuses(() => owes(-5), /Amount can't be -5/);

  await of('branches').make({ name: 'gone', parent: null, days: null });
  await write('gone', 'topic', (await of('tables', 'gone').read('ticket')).rows.ticket.find((r) => r.key === '1042').topic, 'access');
  await branches.merge('gone');
  await refuses(() => of('tables', 'gone').list(), /gone isn't there any more\. It was merged/);

  const queries = of('queries');
  const saved = { name: 'one', about: '', text: 'source ticket', writes: false, params: {} };
  await refuses(() => queries.run({ text: 'source nothing', params: {} }), /no table called "nothing"/);
  await refuses(() => queries.run({ text: 'source ticket | where status == $which', params: {} }), /\$which is empty/);
  await refuses(() => queries.save({ ...saved, name: '' }), /can't be called nothing/);
  await refuses(() => queries.save({ ...saved, name: 'Two words' }), /can't be called Two words/);
  await refuses(() => queries.save({ ...saved, text: 'source' }), /Which table/);
  const update = { ...saved, name: 'close', text: 'update ticket | where id == 1042 | set status = "solved"' };
  await refuses(() => queries.write(update, []), /can only read until you say it may write/);
  await refuses(() => queries.write({ ...update, writes: true }, []), /The rows changed since you ran it/);
  const odd = { ...update, writes: true, text: 'update ticket | where id == 1042 | set customer = "9999"' };
  const { changes } = await queries.run(odd);
  await refuses(() => queries.write(odd, changes), /Customer can't be 9999, so nothing was written/);

  const schema = of('schema', 'new-pricing');
  const add = (id) => ({ table: 'ticket', kind: 'add', field: { id, name: id, kind: 'text', width: 150, edit: true } });
  await refuses(() => of('schema').change([]), /main only shows it/);
  for (const [edit, words] of [
    [{ table: 'nothing', kind: 'drop', id: 'x' }, /no table called nothing/],
    [{ table: 'ticket', kind: 'limit', id: 'toString' }, /no limit called toString/],
    [add(''), /can't be called nothing/],
    [add('2nd'), /can't be called 2nd/],
    [add('topic'), /topic is taken already/],
    [{ table: 'ticket', kind: 'drop', id: 'nothing' }, /no column called nothing/],
    [{ table: 'ticket', kind: 'drop', id: 'key' }, /part of the key/],
  ])
    await refuses(() => schema.change([edit]), words);
});

test('an agent keeps the query it uses', async () => {
  const connection = exampleConnection();
  const queries = connection.open('queries', 'Acme', '');
  await queries.save({ name: 'mine', about: '', text: 'source ticket', writes: false, params: {} });
  const agents = connection.open('agents', 'Acme', '');
  // one from your schema goes live with your code, so it's one made here
  const { templates } = await agents.list();
  const made = await agents.make(templates[0].name);
  const agent = (await agents.list()).agents.find((a) => a.name === made);
  const others = (await agents.list()).agents.filter((a) => a.uid !== agent.uid && a.tools.includes('search_manuals'));
  assert.equal(others.length, 2);
  await assert.rejects(queries.remove('search_manuals'), new RegExp(`${others[0].name} uses it`));
  await agents.use(agent.uid);
  await queries.remove('mine');
  assert.ok(!(await queries.list()).queries.some((q) => q.name === 'mine'));
});

const topicNow = async (connection) =>
  (await connection.open('tables', 'Acme', '').read('ticket')).rows.ticket.find((r) => r.key === '1042').topic;

test('values that only the example can make', async () => {
  const connection = exampleConnection();
  // a value you made personal in a branch is gone from its history there, and only there
  await connection
    .open('tables', 'Acme', '')
    .write({ table: 'ticket', key: '1042', field: 'topic', from: await topicNow(connection), to: 'access' });
  await connection.open('branches', 'Acme', '').make({ name: 'personal', parent: null, days: null });
  await connection.open('schema', 'Acme', 'personal').change([{ table: 'ticket', kind: 'seal', id: 'topic' }]);
  const topics = async (branch) =>
    (await connection.open('tables', 'Acme', branch).story('ticket', '1042')).history.filter((c) => c.field === 'topic');
  assert.ok((await topics('')).some((c) => c.to));
  const there = await topics('personal');
  assert.ok(there.length && there.every((c) => c.to === null && c.from === null));

  // two people who both changed a text, and one of them emptied it
  await connection.open('branches', 'Acme', '').make({ name: 'texts', parent: null, days: null });
  const text = async (branch, make) => {
    const tables = connection.open('tables', 'Acme', branch);
    const { key, text: from } = (await tables.read('manual')).rows.manual[0];
    await tables.write({ table: 'manual', key, field: 'text', from, to: make(from) });
  };
  await text('', () => null);
  await text('texts', (from) => `${from} And more.`);
  const { difference } = await branchCalled(connection, 'texts');
  assert.equal(difference[0].cells[0].theirs, null);
  assert.equal(difference[0].cells[0].both.trim(), 'And more.');
  // and two people who both wrote in an empty one
  await connection.open('branches', 'Acme', '').make({ name: 'empty', parent: null, days: null });
  await text('', () => 'From main. ');
  await text('empty', () => 'From the branch.');
  const [{ cells }] = (await branchCalled(connection, 'empty')).difference;
  assert.equal(cells[0].both, 'From main. From the branch.');

  const { restore } = connection.open('backups', 'Acme', '');
  assert.match(await restore('Today 14:05', 'everything'), /^A copy as of Today 14:05/);
  assert.match(await restore('Today 14:05', 'tenant'), /^A copy of this tenant as of/);
});

test('new rows only come to main, and not while nobody can see them', (t) => {
  t.mock.timers.enable({ apis: ['setInterval'] });
  const connection = exampleConnection();
  let times = 0;
  connection.onChange(() => times++);
  const watch = (tenant, branch) => connection.open('tables', tenant, branch).watch('ticket');
  watch('Acme', 'new-pricing')();
  globalThis.document = { hidden: true };
  t.after(() => delete globalThis.document);
  const stop = watch('Acme', '');
  t.mock.timers.tick(20000);
  assert.equal(times, 0);
  document.hidden = false;
  t.mock.timers.tick(20000);
  assert.ok(times > 0);
  stop();
  const before = times;
  t.mock.timers.tick(20000);
  assert.equal(times, before);
});

test('a table that counted something goes on without it', async (t) => {
  t.mock.timers.enable({ apis: ['setInterval'] });
  const connection = exampleConnection();
  const branches = connection.open('branches', 'Acme', '');
  await branches.make({ name: 'less', parent: null, days: null });
  await connection.open('schema', 'Acme', 'less').change([{ table: 'manual', kind: 'drop', id: 'helpful' }]);
  await branches.agree('less', true);
  await branches.merge('less');
  const tables = connection.open('tables', 'Acme', '');
  const { rows } = await tables.read('manual');
  assert.ok(rows.manual.length && rows.manual.every((row) => !('helpful' in row)));
  let times = 0;
  connection.onChange(() => times++);
  const stop = tables.watch('manual');
  t.mock.timers.tick(20000);
  stop();
  // nobody writes to a column that's gone
  assert.equal(times, 0);
});
