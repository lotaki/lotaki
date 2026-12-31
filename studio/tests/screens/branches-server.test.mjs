// What the example server does with branches, asked directly. What it refuses, a real one has to refuse too.
import assert from 'node:assert/strict';
import { test } from 'node:test';
// this lets plain Node find '@lotaki/studio' and read TypeScript
import '../../scripts/read-edition.mjs';

const { Refused } = await import('../../core/index.ts');
const { exampleConnection } = await import('../../connections/example/index.ts');
const { editOn, isIn, withEdits, withMore, withoutColumn } = await import('../../plugins/schema/share/index.ts');
const { canKeepEach, cantMerge, chosen, lostWords } = await import('../../plugins/branches/share/index.ts');

const refuses = (does, words) =>
  assert.rejects(does, (e) => {
    assert.ok(e instanceof Refused, String(e));
    assert.match(e.message, words);
    return true;
  });
/** A server of its own, with short words for what the tests do. */
const start = () => {
  const connection = exampleConnection();
  const on = (service, branch = '') => connection.open(service, 'Acme', branch);
  const branches = on('branches');
  const all = async () => (await branches.list()).branches;
  const one = async (name) => (await all()).find((b) => b.name === name);
  const row = async (branch, table, key) => (await on('tables', branch).read(table)).rows[table].find((r) => r.key === key);
  return {
    on,
    branches,
    one,
    row,
    why: async (name) => cantMerge(await all(), await one(name)),
    make: (name, parent = null) => branches.make({ name, parent, days: 7 }),
    set: async (branch, table, key, field, to) =>
      on('tables', branch).write({ table, key, field, from: (await row(branch, table, key))[field] ?? null, to }),
    change: (branch, ...edits) => on('schema', branch).change(edits),
    column: async (table, id) => (await on('tables').list()).find((t) => t.id === table).columns.filter((c) => c.id === id),
    steps: async (name) => (await one(name)).plan.map((s) => `${s.tone}: ${s.effect}`),
  };
};
const add = (id, kind) => ({ table: 'discount', kind: 'add', field: { id, name: id, kind, width: 100, edit: true } });
const drop = (table, id) => ({ table, kind: 'drop', id });

