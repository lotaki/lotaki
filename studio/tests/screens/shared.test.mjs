// What plugins share with each other and with a server, asked directly and without a screen.
import assert from 'node:assert/strict';
import { test } from 'node:test';
// this lets plain Node find '@lotaki/studio' and read TypeScript
import '../../scripts/read-edition.mjs';

const { read } = await import('../../plugins/queries/share/index.ts');
const { Db, fits, typedAs, whyFixed } = await import('../../plugins/tables/share/index.ts');
const { editsOf, sameEdit, withEdits } = await import('../../plugins/schema/share/index.ts');
const { typeOf } = await import('../../plugins/schema/types.ts');
const { opsOf } = await import('../../plugins/tables/filter.ts');
const { sheetWords } = await import('../../plugins/agents/share/index.ts');
const { flip } = await import('../../core/words.ts');
const { exampleConnection } = await import('../../connections/example/index.ts');

const open = (service, branch = '') => exampleConnection().open(service, 'Acme', branch);

test('a mistake in a query says what to do about it', async () => {
  const tables = await open('tables').list();
  const locked = await open('tables', 'december-refunds').list();
  for (const [text, words, about = tables] of [
    ['', /starts with source/],
    ['source', /^Which table\?$/],
    ['source nothing', /There’s no table called "nothing"/],
    ['source ticket | where status == $', /A parameter needs a name/],
    ['update ticket | where id == 1042 | set status = "solved" | limit 2', /Nothing comes after set/],
    ['update ticket | where id == 1042', /An update needs a set/],
    ['update ticket | set status = "solved"', /with no filter is refused/],
    ['update invoice | where id == "INV-2207" | set status = "paid"', /waits for your answer, so nothing in it changes/, locked],
    ['source ticket | where `x`', /doesn’t run expressions in backticks/],
  ]) {
    const { query, mistake } = read(text, about);
    assert.equal(query, undefined, text);
    assert.match(mistake.message, words);
  }
  assert.equal(read('source ticket | limit 2', tables).query.table, 'ticket');
  // without any table there's nothing you could have meant
  assert.deepEqual(read('source tickets', []).mistake.hint, undefined);
  // what goes wrong for another reason isn't called a mistake of yours
  assert.throws(() => read('source ticket', null), TypeError);
});

test('a kind of column that a plugin brings along works like text', async () => {
  const tables = await open('tables').list();
  const place = { id: 'place', name: 'Place', kind: 'map', width: 150 };
  const own = [{ table: 'ticket', kind: 'add', field: place }, { table: 'ticket', kind: 'drop', id: 'topic' }];
  const db = new Db({
    ...{ rows: {}, lsn: 0, today: '2026-01-01', log: [], differs: {} },
    tables: tables.map((t) => withEdits(t, own.filter((e) => e.table === t.id))),
  });
  assert.equal(opsOf(db, 'ticket', 'place'), opsOf(db, 'ticket', 'subject'));
  assert.notEqual(opsOf(db, 'ticket', 'place'), opsOf(db, 'ticket', 'status'));
  assert.equal(typeOf('map'), 'map');
  assert.equal(typeOf('text'), 'Text');
  assert.deepEqual(editsOf(own, 'ticket', 'add').map((e) => e.field), [place]);
  assert.ok(sameEdit(own[0], { ...own[0] }) && !sameEdit(...own));
  // one that was dropped still has a name, and one nobody knows goes by what it's called in the log
  assert.equal(db.fieldOf('ticket', 'topic').name, 'Topic');
  assert.equal(db.fieldOf('ticket', 'nothing').name, 'nothing');
  // a link to a row that isn't here says the key
  assert.equal(db.linkName('customer', '14'), 'Customer 14');
  assert.equal(db.linkName('customer', 'acme'), 'acme');
});

test('the empty sheets of an agent say what is missing', async () => {
  const { agents, kit } = await open('agents').list();
  const empty = { ...agents[0], models: [], reads: [], memories: [], tools: [] };
  for (const [part, words] of [
    ['brain', /^No model yet/],
    ['knowledge', /^No tables yet\. It can't read anything/],
    ['memory', /^No memory yet\. It forgets/],
    ['tools', /^No tools yet\. It can only answer/],
  ])
    assert.match(sheetWords(kit, empty, `${part} none`), words);
});

test('what you type becomes a value, or says what is wrong with it', () => {
  const as = (kind, typed) => typedAs({ kind }, typed);
  for (const [typed, value] of [
    ['120', 120],
    ['$1,250.5', 1250.5],
    ['$ 99.50', 99.5],
    ['1,234,567', 1234567],
    ['0', 0],
    ['  ', null],
  ])
    assert.deepEqual(as('money', typed), { value }, typed);
  for (const typed of ['a lot', '1,5', '12,34,567', '-3', '1.234', '1e9', '$', '9999999999'])
    assert.match(as('money', typed).wrong, /Type an amount/, typed);
  assert.deepEqual(as('set', ' b, a,,b ,'), { value: 'b, a' });
  assert.deepEqual(as('set', ' , '), { value: null });
  assert.deepEqual(as('text', ' Hi \n there '), { value: 'Hi \n there' });
  assert.deepEqual(as('text', ''), { value: null });
});

test('a column only takes what fits in it', () => {
  const there = (table, key) => table === 'customer' && key === '1';
  for (const [column, good, bad] of [
    [{ kind: 'choice', choices: { Open: '' } }, ['Open', null], ['Shut', 'toString', '']],
    [{ kind: 'link', to: 'customer' }, ['1', null], ['2', 'x']],
    [{ kind: 'money' }, [0, 12.5, null], [-1, '12', Number.NaN]],
    [{ kind: 'date' }, ['2027-02-14', null], ['soon', '2027-13-01', '2027-2-1', 12]],
    [{ kind: 'text' }, ['anything', null], []],
  ]) {
    for (const value of good) assert.ok(fits(column, value, there), `${column.kind} takes ${value}`);
    for (const value of bad) assert.ok(!fits(column, value, there), `${column.kind} takes no ${value}`);
  }
});

test('a column you can not change says why', async () => {
  const tables = await open('tables').list();
  const db = Db.of({ tables, today: '' });
  const why = (table, id) => whyFixed(db, table, db.fieldsOf(table).find((c) => c.id === id));
  assert.equal(why('ticket', 'subject'), undefined);
  assert.equal(why('customer', 'email'), undefined);
  assert.match(why('ticket', 'arrived'), /fills itself in/);
  // whatever kind of table it is, there's an answer for each column you can't change
  for (const { id, columns, locked } of tables)
    for (const column of columns)
      if (column.id !== 'key') assert.equal(!!why(id, column.id), !(column.edit || column.sealed || locked), `${id} ${column.id}`);
});

test('something goes in a list, or out of it when it was in', () => {
  assert.deepEqual(flip(['a', 'b'], 'c'), ['a', 'b', 'c']);
  assert.deepEqual(flip(['a', 'b'], 'a'), ['b']);
});