test('a new branch', async () => {
  const { branches, make, one } = start();
  const fine = { name: 'x', parent: null, days: 7 };
  for (const [parts, words] of [
    [{ name: 'new-pricing' }, /There's a branch called new-pricing already/],
    [{ name: '' }, /can't be called “”/],
    [{ name: 'main' }, /called main already, or Studio uses that word/],
    [{ name: 'new' }, /called new already, or Studio uses that word/],
    [{ name: 'Hello @ /x' }, /Use small letters, digits and dashes/],
    [{ parent: '' }, /no branch called  in Acme/],
    [{ parent: 'nope' }, /no branch called nope in Acme/],
    [{ parent: 'december-refunds' }, /waits for your answer/],
    [{ days: -4 }, /a whole number of days/],
    [{ days: NaN }, /a whole number of days/],
  ])
    await refuses(() => branches.make({ ...fine, ...parts }), words);
  await branches.make({ ...fine, days: null });
  await refuses(() => branches.keep('x', 1.5), /a whole number of days/);
  await branches.keep('x', 30);
  assert.equal((await one('x')).days, 30);

  // one from the other, 16 deep
  for (let n = 1; n <= 16; n++) await make(`b${n}`, n > 1 ? `b${n - 1}` : null);
  await refuses(() => make('b17', 'b16'), /Branches can be 16 deep, and b16 is the last of those/);
});

test('bringing one back', async () => {
  const { branches, one, on } = start();
  await branches.throwAway('yearly-only');
  await branches.throwAway('new-pricing');
  // it would hang from nothing, and what's merged in it would go nowhere
  await refuses(() => branches.bringBack('yearly-only'), /new-pricing, which it was made from, is thrown away. Bring that one back first/);
  await branches.bringBack('new-pricing');
  await branches.bringBack('yearly-only');
  assert.equal((await one('yearly-only')).gone, undefined);
  await refuses(() => branches.bringBack('yearly-only'), /wasn't thrown away/);

  await branches.throwAway('yearly-only');
  await branches.choose('new-pricing', 'invoice INV-2271', 'mine');
  await branches.merge('new-pricing');
  await refuses(() => branches.bringBack('new-pricing'), /new-pricing wasn't thrown away/);
  await refuses(() => branches.bringBack('yearly-only'), /new-pricing, which it was made from, was merged/);

  // one that belonged to an approval goes with the answer
  await on('approvals').answer('refunds', false);
  await refuses(() => branches.bringBack('december-refunds'), /belonged to an approval, and that was answered/);
});

test('a choice counts for what you saw', async () => {
  const { branches, make, set, row, why, one } = start();
  const id = 'customer 13';
  await make('x');
  await set('x', 'customer', '13', 'plan', 'Business');
  await refuses(() => branches.choose('x', id, 'mine'), /nothing to choose for customer 13 any more/);
  await set('', 'customer', '13', 'plan', 'Free');
  await refuses(() => branches.choose('x', id, 'up'), /only one of the two can stay/);
  await refuses(() => branches.choose('x', id, 'each'), /Both sides changed the same thing in customer 13/);
  await refuses(() => branches.choose('x', 'nope', 'mine'), /nothing to choose for nope/);
  await branches.choose('x', id, 'mine');
  assert.deepEqual([await why('x'), (await one('x')).picks], ['', { [id]: 'mine' }]);
  // main has something else by now, and nobody saw that
  await set('', 'customer', '13', 'plan', 'Team');
  assert.deepEqual((await one('x')).picks, {});
  await refuses(() => branches.merge('x'), /main changed 1 row that this branch changed too/);
  assert.equal((await row('', 'customer', '13')).plan, 'Team');

  // the same when it's the branch that changes, so a new edit isn't dropped with the old one
  await branches.choose('x', id, 'theirs');
  await set('x', 'customer', '13', 'name', 'Newest name');
  await refuses(() => branches.refresh('x'), /main changed 1 row/);
  // also when it's the same column that changes again
  await branches.choose('x', id, 'theirs');
  await set('x', 'customer', '13', 'plan', 'Free');
  assert.deepEqual((await one('x')).picks, {});
  await branches.choose('x', id, 'mine');
  await branches.refresh('x');
  assert.deepEqual([(await row('x', 'customer', '13')).name, (await one('x')).picks], ['Newest name', {}]);
});

test('a choice is for one column', async () => {
  const { choiceOf } = await import('../../connections/example/space.ts');
  const row = (id) => ({ cells: [{ field: { id }, before: 'a', mine: 'b', theirs: 'c' }] });
  assert.equal(choiceOf(row('plan')), choiceOf(row('plan')));
  assert.notEqual(choiceOf(row('plan')), choiceOf(row('name')));
});

test('a choice for a saved query', async () => {
  const { branches, make, on, why } = start();
  const about = async (branch) => (await on('queries', branch).list()).queries.find((q) => q.name === 'paid_twice');
  const says = async (branch, words) => on('queries', branch).save({ ...(await about(branch)), about: words });
  await make('x');
  await says('x', 'From the branch');
  await says('', 'From main');
  await refuses(() => branches.choose('x', 'query:paid_twice', 'each'), /only one of the two/);
  await branches.choose('x', 'query:paid_twice', 'mine');
  assert.equal(await why('x'), '');
  await says('', 'Nobody saw this');
  assert.match(await why('x'), /main changed 1 query/);
  await branches.choose('x', 'query:paid_twice', 'theirs');
  await says('x', 'A new one from the branch');
  assert.match(await why('x'), /main changed 1 query/);
  await branches.choose('x', 'query:paid_twice', 'theirs');
  await branches.merge('x');
  assert.equal((await about('')).about, 'Nobody saw this');
});

test('what a choice brings', async () => {
  // main says $95.00 and Paid twice, and the branch $86.00 and Open
  for (const [side, status, amount] of [
    ['mine', 'Open', 86],
    ['theirs', 'Paid twice', 95],
    ['each', 'Paid twice', 86],
  ]) {
    const { branches, row } = start();
    await branches.throwAway('yearly-only');
    await branches.choose('new-pricing', 'invoice INV-2271', side);
    await branches.merge('new-pricing');
    const now = await row('', 'invoice', 'INV-2271');
    assert.deepEqual([now.status, Math.round(now.amount)], [status, amount], side);
  }
});

test('a row with a column that merges and one that does not', () => {
  const merges = { field: { id: 'tags' }, before: 'one', mine: 'one, two', theirs: 'one, three', both: 'one, three, two' };
  const status = { field: { id: 'status' }, before: 'Open', mine: 'Paid', theirs: 'Open' };
  // what merges keeps both, whatever you choose
  for (const side of ['mine', 'theirs', 'each']) assert.equal(chosen(merges, side), 'one, three, two');
  assert.deepEqual(['mine', 'theirs', 'each'].map((side) => chosen(status, side)), ['Paid', 'Open', 'Paid']);
  // so it isn't in the way of both edits
  assert.equal(canKeepEach({ cells: [merges, status] }), true);
  assert.equal(canKeepEach({ cells: [merges, { ...status, theirs: 'Late' }] }), false);
  // what's lost is named in every row, chosen or not
  const row = (id, field, clash) => ({ id, table: 'invoice', clash, cells: [status, { ...status, field: { id: field }, lost: true }] });
  assert.equal(
    lostWords({ parent: null, difference: [row('invoice 1', 'note', true), row('invoice 2', 'due', false), row('invoice 3', 'note', false)], picks: { 'invoice 1': 'mine' } }),
    "main doesn't have the invoice.note and the invoice.due this branch wrote in any more, so that isn't kept.",
  );
});

test('every edit keeps a name', async () => {
  const { branches, set, on } = start();
  await branches.throwAway('yearly-only');
  // Jo changed the plan of this one in the branch, and you did after that
  await set('new-pricing', 'customer', '17', 'plan', 'Free');
  await branches.choose('new-pricing', 'invoice INV-2271', 'mine');
  await branches.merge('new-pricing');
  const who = async (table, key, field) => (await on('tables').story(table, key)).history.filter((c) => c.field === field && /merged from new-pricing/.test(c.note)).map((c) => c.by);
  assert.deepEqual(await who('customer', '17', 'plan'), ['You']);
  assert.deepEqual(await who('customer', '13', 'plan'), ['Jo']);
  // only main changed the status, so it's you who puts that back
  assert.deepEqual([await who('invoice', 'INV-2271', 'amount'), await who('invoice', 'INV-2271', 'status')], [['Jo'], ['You']]);
});

test('the schema on both sides', async () => {
  const { branches, make, change, why, column, steps, on } = start();
  for (const name of ['a', 'b', 'c', 'd']) await make(name);
  await change('a', add('note', 'text'));
  await change('b', add('note', 'date'));
  await change('c', add('note', 'text'));
  await branches.merge('a');
  // the same name for something else
  assert.deepEqual(await steps('b'), ["stuck: main got a discount.note of its own since, and it isn't the same. Take this one back and give it another name."]);
  await refuses(() => branches.merge('b'), /can’t go in like this/);
  const inB = (await on('tables', 'b').list()).find((t) => t.id === 'discount').columns.filter((c) => c.id === 'note');
  assert.deepEqual(inB.map((c) => c.kind), ['date']);
  // and the same column twice is one
  assert.equal(await why('c'), '');
  await branches.merge('c');
  assert.deepEqual((await column('discount', 'note')).map((c) => c.kind), ['text']);

  // a change to a column that's gone by now
  await change('d', { table: 'discount', kind: 'unique', id: 'state' }, { table: 'discount', kind: 'seal', id: 'state' });
  await make('e');
  await change('e', drop('discount', 'state'));
  await branches.agree('e', true);
  await branches.merge('e');
  assert.deepEqual(await steps('d'), Array(2).fill('stuck: main has no discount.state any more. Take this back.'));
  // one of its own isn't there yet, and that's fine
  await make('f');
  await change('f', add('extra', 'text'), { table: 'discount', kind: 'unique', id: 'extra' });
  assert.ok((await steps('f')).every((s) => !/^stuck/.test(s)), await steps('f'));
});

test('the same column on both sides, and what comes after that', async () => {
  const s = start();
  const { branches, make, change, set, row, column, steps } = s;
  const note = add('note', 'text');
  await make('k');
  await make('a');
  await change('k', note);
  await change('a', note);
  await set('k', 'discount', '3', 'note', 'from k');
  await branches.merge('a');
  assert.deepEqual(await steps('k'), ['fine: main has the same change already, so nothing happens there.']);

  // the branch can go on, and what's new is still looked at
  await change('k', note, add('other', 'text'));
  await refuses(() => change('k', note, add('other', 'text'), add('state', 'text')), /state is taken already/);
  await refuses(() => change('k', note, add('other', 'text'), note), /note is taken already/);
  // taking it back takes nothing away, because main has it as well
  const inK = async () => (await s.on('tables', 'k').list()).find((t) => t.id === 'discount').columns.filter((c) => c.id === 'note');
  await change('k', add('other', 'text'));
  assert.deepEqual([(await inK()).length, (await row('k', 'discount', '3')).note], [1, 'from k']);
  await branches.merge('k');
  assert.equal((await row('', 'discount', '3')).note, 'from k');
  assert.equal((await column('discount', 'note')).length, 1);
  // what main does to it after that counts in a branch that adds it as well
  const late = start();
  for (const name of ['k', 'a']) {
    await late.make(name);
    await late.change(name, note, ...(name === 'a' ? [{ table: 'discount', kind: 'seal', id: 'note' }] : []));
  }
  await late.branches.merge('a');
  const seen = (await late.on('tables', 'k').list()).find((t) => t.id === 'discount').columns.filter((c) => c.id === 'note');
  assert.deepEqual(seen.map((c) => c.sealed), [true]);
});

test('a column both added, and one of them dropped again', async () => {
  const { branches, make, change, set, steps, column, row, one } = start();
  const note = add('note', 'text');
  for (const name of ['k', 'empty', 'a']) {
    await make(name);
    await change(name, note);
  }
  await set('k', 'discount', '3', 'note', 'from k');
  await branches.merge('a');
  await make('d');
  await change('d', drop('discount', 'note'));
  await branches.agree('d', true);
  await branches.merge('d');
  // a write in another column stays, so nobody is told that it goes
  await set('empty', 'discount', '3', 'name', 'Another name');
  await change('empty', note, { ...note, table: 'customer' });
  await set('empty', 'customer', '13', 'note', 'In another table');
  const used = 'stuck: main had a discount.note and dropped it, so that name is used up. Take this one back and give it another name.';
  assert.deepEqual([await steps('k'), (await steps('empty')).slice(0, 1)], [[`${used} What this branch wrote in it goes with it.`], [used]]);
  await refuses(() => branches.merge('k'), /can’t go in like this/);
  assert.equal((await row('k', 'discount', '3')).note, 'from k');
  await branches.takeBack('k', note);
  assert.deepEqual((await one('k')).difference, []);
  // and one it adds and drops itself is dropped on main too
  await change('empty', add('brief', 'text'), drop('discount', 'brief'));
  assert.match((await steps('empty'))[1], /^loses: /);
  await branches.agree('empty', true);
  await branches.merge('empty');
  assert.deepEqual(await column('discount', 'brief'), []);
});

test('the same change on both sides', async () => {
  const { branches, make, change, steps, why, column, on } = start();
  const same = [
    { table: 'discount', kind: 'limit', id: 'factor' },
    { table: 'discount', kind: 'seal', id: 'name' },
    drop('discount', 'starts'),
  ];
  for (const name of ['k', 'a']) {
    await make(name);
    await change(name, ...same);
    await branches.agree(name, true);
  }
  await branches.merge('a');
  assert.deepEqual(await steps('k'), same.map(() => 'fine: main has the same change already, so nothing happens there.'));
  assert.equal(await why('k'), '');
  await branches.merge('k');
  // main has each of them once
  assert.deepEqual((await on('schema').read()).edits.filter((e) => e.table === 'discount'), same);
  assert.deepEqual([(await column('discount', 'name'))[0].sealed, await column('discount', 'starts')], [true, []]);
});

test('unique on both sides', async () => {
  const { branches, make, change, steps, row, set } = start();
  const unique = { table: 'discount', kind: 'unique', id: 'name' };
  for (const name of ['k', 'a']) {
    await make(name);
    await change(name, unique);
  }
  await branches.merge('a');
  assert.deepEqual(await steps('k'), ['fine: main has the same change already, so nothing happens there.']);
  // the rows of the branch go in as well, so they're looked at
  const { name } = await row('k', 'discount', '2');
  await set('k', 'discount', '1', 'name', name);
  assert.deepEqual(await steps('k'), [`stuck: In there more than once: ${name}. Change those first.`]);
  await refuses(() => branches.merge('k'), /can’t go in like this/);
});

test('taking back a column takes back what was done to it', async () => {
  const { branches, make, change, on, set, row, steps, one } = start();
  const [note, other] = [add('note', 'text'), add('other', 'text')];
  const seal = { table: 'discount', kind: 'seal', id: 'note' };
  const own = async (name) => (await on('schema', name).read()).own;
  await make('k');
  await change('k', note, other, { table: 'discount', kind: 'limit', id: 'factor' }, { table: 'discount', kind: 'seal', id: 'name' }, seal);
  await set('k', 'discount', '3', 'other', 'stays');
  await set('k', 'discount', '3', 'note', 'goes');
  await branches.takeBack('k', note);
  assert.deepEqual((await own('k')).map((e) => e.kind), ['add', 'limit', 'seal']);
  assert.equal((await row('k', 'discount', '3')).other, 'stays');
  assert.deepEqual((await one('k')).difference.flatMap((d) => d.cells.map((c) => c.field.id)), ['other']);
  // but not when the other side has the column too: then the branch still seals that one
  await make('p');
  await make('c', 'p');
  await change('p', note);
  await make('d');
  await change('d', note, seal);
  await make('m');
  await change('m', note);
  await branches.merge('m');
  await branches.takeBack('d', note);
  assert.deepEqual(await own('d'), [{ ...seal, of: note.field }]);
  assert.match((await steps('d'))[0], /^fine: Seals it/);
});

test('taking back a column leaves the ones with its name alone', async () => {
  const { branches, make, change, on } = start();
  const kinds = async (name) => (await on('schema', name).read()).own.map((e) => `${e.kind} ${e.table}.${e.id ?? e.field.id}`);
  const seal = { table: 'discount', kind: 'seal', id: 'note' };
  await make('p');
  await make('k', 'p');
  // another table has one of that name, and a limit can have it too
  const theirs = { ...add('note', 'text'), table: 'customer' };
  await change('k', add('note', 'text'), seal, theirs, add('factor', 'text'), { table: 'discount', kind: 'limit', id: 'factor' });
  await branches.takeBack('k', add('note', 'text'));
  await branches.takeBack('k', add('factor', 'text'));
  assert.deepEqual(await kinds('k'), ['add customer.note', 'limit discount.factor']);
  // one that was dropped again goes with the drop
  await change('k', add('note', 'text'), drop('discount', 'note'));
  await branches.takeBack('k', add('note', 'text'));
  assert.deepEqual(await kinds('k'), []);
  // the parent has the same column, so the seal is for that one. main doesn't have it
  await change('k', add('note', 'text'), seal);
  await change('p', theirs);
  await branches.takeBack('k', add('note', 'text'));
  assert.deepEqual(await kinds('k'), []);
  await change('k', add('note', 'text'), seal);
  await change('p', add('note', 'text'));
  await branches.takeBack('k', add('note', 'text'));
  assert.deepEqual(await kinds('k'), ['seal discount.note']);

  // it's still the same column when the parent made it personal
  await change('k');
  await change('p');
  await change('k', add('note', 'text'), { table: 'discount', kind: 'unique', id: 'note' });
  await change('p', add('note', 'text'), seal);
  await branches.takeBack('k', add('note', 'text'));
  assert.deepEqual(await kinds('k'), ['unique discount.note']);

  // main has another column of that name, and the seal wasn't for that one
  await make('x');
  await change('x', add('note', 'text'), seal);
  await make('date');
  await change('date', add('note', 'date'));
  await branches.merge('date');
  await branches.takeBack('x', add('note', 'text'));
  assert.deepEqual(await kinds('x'), []);
});

test('a column that is gone can not be changed as if it were there', async () => {
  const { branches, make, change } = start();
  await make('k');
  await change('k', add('note', 'text'));
  await make('a');
  await change('a', add('note', 'text'));
  await branches.merge('a');
  await make('d');
  await change('d', drop('discount', 'note'));
  await branches.agree('d', true);
  await branches.merge('d');
  await refuses(() => change('k', add('note', 'text'), { table: 'discount', kind: 'seal', id: 'note' }), /no column called note/);
});

/** p adds a text, k and a branch of k use it, and then p has a date with that name instead. */
const replaced = async () => {
  const all = start();
  const { branches, make, change, on } = all;
  const [text, date] = [add('note', 'text'), add('note', 'date')];
  const on1 = (kind) => ({ table: 'discount', kind, id: 'note' });
  await make('p');
  await change('p', text);
  await make('k', 'p');
  return {
    ...all,
    text,
    date,
    on1,
    replace: async () => {
      await branches.takeBack('p', text);
      await change('p', date);
    },
    noteOf: async (name) => (await on('schema', name).read()).tables.find((t) => t.id === 'discount').columns.find((c) => c.id === 'note'),
    kinds: async (name) => (await on('schema', name).read()).own.map((e) => `${e.kind} ${e.of?.kind ?? ''}`.trim()),
    lost: async (name) => (await cellsOf(all, name)).map((c) => `${c.field.kind} ${c.mine}${c.lost ? ' lost' : ''}`),
  };
};
const cellsOf = async ({ one }, name) => (await one(name)).difference.flatMap((d) => d.cells);

test('what a branch did to a column is not for another one that gets its name', async () => {
  const { branches, make, change, steps, why, replace, noteOf, kinds, on1, date } = await replaced();
  await change('k', on1('seal'), on1('unique'));
  await make('g', 'k');
  await change('g', on1('drop'));
  assert.deepEqual(await kinds('k'), ['seal text', 'unique text']);
  assert.equal(await noteOf('g'), undefined);
  await replace();
  const stuck = 'stuck: p has another discount.note now, and this was for the one before it. Take this back.';
  assert.deepEqual(await steps('k'), [stuck, stuck]);
  assert.deepEqual(await noteOf('k'), date.field);
  // a branch of that one is no different, and dropping what's gone has nothing left to do
  assert.deepEqual(await steps('g'), ['fine: k has another discount.note now, and this was for the one before it, so nothing is left to drop.']);
  assert.deepEqual(await noteOf('g'), date.field);
  assert.equal(await why('g'), '');
  await branches.merge('g');
  assert.deepEqual(await kinds('k'), ['seal text', 'unique text']);
  assert.match(await why('k'), /can’t go in like this/);
  await refuses(() => branches.merge('k'), /can’t go in like this/);

  // the new one can have the same, and that's another change
  await change('k', { ...on1('seal'), of: add('note', 'money').field }, on1('unique'));
  assert.deepEqual(await kinds('k'), ['seal date', 'unique date']);
  assert.equal((await noteOf('k')).sealed, true);
  await branches.merge('k');
  await branches.merge('p');
  assert.deepEqual(await noteOf(''), { ...date.field, sealed: true });
});

test('an old change next to a new one, and when the first column is back', async () => {
  const { branches, change, steps, replace, noteOf, kinds, on, on1, text, date } = await replaced();
  await change('k', on1('seal'));
  await replace();
  const [old] = (await on('schema', 'k').read()).own;
  await change('k', old, on1('seal'));
  assert.deepEqual(await kinds('k'), ['seal text', 'seal date']);
  assert.deepEqual((await steps('k')).map((s) => s.slice(0, 5)), ['stuck', 'fine:']);
  await branches.takeBack('k', old);
  assert.deepEqual(await kinds('k'), ['seal date']);
  await change('k', on1('drop'));
  assert.match((await steps('k'))[0], /^loses/);
  assert.equal(await noteOf('k'), undefined);

  await change('k', on1('seal'));
  await branches.takeBack('p', date);
  await change('p', text);
  assert.deepEqual(await steps('k'), ['stuck: p has another discount.note now, and this was for the one before it. Take this back.']);
  await branches.takeBack('p', text);
  await change('p', date);
  assert.equal((await noteOf('k')).sealed, true);
});

test('words do not end up in another column with the same name', async () => {
  const { branches, make, set, row, one, on, replace, lost, why } = await replaced();
  await set('k', 'discount', '1', 'note', 'my words');
  await set('k', 'discount', '1', 'note', 'my last words');
  await set('k', 'discount', '2', 'note', 'more words');
  await make('g', 'k');
  await set('g', 'discount', '3', 'note', 'from below');
  await replace();
  for (const name of ['k', 'g']) assert.equal((await row(name, 'discount', '1')).note, undefined);
  assert.deepEqual(await lost('k'), ['text my last words lost', 'text more words lost']);
  assert.deepEqual(await lost('g'), ['text from below lost']);
  assert.equal(lostWords(await one('k')), "p doesn't have the discount.note this branch wrote in any more, so that isn't kept.");
  // the new one can be written in, also in the same row, and taking that back doesn't bring the words
  await set('k', 'discount', '1', 'note', '2027-03-01');
  assert.deepEqual(await lost('k'), ['date 2027-03-01', 'text my last words lost', 'text more words lost']);
  await on('tables', 'k').undo('discount', '1');
  assert.equal((await row('k', 'discount', '1')).note, null);
  await set('k', 'discount', '1', 'note', '2027-04-01');
  await branches.merge('g');
  assert.equal(await why('k'), '');
  await branches.merge('k');
  await branches.merge('p');
  assert.deepEqual([(await row('', 'discount', '1')).note, (await row('', 'discount', '2')).note, (await row('', 'discount', '3')).note], ['2027-04-01', undefined, undefined]);
});

test('bringing a branch up to date leaves the words behind', async () => {
  const { branches, set, row, replace, lost } = await replaced();
  await set('k', 'discount', '1', 'note', 'my words');
  await set('k', 'discount', '1', 'state', 'Ended');
  await replace();
  await branches.refresh('k');
  assert.deepEqual(await lost('k'), ['choice Ended']);
  assert.equal((await row('k', 'discount', '1')).note, undefined);
});

test('when main got the other column', async () => {
  const { branches, make, change, set, row, on1, steps, noteOf, lost, text, date } = await replaced();
  await change('k', on1('seal'));
  await set('k', 'discount', '1', 'note', 'my words');
  await make('d');
  await change('d', date);
  await set('d', 'discount', '1', 'note', '2027-03-01');
  await branches.merge('d');
  await set('', 'discount', '2', 'note', '2027-05-01');
  // p still has its own, and it doesn't show what main wrote in the other one
  await make('late');
  await change('p', text, on1('unique'));
  assert.equal((await row('p', 'discount', '2')).note, undefined);
  await branches.takeBack('p', text);
  assert.deepEqual(await noteOf('k'), date.field);
  assert.deepEqual(await steps('k'), ['stuck: p has another discount.note now, and this was for the one before it. Take this back.']);
  assert.deepEqual(await lost('k'), ['text my words lost']);
  assert.equal((await row('late', 'discount', '2')).note, '2027-05-01');
});

test('what a page says about the column does not count', async () => {
  const { change, on, on1, text } = await replaced();
  const name = { table: 'discount', kind: 'seal', id: 'name' };
  await change('k', { ...on1('unique'), of: add('note', 'money').field }, { ...name, of: text.field });
  assert.deepEqual((await on('schema', 'k').read()).own, [{ ...on1('unique'), of: text.field }, name]);
});

test('a column that was dropped keeps what was written in it', async () => {
  const { change, set, lost, on1 } = await replaced();
  await set('k', 'discount', '1', 'note', 'my words');
  await change('k', on1('drop'));
  assert.deepEqual(await lost('k'), ['text my words']);
});

test('what main has in a column is not in the one of a branch with that name', async () => {
  const { branches, make, change, set, row } = await replaced();
  await make('x');
  await change('x', add('note', 'date'));
  await set('p', 'discount', '1', 'note', 'words from p');
  await branches.throwAway('k');
  await branches.merge('p');
  assert.equal((await row('', 'discount', '1')).note, 'words from p');
  await set('', 'discount', '2', 'note', 'words from main');
  await branches.refresh('x');
  assert.deepEqual([(await row('x', 'discount', '1')).note, (await row('x', 'discount', '2')).note], [undefined, undefined]);
});

test('a branch that adds the column itself and takes it back', async () => {
  const { branches, change, set, replace, lost, kinds, on1, row, text } = await replaced();
  await change('k', on1('unique'));
  await set('k', 'discount', '1', 'note', 'for p');
  await branches.takeBack('p', text);
  // its own is another one, and only what was for that one goes with it
  const mine = add('note', 'link');
  await change('k', { ...on1('unique'), of: text.field }, mine, on1('seal'));
  await set('k', 'discount', '2', 'note', 'for mine');
  assert.deepEqual(await kinds('k'), ['unique text', 'add', 'seal link']);
  await branches.takeBack('k', mine);
  assert.deepEqual(await kinds('k'), ['unique text']);
  assert.deepEqual(await lost('k'), ['text for p lost']);
  await change('p', text);
  assert.equal((await row('k', 'discount', '1')).note, 'for p');
  await replace();
  assert.equal((await row('k', 'discount', '1')).note, undefined);
});

test('who wrote it, when somebody else wrote in the one before it', async () => {
  const { worldOf } = await import('../../connections/example/world.ts');
  const { branchOf, editBranch, makeBranch, merge, write } = await import('../../connections/example/space.ts');
  const { change } = await import('../../connections/example/log.ts');
  const [text, date] = [add('note', 'text'), add('note', 'date')];
  const has = (space, edit) => editBranch(space, 'p', { schema: [edit] });
  const wrote = (space, by, to) => write(space, 'k', [change({ table: 'discount', row: { key: '1' }, field: 'note', to, by })]);
  let space = makeBranch(worldOf('Acme').space, { name: 'p', parent: null, days: 7 });
  space = makeBranch(has(space, date), { name: 'k', parent: 'p', days: 7 });
  space = has(wrote(space, 'Mika', '2027-03-01'), text);
  space = merge(has(wrote(space, 'Jo', 'later words'), date), 'k');
  assert.deepEqual(branchOf(space, 'p').own.map((c) => [c.by, c.to, c.of]), [['Mika', '2027-03-01', date.field]]);
  // a value that knows its column keeps it, wherever it's written
  const [known] = branchOf(wrote(has(space, text), 'Jo', 'words'), 'k').own.slice(-1);
  assert.deepEqual(branchOf(write(space, 'p', [known]), 'p').own.at(-1).of, text.field);
});

const ownOf = async ({ on }, name) => (await on('schema', name).read()).own;

test('words of a column that was dropped, brought up to date or undone', async () => {
  const s = await replaced();
  await s.set('k', 'discount', '1', 'note', 'my words');
  await s.set('k', 'discount', '2', 'note', 'first');
  await s.set('k', 'discount', '2', 'note', 'second');
  await s.change('k', s.on1('drop'));
  await s.on('tables', 'k').undo('discount', '2');
  await s.branches.refresh('k');
  await s.replace();
  assert.deepEqual([(await s.row('k', 'discount', '1')).note, (await s.row('k', 'discount', '2')).note], [undefined, undefined]);
  assert.deepEqual(await s.lost('k'), ['text my words lost', 'text first lost']);
  await s.branches.merge('k');
  await s.branches.merge('p');
  assert.deepEqual([(await s.row('', 'discount', '1')).note, (await s.row('', 'discount', '2')).note], [undefined, undefined]);
});

test('both sides have a column with that name, and it is not the same one', async () => {
  const { branches, make, change, set, row, one, on } = start();
  const [a, b] = [{ Low: '#fff', High: '#fff' }, { Low: '#fff', Normal: '#fff', High: '#fff' }].map((choices) => ({
    ...add('note', 'choice'),
    field: { ...add('note', 'choice').field, choices },
  }));
  await make('p');
  await make('k', 'p');
  await change('k', a);
  await set('k', 'discount', '1', 'note', 'High');
  await set('k', 'discount', '2', 'note', 'Low');
  await change('p', b);
  await set('p', 'discount', '1', 'note', 'High');
  await set('p', 'discount', '2', 'note', 'Normal');
  // what the other side has is in another column, so there's nothing to choose
  assert.deepEqual((await one('k')).difference.map((d) => [d.clash, d.since, d.cells.map((c) => [c.before, c.mine, c.theirs])]), [
    [false, 1, [[null, 'High', null]]],
    [false, 1, [[null, 'Low', null]]],
  ]);
  await branches.refresh('k');
  assert.deepEqual([(await row('k', 'discount', '1')).note, (await row('k', 'discount', '2')).note], ['High', 'Low']);
  await on('tables', 'k').undo('discount', '2');
  assert.equal((await row('k', 'discount', '2')).note, null);
});

test('personal, and then the branch adds that very column itself', async () => {
  const s = await replaced();
  const { branches, change, steps, noteOf, on1, text } = s;
  await change('k', on1('seal'), on1('unique'));
  await branches.takeBack('p', text);
  await change('k', ...(await ownOf(s, 'k')), text);
  assert.match((await steps('k'))[0], /^fine: Seals it/);
  assert.equal((await noteOf('k')).sealed, true);
  await branches.merge('k');
  assert.equal((await noteOf('p')).sealed, true);
});

test('adding a column again is a no to dropping it', async () => {
  const s = await replaced();
  const { branches, make, change, noteOf, kinds, steps, on1, text } = s;
  await change('k', on1('drop'));
  await branches.takeBack('p', text);
  await change('k', ...(await ownOf(s, 'k')), text);
  assert.deepEqual(await kinds('k'), ['add']);
  assert.deepEqual(await noteOf('k'), text.field);
  // a branch below can do the same to it, and bring it in one that still has the old drop
  await make('c', 'k');
  await change('c', on1('drop'));
  assert.equal(await noteOf('c'), undefined);
  assert.match((await steps('c'))[0], /^loses/);
  await change('p', text);
  await change('k', on1('drop'));
  await branches.takeBack('p', text);
  await change('c', text);
  assert.deepEqual(await noteOf('c'), text.field);
  await branches.merge('c');
  assert.deepEqual(await kinds('k'), ['add']);
  assert.deepEqual(await noteOf('k'), text.field);
});

test('a drop goes along with the column, whatever was dropped before', async () => {
  const { branches, make, change, set, noteOf, kinds, steps, why, one, row, on1, text } = await replaced();
  await change('k', on1('drop'));
  await branches.takeBack('p', text);
  await make('c', 'k');
  await change('c', text);
  await set('c', 'discount', '1', 'note', 'secret');
  await make('g', 'c');
  await change('g', on1('drop'));
  await branches.agree('g', true);
  await branches.merge('g');
  assert.deepEqual(await kinds('c'), ['add', 'drop text']);
  assert.equal(await noteOf('c'), undefined);
  assert.match((await steps('c'))[1], /^loses/);
  assert.match(await why('c'), /loses data/);
  await branches.agree('c', true);
  await branches.merge('c');
  assert.deepEqual(await kinds('k'), ['add', 'drop text']);
  assert.equal(await noteOf('k'), undefined);
  await branches.agree('k', true);
  await branches.merge('k');
  await branches.agree('p', true);
  await branches.merge('p');
  assert.equal(await noteOf(''), undefined);
  assert.equal((await row('', 'discount', '1')).note, undefined);
  assert.equal((await one('p')).gone, 'Merged');
});

test('the same column on main, dropped there as well', async () => {
  const { branches, make, change, noteOf, steps, on1, text } = await replaced();
  await branches.throwAway('k');
  await make('m');
  await change('m', text);
  await change('p', text, on1('drop'));
  await branches.merge('m');
  await make('m2');
  await change('m2', on1('drop'));
  await branches.agree('m2', true);
  await branches.merge('m2');
  assert.equal(await noteOf('p'), undefined);
  assert.match((await steps('p'))[0], /^stuck: main had a discount\.note and dropped it/);
});

test('a value that is the same as the one in another column', async () => {
  const { branches, make, change, set, row, lost } = await replaced();
  await branches.throwAway('k');
  await make('x', 'p');
  await change('p');
  await change('x', add('note', 'link'));
  await change('p', add('note', 'text'));
  await set('p', 'discount', '1', 'note', 'High');
  await set('p', 'discount', '1', 'name', 'From p');
  await branches.refresh('x');
  await set('x', 'discount', '1', 'note', 'High');
  assert.deepEqual(await lost('x'), ['link High']);
  // when there is something to choose, it's only about what both have
  await set('x', 'discount', '1', 'name', 'From x');
  await set('p', 'discount', '1', 'name', 'From p again');
  await set('p', 'discount', '1', 'note', 'Low');
  await set('p', 'discount', '1', 'state', 'Ended');
  const [d] = (await branches.list()).branches.find((b) => b.name === 'x').difference;
  assert.deepEqual([d.clash, d.cells.map((c) => c.field.id), d.cells[0].theirs], [true, ['note', 'name', 'state'], null]);
  await branches.choose('x', 'discount 1', 'mine');
  await set('x', 'discount', '2', 'name', 'From x');
  await set('p', 'discount', '2', 'name', 'From p');
  await set('p', 'discount', '2', 'note', 'Low');
  const two = (await branches.list()).branches.find((b) => b.name === 'x').difference[1];
  assert.deepEqual([two.clash, two.cells.map((c) => c.field.id)], [true, ['name']]);
  await branches.choose('x', 'discount 2', 'mine');
  await branches.refresh('x');
  assert.equal((await row('x', 'discount', '1')).note, 'High');
});

test('taking back one of two columns with the same name', async () => {
  const { branches, change, set, lost, text } = await replaced();
  await change('k');
  await change('p');
  await change('k', text, { ...text, table: 'customer' });
  await set('k', 'discount', '1', 'note', 'goes');
  await set('k', 'customer', '13', 'note', 'stays');
  await branches.takeBack('k', text);
  assert.deepEqual(await lost('k'), ['text stays']);
});

test('unique in a branch that waits', async () => {
  const s = await replaced();
  await s.change('p', s.text, s.on1('unique'));
  await s.branches.throwAway('k');
  await s.branches.merge('p');
  const { edits } = await s.on('schema', 'december-refunds').read();
  assert.ok(editOn(edits, 'discount', 'unique', await s.noteOf('december-refunds')));
});

test('what Tables marks as changed', async () => {
  const s = await replaced();
  await s.set('k', 'discount', '1', 'note', 'my words');
  assert.deepEqual((await s.on('tables', 'k').read('discount')).differs, { 'discount 1 note': null });
  await s.replace();
  assert.deepEqual((await s.on('tables', 'k').read('discount')).differs, {});
});

test('words that were undone, or changed, or personal, in a column that is gone', async () => {
  const { branches, change, set, on, on1, one, why, replace, text } = await replaced();
  await set('p', 'discount', '1', 'note', 'from p');
  await branches.refresh('k');
  await set('k', 'discount', '1', 'note', 'x');
  await on('tables', 'k').undo('discount', '1');
  await branches.takeBack('p', text);
  assert.equal(await why('k'), 'Nothing has changed in it yet.');
  await change('p', text);
  await set('k', 'discount', '1', 'note', 'y');
  await change('k', on1('seal'));
  await replace();
  const [{ cells }] = (await one('k')).difference;
  assert.deepEqual(cells, [{ field: { ...text.field, sealed: true }, before: 'from p', mine: 'y', theirs: null, lost: true }]);
});

test('two columns that are gone, and each has its words', async () => {
  const { branches, change, set, replace, lost, date } = await replaced();
  await set('k', 'discount', '1', 'note', 'my words');
  await replace();
  await set('k', 'discount', '1', 'note', '2027-03-01');
  await branches.takeBack('p', date);
  assert.deepEqual(await lost('k'), ['text my words lost', 'date 2027-03-01 lost']);
  await change('p', add('note', 'link'));
  assert.deepEqual(await lost('k'), ['text my words lost', 'date 2027-03-01 lost']);
});

test('which column a new change is for', async () => {
  const s = start();
  const [text, date] = [add('note', 'text'), add('note', 'date')];
  const seal = { table: 'discount', kind: 'seal', id: 'note' };
  await s.make('p');
  await s.make('k', 'p');
  await s.change('k', text);
  await s.change('p', date);
  await s.change('k', text, seal);
  assert.deepEqual((await ownOf(s, 'k'))[1].of, text.field);
  await refuses(() => s.change('k', text, { ...seal, table: 'nope' }), /There's no table called nope/);
  // one with that name in another table isn't the one it's for
  await s.change('k', { ...date, table: 'customer' }, seal);
  await s.branches.takeBack('p', date);
  assert.match((await s.steps('k'))[1], /^stuck: p has no discount\.note any more/);
});

test('the same change on both sides, when one of them made it personal first', async () => {
  const { change, steps, on1 } = await replaced();
  await change('k', on1('unique'));
  await change('p', add('note', 'text'), on1('seal'), on1('unique'));
  assert.match((await steps('k'))[0], /^fine: p has the same change already/);
});

test('another column in one call', async () => {
  const { change, set, row, text, date, lost } = await replaced();
  await set('p', 'discount', '1', 'note', 'from p');
  await change('p', date);
  assert.equal((await row('p', 'discount', '1')).note, undefined);
  assert.deepEqual(await lost('p'), []);
  await change('p', text);
  assert.equal((await row('p', 'discount', '1')).note, undefined);
});

test('which change is on a column', () => {
  const [text, date] = [add('note', 'text').field, add('note', 'date').field];
  const on1 = (kind, of) => ({ table: 'discount', kind, id: 'note', ...(of && { of }) });
  assert.equal(editOn([on1('seal', text)], 'discount', 'seal', date), undefined);
  assert.deepEqual(editOn([on1('seal', text), on1('unique', date), on1('seal', date)], 'discount', 'seal', { ...date, sealed: true }), on1('seal', date));
  assert.deepEqual(editOn([on1('seal')], 'discount', 'seal', date), on1('seal'));
  assert.equal(editOn([on1('seal')], 'customer', 'seal', date), undefined);
  assert.deepEqual(withoutColumn([on1('seal', text), on1('seal', date), on1('drop')], 'discount', date), [on1('seal', text)]);
  // a page can be behind, and take back one that was replaced already
  assert.deepEqual(withoutColumn([add('note', 'date')], 'discount', text), [add('note', 'date')]);
  assert.deepEqual(withEdits({ id: 'discount', columns: [date] }, [on1('drop', text)]), { id: 'discount', columns: [date], gone: [] });
});

test('adding a column takes back only the drop of that one', () => {
  const [text, date] = [add('note', 'text'), add('note', 'date')];
  const [old, base] = [{ ...drop('discount', 'note'), of: text.field }, drop('discount', 'name')];
  assert.deepEqual(withMore([old, base], [text]), [base, text]);
  assert.deepEqual(withMore([old, base], [date]), [old, base, date]);
  assert.deepEqual(withMore([old, base], [{ ...text, table: 'customer' }]), [old, base, { ...text, table: 'customer' }]);
});

test('whether a change is there, next to a drop of another column', () => {
  const [text, date] = [add('note', 'text'), add('note', 'date')];
  const on1 = (kind, of) => ({ table: 'discount', kind, id: 'note', ...(of && { of: of.field }) });
  assert.ok(isIn([date, on1('drop', text)], date));
  assert.ok(!isIn([date, on1('drop', date)], date));
  assert.ok(isIn([on1('seal', date), on1('drop', text)], on1('seal', date)));
  assert.ok(!isIn([on1('drop', date), on1('seal', date)], on1('seal', date)));
  assert.ok(!isIn([on1('seal', date), on1('drop', date)], on1('seal', date)));
  assert.ok(!isIn([on1('seal'), on1('drop')], on1('seal')));
  assert.ok(isIn([on1('seal'), drop('discount', 'name'), { ...on1('drop'), table: 'customer' }], on1('seal')));
});

test('two levels, and the same column on each', async () => {
  const { branches, make, change, on, set, row } = start();
  const [note, other] = [add('note', 'text'), add('other', 'text')];
  const own = async (name) => (await on('schema', name).read()).own;
  await make('p');
  await make('k', 'p');
  await change('k', note, other);
  await change('p', note);
  await set('k', 'discount', '3', 'note', 'from k');
  await set('k', 'discount', '3', 'other', 'also from k');
  // p has it, though main doesn't, so what k wrote stays. In the other one it goes
  await change('k');
  await change('k', other);
  assert.deepEqual([(await row('k', 'discount', '3')).note, (await row('k', 'discount', '3')).other], ['from k', undefined]);
  // main gets one that k has too, and p sees it there, so it isn't brought a second time
  await make('a');
  await change('a', other);
  await branches.merge('a');
  await branches.merge('k');
  assert.deepEqual(await own('p'), [note]);
  assert.equal((await row('p', 'discount', '3')).note, 'from k');
});

test('a seal on a column that went after it', async () => {
  const { branches, make, change, steps } = start();
  const seal = { table: 'discount', kind: 'seal', id: 'name' };
  for (const [name, ...edits] of [['k', seal], ['a', seal], ['b', drop('discount', 'name')]]) {
    if (name === 'b') await branches.merge('a');
    await make(name);
    await change(name, ...edits);
  }
  await branches.agree('b', true);
  await branches.merge('b');
  assert.deepEqual(await steps('k'), ['stuck: main has no discount.name any more. Take this back.']);
});

test('dropping what the other side has not got any more', async () => {
  const { branches, make, change, steps, why, on } = start();
  const note = add('note', 'text');
  await make('p');
  await change('p', note);
  await make('k', 'p');
  await change('k', drop('discount', 'note'), add('other', 'text'));
  assert.match((await steps('k'))[0], /^loses/);
  await branches.takeBack('p', note);
  assert.match((await steps('k'))[0], /^fine: p has no discount\.note any more, so nothing is left to drop\./);
  assert.equal(await why('k'), '');
  await branches.merge('k');
  assert.deepEqual((await on('schema', 'p').read()).own, [add('other', 'text')]);
  // so the schema of p can still change
  await change('p', add('other', 'text'), add('third', 'text'));
});

test('taking back one of two that are stuck', async () => {
  const { branches, make, change, steps, on } = start();
  const both = ['seal', 'unique'].map((kind) => ({ table: 'discount', kind, id: 'state' }));
  await make('k');
  await make('a');
  await change('k', ...both);
  await change('a', drop('discount', 'state'));
  await branches.agree('a', true);
  await branches.merge('a');
  assert.equal((await steps('k')).length, 2);
  await change('k', both[1]);
  await change('k');
  assert.deepEqual((await on('schema', 'k').read()).own, []);
});

test('what was written in a column that is gone', async () => {
  const { branches, make, change, set, one, row, on } = start();
  await make('a');
  await make('b');
  await set('b', 'discount', '2', 'state', 'Ended');
  await set('b', 'customer', '13', 'plan', 'Business');
  await change('a', drop('discount', 'state'));
  await branches.agree('a', true);
  await branches.merge('a');
  const lost = async (name) => (await one(name)).difference.flatMap((d) => d.cells.filter((c) => c.lost).map((c) => `${d.id} ${c.field.id}`));
  assert.deepEqual(await lost('b'), ['discount 2 state']);
  await branches.merge('b');
  assert.equal((await row('', 'customer', '13')).plan, 'Business');
  assert.ok((await on('tables').story('discount', '2')).history.every((c) => !/merged from b/.test(c.note ?? '')));

  // one both sides wrote in has nothing to choose, and it's named with the others when there is
  await make('c');
  await make('gone');
  await set('c', 'discount', '1', 'name', 'From c');
  await set('c', 'discount', '1', 'starts', '2027-02-01');
  await set('', 'discount', '1', 'name', 'From main');
  await change('gone', drop('discount', 'name'));
  await branches.agree('gone', true);
  await branches.merge('gone');
  assert.deepEqual((await one('c')).difference.map((d) => [d.clash, d.cells.filter((x) => x.lost).map((x) => x.field.id)]), [[false, ['name']]]);

  // the parent takes a column back that this one wrote in
  await make('k', 'new-pricing');
  await set('k', 'discount', '2', 'ends', '2027-01-01');
  assert.deepEqual(await lost('k'), []);
  await branches.takeBack('new-pricing', (await one('new-pricing')).schema[0]);
  assert.deepEqual(await lost('k'), ['discount 2 ends']);
});

test('a yes to losing data', async () => {
  const { branches, make, change, set, one, why } = start();
  await make('p');
  await change('p', drop('discount', 'state'));
  assert.match(await why('p'), /loses data. Say yes to that first/);
  await branches.agree('p', true);
  await make('k', 'p');
  await change('k', drop('customer', 'plan'));
  // a branch of a branch asks too
  await refuses(() => branches.merge('k'), /loses data. Say yes/);
  await branches.agree('k', true);
  await branches.merge('k');
  // the yes was for the first one only
  assert.deepEqual([(await one('p')).agreed, (await one('p')).plan.length], [false, 2]);
  await refuses(() => branches.merge('p'), /loses data. Say yes/);
  await branches.agree('p', true);
  // one that brings only rows leaves it
  await make('m', 'p');
  await set('m', 'customer', '13', 'name', 'Another name');
  await branches.merge('m');
  assert.equal((await one('p')).agreed, true);
  await branches.takeBack('p', (await one('p')).schema[0]);
  assert.deepEqual([(await one('p')).agreed, (await one('p')).plan.length], [false, 1]);
});
