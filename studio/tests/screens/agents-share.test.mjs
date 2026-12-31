// What an agent is made of, asked directly and without a screen: its checks, its schema and its test runs.
import assert from 'node:assert/strict';
import { test } from 'node:test';
// this lets plain Node find '@lotaki/studio' and read TypeScript
import '../../scripts/read-edition.mjs';

const {
  agentSheets, blocks, CHECKS, checksOf, differences, fromTemplate, hasChanges, holds, isEmpty, judge, listed, noWord, onlyLocal, passed,
  isLimited, rust, schemaText, settingsOf, settingsProblem, sheetColor, sheetWords, shouldWords, strangersIn, spread, stopsOf, SUMMARIES, took, valuesOf, whyAsked,
} = await import('../../plugins/agents/share/index.ts');
const { Refused } = await import('@lotaki/studio');
const { exampleConnection } = await import('../../connections/example/index.ts');

const open = (tenant = 'Acme') => exampleConnection().open('agents', tenant, '');
/** The example's agents by name, with what they can use and the service they came from. */
async function start(tenant) {
  const service = open(tenant);
  const { agents, kit, templates } = await service.list();
  return { service, kit, templates, agents, ...Object.fromEntries(agents.map((a) => [a.name, a])) };
}
const found = (kit, a, usual) => checksOf(kit, a, usual).found;
const saying = (kit, a, words, usual) => found(kit, a, usual).find((c) => words.test(c.words));

/** Runs an agent with some settings changed, answering everything the same way. */
async function play(name, item, settings = {}, answer = 'approved') {
  const { service, [name]: agent } = await start();
  await service.change(agent.uid, settings);
  const answers = {};
  for (;;) {
    const run = await service.test(agent.uid, item, answers);
    const last = run.steps.at(-1);
    if (last?.state !== 'waits') return { ...run, text: textOf(run) };
    answers[last.id] = answer;
  }
}
const textOf = ({ steps }) => steps.map((s) => `${s.state} ${s.name}. ${s.about}. ${s.by}. ${s.output ?? ''}`).join('\n');

/* ---------- the checks ---------- */

test('what a check finds is gone after its fix', async () => {
  const { kit, triage, closer } = await start();
  for (const [agent, settings, level, words] of [
    [triage, { instructions: 'Use recall first.' }, 'look', /mention recall\. triage doesn't have that tool/],
    [triage, { closed: ['ticket.status'] }, 'stop', /can't read status of a ticket, so a new one never starts it/],
    [triage, { start: { table: 'invoice', on: 'update', column: 'status', value: 'paid_twice' } }, 'stop', /can't read status of an invoice, so a changed one/],
    [triage, { closed: ['customer.joined', 'ticket.customer'] }, 'stop', /small may not see ticket\.topic, ticket\.arrived|small may not see ticket\.arrived/],
    [triage, { closed: triage.closed.filter((c) => c !== 'ticket.arrived') }, 'stop', /small may not see ticket\.arrived, so triage can't read it\. Add that column/],
    [triage, { closed: [] }, 'stop', /small may not see .*, so triage can't read them\. Add those columns/],
    [triage, { reads: ['ticket', 'customer'] }, 'look', /never reads a manual page, and search_manuals can't do without one/],
    [triage, {}, 'look', /What it learns waits for a person/],
    [triage, { asks: {} }, 'stop', /send_reply waits for a person, and nobody is named/],
    [triage, { change: 0 }, 'look', /asked twice in one run: before send_reply/],
  ]) {
    const made = { ...agent, ...settings };
    const check = saying(kit, made, words);
    assert.ok(check, `${words} in ${found(kit, made).map((c) => c.words).join('\n')}`);
    assert.equal(check.level, level);
    const fixed = { ...made, ...check.fix.edit };
    assert.ok(!saying(kit, fixed, words), `${words} is still there`);
  }
  // what's worst comes first, and it's what keeps it from going live
  const broken = { ...closer, models: [], about: ' ' };
  assert.deepEqual(found(kit, broken).slice(0, 2).map((c) => [c.part, c.words]), [['purpose', "Say what it's for."], ['brain', 'Pick a model.']]);
  assert.equal(stopsOf(kit, broken).length, 2);
});

test('what only a person can put right has no fix', async () => {
  const { kit, triage, closer, helper } = await start();
  for (const [agent, settings, words] of [
    [triage, { start: { table: 'ticket', on: 'insert', column: 'gone', value: 'new' } }, /There's no ticket\.gone any more/],
    [triage, { start: { table: 'gone', on: 'insert', column: 'status', value: 'new' } }, /There's no gone\.status any more/],
    [triage, { start: { ...triage.start, value: 'lost' } }, /status of a ticket can't be "lost"|Status of a ticket can't be "lost"\. It can be .* and /],
    [triage, { sender: '' }, /Nothing says who sent a ticket/],
    [triage, { asks: { send_reply: 'legal' } }, /Nobody is in legal, so send_reply would wait for nobody/],
    [helper, { writes: ['ticket.topic'], approver: 'legal' }, /Nobody is in legal, so its private copy would wait/],
    [closer, { limits: { ...closer.limits, dollars: 0.05 } }, /If large has to do all the work, \$0\.05 pays for 1 call\. You allow 30 steps/],
    [closer, {}, /start_refund may not be sent customer\.name and customer\.plan, and closer reads them/],
    [closer, { closed: [...closer.closed, 'customer.plan'] }, /may not be sent customer\.name, and closer reads it\./],
    // the calendar isn't on any list, so there's too much to name it all
    [triage, { tools: ['calendar'], asks: { calendar: 'support' } }, /calendar may not be sent \S+, \S+ and \d+ more/],
  ]) {
    const check = saying(kit, { ...agent, ...settings }, words);
    assert.ok(check, `${words} in ${found(kit, { ...agent, ...settings }).map((c) => c.words).join('\n')}`);
    assert.equal(check.fix, undefined);
  }
  // what you made in Studio can't be loosened from here, so there's no button for it either
  const mine = { ...triage, yours: false, change: 0, writesAfter: [] };
  assert.equal(saying(kit, mine, /What it learns waits/).fix, undefined);
  assert.equal(saying(kit, mine, /asked twice/).fix, undefined);
  // one that's watched and reads nothing from outside has nobody to ask
  const calm = { ...closer, start: null, reads: ['invoice', 'payment'], change: 1, asks: {} };
  assert.ok(!saying(kit, calm, /nobody is named/));
});

test('a person has to say yes to a call outside', async () => {
  const { kit, closer } = await start();
  const calm = { ...closer, start: null, reads: ['invoice', 'payment'], change: 1, asks: {} };
  const needs = /start_refund waits for a person, and nobody is named/;
  assert.equal(whyAsked(kit, calm, 'refund'), '');
  for (const [settings, why] of [
    // its changes wait, and a call outside can't be taken back
    [{ change: 0 }, /its changes wait in a private copy/],
    // the tool isn't on the list for everything it reads
    [{ reads: ['invoice', 'payment', 'customer'] }, /it reads customer\.name and customer\.plan, which start_refund may not be sent/],
    // a key is text, and so is a link to one. Nobody watches what starts it
    [{ start: closer.start }, /a stranger's text/],
  ]) {
    const agent = { ...calm, ...settings };
    assert.match(whyAsked(kit, agent, 'refund'), why);
    const check = saying(kit, agent, needs);
    assert.equal(check.level, 'stop');
    assert.ok(!saying(kit, { ...agent, ...check.fix.edit }, needs));
    assert.ok(!saying(kit, { ...agent, asks: { refund: 'finance' } }, needs));
  }
  // nothing leaves with an inside tool
  assert.equal(whyAsked(kit, closer, 'recall'), '');
  // a new row can bring text in its key and in a link, and you can trust both
  const starts = { ...calm, start: closer.start };
  assert.deepEqual(strangersIn(kit, starts), ['invoice.customer', 'payment.invoice', 'invoice.key', 'payment.key']);
  assert.ok(isLimited(kit, starts) && !isLimited(kit, { ...starts, trusted: strangersIn(kit, starts) }));
  // one with several choices can hold a word nobody has used before
  assert.ok(strangersIn(kit, { ...starts, reads: ['manual'], closed: [] }).includes('manual.tags'));
  // a table that's gone brings nothing
  assert.deepEqual(strangersIn(kit, { ...starts, reads: ['gone'] }), []);
});

test('what is gone from your tables stops it, and can be taken out', async () => {
  const { kit, triage, closer } = await start();
  for (const [settings, words] of [
    [{ reads: [...triage.reads, 'gone'] }, /There's no table gone any more/],
    [{ sender: 'ticket.gone' }, /There's no ticket\.gone any more, so nothing says who sent it/],
    [{ writes: [...triage.writes, 'ticket.gone'] }, /Agents can't write ticket\.gone any more/],
  ]) {
    const made = { ...triage, ...settings };
    const check = saying(kit, made, words);
    assert.equal(check?.level, 'stop', words);
    assert.ok(!saying(kit, { ...made, ...check.fix.edit }, words));
  }
  // without a start nothing looks at who sent it
  assert.ok(!saying(kit, { ...closer, start: null, sender: 'invoice.gone' }, /who sent it/));
});

test('a fix never brings back what another one put right', async () => {
  const { kit, triage } = await start();
  // no model outside may see how it was paid, so reading it isn't the way out
  let made = { ...triage, start: { table: 'payment', on: 'insert', column: 'method', value: 'card' }, sender: '' };
  const check = saying(kit, made, /can't read method of a payment/);
  assert.match(check.words, /small and large may not see that column\. Start it on another one, or add it to the list of small and large/);
  assert.equal(check.fix, undefined);
  for (let i = 0; i < 6; i++) made = { ...made, ...stopsOf(kit, made).find((c) => c.fix)?.fix.edit };
  assert.ok(!stopsOf(kit, made).some((c) => c.fix));
  // it can read the column, and the model can't
  const open = { ...made, reads: [...triage.reads, 'payment'], closed: triage.closed };
  const other = saying(kit, open, /small may not see payment\.method/);
  assert.match(other.words, /or start it on another one/);
  assert.equal(other.fix, undefined);
  // a sealed column is opened, on a machine of your own
  const sealed = { ...triage, models: ['local'], start: { table: 'customer', on: 'insert', column: 'email', value: 'x' }, sender: '' };
  assert.deepEqual(saying(kit, sealed, /can't read email of a customer/).fix.edit, { opened: ['customer.email'] });
});

test('its instructions and tools have to fit', async () => {
  const { kit, triage } = await start();
  const long = { ...triage, instructions: 'Read the ticket. '.repeat(1200) };
  const words = /Its instructions and tools are about 5,\d+ tokens, and there's room for 2,000/;
  const check = saying(kit, { ...long, context: 2 }, words);
  assert.equal(check.fix.name, 'Make room for 8,000');
  assert.ok(!saying(kit, { ...long, ...check.fix.edit }, words));
  assert.equal(saying(kit, { ...triage, instructions: 'Read the ticket. '.repeat(16000), context: 2 }, /there's room for 2,000/).fix, undefined);
  assert.match((await play('triage', '1042', { instructions: long.instructions, context: 2 })).text, /^refused Stops\. Its instructions and tools don't fit in its prompt\. There's room for 2,000 tokens under Brain/);
});

test('who approves what it may not save after a stranger wrote', async () => {
  const { kit, triage } = await start();
  const made = { ...triage, writesAfter: ['ticket.topic'], approver: 'legal' };
  assert.ok(saying(kit, made, /^Nobody is in legal, so what it can't save after a stranger's text would wait for nobody\.$/));
  const words = (a) => noWord(kit, a).map((w) => w.words);
  assert.ok(words(made).includes("legal approves what it can't save after a stranger's text"));
  assert.ok(hasChanges(kit, { ...made, inUse: { ...made, approver: 'support_lead' } }));
  // it may save all of it, so nobody is asked
  const free = { ...made, writesAfter: ['ticket.topic', 'ticket.draft', 'memory'] };
  assert.ok(!words(free).some((w) => /legal/.test(w)) && !saying(kit, free, /legal/));
  // nothing a stranger wrote gets in, so nobody waits for legal
  assert.ok(!saying(kit, { ...made, start: null, trusted: ['ticket.subject', 'ticket.body'] }, /legal/));
  const { steps, stopped } = await play('triage', '1042', { writesAfter: ['ticket.topic'], approver: 'legal' });
  assert.deepEqual([steps.at(-1).state, steps.at(-1).ask.who, stopped], ['refused', 'legal', 'Nobody can answer that, because nobody is in legal.']);
});

test('the runs of last week say whether a limit is too low', async () => {
  const { service, kit, triage, closer } = await start();
  const week = await service.usual(triage.uid);
  assert.ok(saying(kit, triage, /^3 of last week's 46 runs took more than 12 steps\. They would have stopped\.$/, week));
  assert.ok(!saying(kit, { ...triage, limits: { ...triage.limits, steps: 20 } }, /last week/, week));
  const one = { ...triage, limits: { ...triage.limits, steps: 13 } };
  assert.ok(saying(kit, one, /^1 of last week's 46 runs took more than 13 steps\. It would/, week));
  const poor = { ...triage, limits: { ...triage.limits, tokens: 10 } };
  assert.ok(saying(kit, poor, /used more tokens, time or money than you allow now/, week));
  // a run over three limits is one run
  const run = { steps: 1, tokens: 1, seconds: 1, dollars: 0 };
  const three = { since: 'x', runs: [{ ...run, tokens: 60000 }, { ...run, dollars: 9 }, { ...run, seconds: 1000 }, { ...run, tokens: 60000, dollars: 9, seconds: 1000 }] };
  assert.ok(saying(kit, triage, /^4 of last week's 4 runs/, three));
  assert.equal(await open('Umbra').usual(0), null);
  assert.deepEqual(spread((await service.usual(closer.uid)).runs, 'steps'), { low: 8, high: 12, most: 12 });
});

/* ---------- what Lotaki writes ---------- */

test('the schema and the plain words next to it', async () => {
  const { kit, triage, closer, helper } = await start();
  const text = schemaText(kit, triage);
  for (const line of [
    /^agent triage:\n {4}about {4}"Sorts new tickets/,
    /\n {4}read {5}ticket\(subject, status, body\), customer\(name, plan\), manual, triage_memory\n/,
    /\n {4}sender {3}ticket\.from_address\n/,
    /\n {4}after outside text write ticket\.topic, ticket\.draft\n/,
    /\n\nmodels small, large:\n {4}may see /,
    /\n\ntool send_reply:\n {4}to {7}ticket\.from_address\n {4}relies on ticket\.status\n/,
  ])
    assert.match(text, line);
  // its own machine isn't in a list of what may be sent, and tools inside aren't blocks of their own
  assert.deepEqual(blocks(kit, helper).map((b) => b.name), ['agent helper']);
  assert.match(schemaText(kit, { ...triage, writesAfter: ['memory', 'invoice.status'] }), /after outside text write triage_memory\n/);
  assert.match(schemaText(kit, { ...triage, about: 'Reads C:\\ and "more"' }), /"Reads C:\\\\ and 'more'"/);
  const bare = { ...helper, about: '', models: [], reads: ['gone'], tools: [], memories: [], yours: false, harness: 2 };
  assert.equal(schemaText(kit, bare), 'agent helper:\n    changes  propose\n    limit    20 steps, 50_000 tokens, 2 minutes, 0.50 USD');
  // a table with nothing open is left out
  assert.match(schemaText(kit, { ...closer, closed: [...closer.closed, 'customer.name', 'customer.plan'] }), /\n {4}read {5}invoice\([^)]*\), payment\([^)]*\)\n/);

  // a sealed column stays closed for a model that runs somewhere else, whatever was opened
  assert.match(schemaText(kit, { ...triage, opened: ['customer.email'] }), /customer\(name, plan\)/);
  assert.match(schemaText(kit, helper), /customer\([^)]*email/);
  // the language can only start one on a new row
  assert.doesNotMatch(schemaText(kit, closer), /start {4}/);
  assert.match(text, /\n {4}start {4}on insert ticket where status == "new"\n/);

  const words = (a) => noWord(kit, a).map((w) => w.words);
  assert.ok(words(closer).includes('Starts when a row of invoice is changed and its status is "paid_twice"'));
  assert.ok(words(triage).includes('500 runs may wait to start') && words(triage).includes('Trusted: manual.title, manual.text'));
  // what it doesn't read isn't there to be trusted
  assert.ok(!words({ ...triage, reads: ['ticket'] }).some((w) => /Trusted/.test(w)));
  assert.ok(words({ ...triage, closed: [...triage.closed, 'customer.name', 'customer.plan'] }).includes('Every column is closed in customer'));
  assert.ok(words(closer).includes('Plans first') && words(closer).includes('Wait 10 minutes, up to 20 changes'));
  assert.ok(words(helper).includes('support_lead approves its private copy'));
  assert.ok(words({ ...helper, instructions: ' ', find: [] }).includes('Instructions, not written yet'));
  assert.ok(words({ ...helper, find: [] }).includes('Has nothing to find things by'));
});

test('the same agent in Rust', async () => {
  const { kit, triage, closer } = await start();
  const text = rust(kit, triage, 'Look at ticket 1042', 'Acme');
  assert.match(text, /^let triage = Agent::new\("triage"\)\n {4}\.model\(Model::first\("small"\)\.or\("large"\)\)\n {4}\.harness/);
  assert.match(text, /\.tool\(send_reply\)[^]*\.start\("Look at ticket 1042"\)/);
  for (const name of ['match', 'acme', 'person', 'run']) assert.match(rust(kit, { ...triage, name }, '', 'Acme'), new RegExp(`^let ${name}_agent = Agent::new\\("${name}"\\)`));
  assert.match(rust(kit, closer, '', 'Acme'), /it plans first\. That part has no name in Rust yet/);
  assert.match(rust(kit, { ...closer, harness: 2, models: [] }, '', 'Acme'), /none yet[^]*follows fixed steps/);
  assert.match(text, /let run = acme\.as_person\(person\.id\)/);
  assert.match(rust(kit, triage, '', 'Blue Yonder'), /let run = blue_yonder\.as_person/);
});

test('what changed is said line by line', async () => {
  const { kit, triage, closer, helper } = await start();
  const titles = (a) => differences(kit, a.inUse, a).map((d) => d.title);
  assert.deepEqual(titles(triage), ['Instructions', 'Schema']);
  assert.deepEqual(titles({ ...closer, change: 1, writesAfter: ['invoice.status'], limits: { ...closer.limits, steps: 5 } }), ['Schema', 'Not in the schema language yet']);
  assert.deepEqual(titles(closer), []);
  assert.deepEqual(titles(helper), []);
  assert.ok(hasChanges(kit, triage) && !hasChanges(kit, helper));
  // what you said about something it doesn't have makes no difference, and nor does the order
  const same = { ...helper, asks: { refund: 'finance' }, writesAfter: ['ticket.topic'], reads: helper.reads.toReversed(), about: `${helper.about} ` };
  assert.ok(!hasChanges(kit, same));
  for (const [name, value] of Object.entries({ ...{ skills: ['tone_of_voice'], askers: 'finance', seers: 'finance' }, sure: 75, answer: 700, waitDays: 2, find: [], memories: [] }))
    assert.ok(hasChanges(kit, { ...helper, [name]: value }), name);
});

test('there is a draft exactly when it says what changed', async () => {
  const { kit, triage, closer, helper } = await start();
  const live = (a) => ({ ...a, ...settingsOf(a.inUse) });
  const says = (a, settings) => {
    const made = { ...live(a), ...settings };
    const lines = differences(kit, a.inUse, made);
    assert.equal(hasChanges(kit, made), lines.length > 0);
    return lines.length > 0;
  };
  for (const [a, settings] of [
    [helper, { instructions: `${helper.instructions}\n\n` }],
    [helper, { closed: ['payment.method'] }],
    [helper, { queue: 5, hourly: 5, hourlyEach: 5, together: 1 }],
    [helper, { sure: 70 }],
    [triage, { trusted: [...triage.trusted, 'note.text'] }],
    [triage, { tools: triage.tools.toReversed(), writes: triage.writes.toReversed(), writesAfter: triage.writesAfter.toReversed(), memories: triage.memories.toReversed(), trusted: triage.trusted.toReversed() }],
    [helper, { find: helper.find.toReversed() }],
  ])
    assert.ok(!says(a, settings), JSON.stringify(settings));
  for (const [a, settings] of [
    ...['hourly', 'hourlyEach', 'queue', 'answer', 'context', 'sure', 'waitDays', 'waitMany'].map((name) => [triage, { [name]: triage[name] + 1 }]),
    ...['together', 'harness', 'whenLong'].map((name) => [triage, { [name]: 2 }]),
    ...['steps', 'tokens', 'minutes', 'dollars'].map((name) => [closer, { limits: { ...closer.limits, [name]: closer.limits[name] + 1 } }]),
    [triage, { guard: 0 }],
    [triage, { memories: ['prefs', 'fixes'] }],
    [triage, { trusted: ['manual.title'] }],
    [triage, { models: ['large', 'small'] }],
    [triage, { start: { ...triage.start, on: 'update' } }],
    [triage, { start: null }],
    [triage, { sender: '' }],
    [triage, { asks: { send_reply: 'finance' } }],
    [triage, { approver: 'finance' }],
    [helper, { opened: [] }],
    [helper, { closed: ['note.text'] }],
    // nothing of this table is open any more, which the line in the schema doesn't say
    [helper, { closed: ['manual.title', 'manual.text', 'manual.tags', 'manual.helpful', 'manual.changed'] }],
  ])
    assert.ok(says(a, settings), JSON.stringify(settings));
  // the order of what's gone makes no difference either
  const gone = (reads) => ({ ...helper, reads: [...helper.reads, ...reads] });
  assert.ok(!hasChanges(kit, { ...gone(['b', 'a']), inUse: gone(['a', 'b']) }));
  // a line that moved, one that's in there twice, and an empty one in between
  const from = { ...helper, instructions: 'One\nTwo\nThree' };
  const written = (instructions) => differences(kit, from, { ...from, instructions })[0].lines.map(({ sign, text }) => `${sign}${text}`);
  assert.deepEqual(written('Two\nThree\nOne'), ['-One', '+One']);
  assert.deepEqual(written('One\nTwo\nTwo\n\nThree'), ['+Two', '+An empty line']);
  assert.deepEqual(written('One'), ['-Two', '-Three']);
  // the same line at the start is never also the one at the end
  const same = differences(kit, { ...helper, instructions: 'Same\nSame' }, { ...helper, instructions: 'Same' });
  assert.deepEqual(same[0].lines, [{ sign: '-', text: 'Same' }]);
});

/* ---------- its picture ---------- */

test('every sheet says what it stands for', async () => {
  const { kit, triage, helper } = await start();
  const empty = { ...helper, about: '', models: [], reads: [], memories: [], tools: [] };
  for (const [agent, sheet, words] of [
    [empty, 'purpose about', /^No job yet/],
    [triage, 'purpose about', /^Its job/],
    [empty, 'start when', /^Nothing starts it by itself/],
    [triage, 'start when', /^A new ticket starts it/],
    [triage, 'changes direct', /saves as it goes, so this is paper/],
    [empty, 'changes direct', /private copy, so this is an outline/],
    [empty, 'brain none', /^No model yet/],
    [triage, 'brain small', /The model it tries first/],
    [triage, 'brain large', /takes over if small fails/],
    [triage, 'brain local', /doesn't use this model/],
    [empty, 'knowledge none', /^No tables yet/],
    [triage, 'knowledge ticket', /^Tickets\. It can read this/],
    [triage, 'knowledge invoice', /^Invoices\. It can't read this/],
    [empty, 'memory none', /^No memory yet/],
    [triage, 'memory facts', /It remembers this/],
    [triage, 'memory wrong', /It doesn't keep this/],
    [empty, 'tools none', /^No tools yet/],
    [triage, 'tools recall', /doesn't know about this one/],
    [triage, 'tools search_manuals', /It can use this/],
    [triage, 'tools send_reply', /It asks support_lead before/],
    [{ ...triage, asks: {} }, 'tools send_reply', /has to ask first, and nobody is named/],
    [{ ...empty, tools: ['refund'], change: 1 }, 'tools refund', /can use this without asking/],
    [{ ...empty, tools: ['refund'] }, 'tools refund', /has to ask first, and nobody is named/],
    [triage, 'limits fence', /^Its fence\. 12 steps and \$0\.50/],
  ])
    assert.match(sheetWords(kit, agent, sheet), words, sheet);
  assert.equal(sheetColor(kit, 'limits fence'), '#ee7d52');
  assert.equal(sheetColor(kit, 'brain small'), '#3b3a86');
  assert.ok(isEmpty(kit, empty, 'brain') && !isEmpty(kit, triage, 'brain') && !isEmpty(kit, empty, 'versions') && !isEmpty(kit, empty, 'test'));

  const all = { ...triage, reads: kit.tables.map((t) => t.id), tools: Object.keys(kit.tools), models: Object.keys(kit.models), memories: ['facts', 'prefs', 'fixes', 'wrong'] };
  assert.equal(agentSheets(kit, all).length, 20);
  // what you point at is there and lifted, even when there's no room for more
  const last = `knowledge ${kit.tables.at(-1).id}`;
  assert.equal(agentSheets(kit, triage, { touched: 'tools recall' }).find((s) => s.id === 'tools recall').outline, true);
  assert.equal(agentSheets(kit, all, { touched: last }).find((s) => s.id === last)?.lift ?? 1, 1);
  assert.ok(agentSheets(kit, triage, { open: 'limits' })[0].t < agentSheets(kit, triage)[0].t);
});

test('a few words about each part', async () => {
  const { kit, triage, closer, helper } = await start();
  const of = (a) => Object.fromEntries(Object.entries(SUMMARIES).map(([part, words]) => [part, words(kit, a)]));
  assert.deepEqual(of(triage), {
    ...{ purpose: 'Written', start: 'A new ticket', brain: '2 models', knowledge: '3 tables', memory: '2 kinds' },
    ...{ tools: '2 tools', changes: 'Directly', limits: '12 steps', test: 'On a copy', versions: 'Draft 4' },
  });
  assert.equal(of(closer).start, 'A changed invoice');
  const empty = { ...helper, about: ' ', models: [], reads: [], memories: [], tools: [], start: { table: 'gone', on: 'insert', column: 'x', value: 'y' } };
  assert.deepEqual(Object.values(of(empty)), ['Not written yet', 'A new gone', 'No model', 'Nothing', 'Nothing', 'None', 'In a copy', '20 steps', 'On a copy', 'Draft 3']);
  assert.equal(of(helper).versions, 'Version 2');
  assert.equal(listed(['a']), 'a');
  assert.equal(listed(['a', 'b', 'c']), 'a, b and c');
  assert.deepEqual(valuesOf({}), []);
  assert.ok(onlyLocal(kit, helper) && !onlyLocal(kit, empty));
  assert.deepEqual(holds(kit, triage, 'ticket.topic'), []);
  assert.ok(holds(kit, triage, 'ticket.draft').includes('ticket.body'));
});

test('a template only brings along what your tables have', async () => {
  const { kit, templates } = await start();
  const nothing = { ...kit, tables: [], writable: {} };
  const made = fromTemplate(nothing, templates[0], []);
  assert.deepEqual([made.uid, made.reads, made.writes, made.start, made.sender], [0, [], [], null, '']);
});

/* ---------- test runs ---------- */

test('a run follows the settings of a ticket agent', async () => {
  const asked = await play('triage', '1042');
  assert.match(asked.text, /Changes allows topic and draft after a stranger's text/);
  assert.match(asked.text, /send_reply asks support_lead under Tools\. Not sent, because this is a test/);
  assert.equal(asked.topic, 'billing');
  assert.equal(asked.learned, 'It would remember how this was solved, once a person says yes.');
  const noted = asked.steps[1].input;
  assert.match(noted, /What it knows about Northwind:\nTheir year ends in March\nNorthwind wants refunds to their bank/);

  assert.match(noted, /^Its instructions, about \d+ tokens, refund_questions, with card numbers hidden, and everything above\. What/);
  // it only knows people when it keeps facts, or what they prefer
  assert.doesNotMatch((await play('triage', '1042', { memories: ['fixes'], skills: [], guard: 0 })).steps[1].input, /knows|refund_questions|hidden/);

  for (const [item, settings, words, answer] of [
    ['1042', { writesAfter: ['ticket.topic'] }, /done Ticket 1042\. Topic\.[^]*done Ticket 1042\. Wants to save draft\. Changes doesn't allow draft/],
    ['1042', { writesAfter: ['ticket.topic'] }, /returned Ticket 1042\. Wants to save draft/, 'returned'],
    ['1038', { writes: [], instructions: '' }, /Answers\. small is the first model under Brain\. There's nothing to answer\.$/],
    ['1042', { writes: ['ticket.topic'] }, /refused Ticket 1042\. It may not write draft\. ticket\.draft isn't on the list under Changes/],
    ['1042', { change: 0 }, /Topic and draft, in a private copy[^]*Its private copy\. Asks support_lead\.[^]*Merged in the copy of this test/],
    ['1042', { reads: ['customer'], start: null }, /refused Can't read the ticket\. You never gave it that table/],
    ['1042', { closed: ['ticket.subject', 'ticket.body'] }, /refused Can't tell what ticket 1042 says/],
    ['1042', { closed: ['ticket.subject'] }, /Topic billing/],
    ['1042', { closed: ['ticket.status'] }, /^refused Never starts\. A new ticket can't start it, because it can't read status/],
    ['1042', { models: [] }, /^refused Stops\. No model to think with/],
    ['1042', { about: ' ' }, /^refused Stops\. It doesn't know what it's for/],
    ['1042', { models: ['large'] }, /large is the only model under Brain/],
    ['1042', { harness: 1 }, /Makes a plan/],
    // a change it waits for says so, and anything else is you trying it
    ['1042', {}, /^done Ticket 1042 arrived\. status is new\. The condition under Start/],
    ['1042', { start: { table: 'ticket', on: 'update', column: 'status', value: 'new' } }, /^done Ticket 1042 changed\. status is new/],
    ['1042', { start: { table: 'ticket', on: 'update', column: 'status', value: 'solved' } }, /^done Ticket 1042\. You try it by hand\. Ticket 1042 wouldn't start it\. That takes a changed ticket where status is solved/],
    ['1042', { start: { table: 'customer', on: 'insert', column: 'plan', value: 'team' } }, /^done Ticket 1042\. You try it by hand\. Ticket 1042 wouldn't start it\. That takes a new customer where plan is team/],
    ['1042', { start: { table: 'ticket', on: 'insert', column: 'status', value: 'open' } }, /You try it by hand/],
    // a new ticket has no topic yet
    ['1042', { start: { table: 'ticket', on: 'insert', column: 'topic', value: 'exports' }, closed: [] }, /You try it by hand/],
    ['1042', { reads: ['ticket'], tools: ['send_reply'] }, /Reads the ticket/],
    ['1042', { reads: ['ticket', 'customer'] }, /refused search_manuals\. Finds nothing, because it can't read them\. Manuals are off under Knowledge/],
    ['1042', { tools: ['recall'] }, /recall\. By words\. How it finds things, under Knowledge\. 3 pieces found/],
    ['1042', { tools: ['recall'], find: [] }, /recall\. Nothing to search by\. Nothing is on for finding things/],
    ['1042', { asks: {} }, /refused send_reply\. Has to ask somebody\. send_reply needs a person, because it read a stranger's text/],
    ['1042', {}, /Sorted as billing\. The reply was sent back/, 'returned'],
    ['1041', {}, /search_manuals\. Nothing about it/],
    ['1052', {}, /Topic other, and nothing to answer/],
    ['1052', { instructions: 'Never promise a date.' }, /refused Every open invoice\. It may not write status/],
    ['1052', { instructions: '', writes: ['invoice.status'], writesAfter: ['invoice.status'] }, /done Every open invoice\. Status/],
    ['1038', { instructions: '' }, /Topic billing, and nothing to answer/],
  ])
    assert.match((await play('triage', item, settings, answer)).text, words, JSON.stringify(settings));

  // without any text from outside nobody has to be asked
  const safe = { start: null, closed: ['ticket.customer', 'ticket.arrived'], trusted: ['ticket.subject', 'ticket.body', 'manual.title', 'manual.text', 'customer.name', 'customer.plan'], asks: {}, tools: ['send_reply'], reads: ['ticket'] };
  assert.match((await play('triage', '1042', safe)).text, /Somebody asks\. Who may ask it, under Start[^]*Changes are saved as it goes[^]*done send_reply\. Sends the draft\. Nobody is asked before send_reply/);
  // a case that says it sends nothing isn't fine with that
  const sent = await play('triage', '1038', safe);
  assert.deepEqual(judge({ quiet: true }, sent), { ok: false, words: 'Used send_reply, and asked nobody' });
  await assert.rejects(play('triage', 'nothing'), /There's nothing called nothing to try it on/);
});

test('steps you wrote leave nothing to pick', async () => {
  const thinks = async (...how) => (await play(...how)).steps.filter((s) => s.kind === 'model').map((s) => s.about.replace(/ of \d+ words/, ''));
  assert.deepEqual(await thinks('triage', '1042'), ['Decides what to look up', 'Topic billing, and a draft', 'Send the draft', 'Done']);
  assert.deepEqual(await thinks('triage', '1042', { harness: 2 }), ['Topic billing, and a draft', 'Done']);
  assert.deepEqual(await thinks('closer', 'INV-2207', { harness: 2 }), ['1 refund', 'Done']);
  // what it remembers goes to the first call there is
  const { steps } = await play('triage', '1042', { harness: 2 });
  assert.match(steps.find((s) => s.kind === 'model').input, /What it knows about Northwind/);
  const answers = await play('triage', '1042', { harness: 2, writes: [] });
  assert.match(answers.steps.find((s) => s.about === 'Answers').input, /What it knows about Northwind/);
});

test('who is asked when a prompt is full', async () => {
  const { kit, triage } = await start();
  // it remembers nothing and may save the rest, so that's all the approver is there for
  const asks = { memories: [], context: 2, whenLong: 2, approver: 'legal' };
  const made = { ...triage, ...asks };
  const { steps, stopped } = await play('triage', '1042', asks);
  assert.deepEqual([steps.at(-1).name, stopped], ['Its prompt is full', 'Nobody can answer that, because nobody is in legal.']);
  assert.ok(noWord(kit, made).some((w) => w.words === 'Prompt, 2,000 tokens. Stops and asks legal when it gets long'));
  assert.deepEqual(found(kit, made).flatMap((c) => (/legal/.test(c.words) ? c.words : [])), ['Nobody is in legal, so a run stops once its prompt is full.']);
  assert.ok(hasChanges(kit, { ...made, inUse: { ...made, approver: 'support_lead' } }));
  // with a private copy they're there for both
  assert.equal(found(kit, { ...made, change: 0 }).filter((c) => /Nobody is in legal/.test(c.words)).length, 2);
  const drops = { ...made, whenLong: 1 };
  assert.ok(!saying(kit, drops, /legal/) && !hasChanges(kit, { ...drops, inUse: { ...drops, approver: 'support_lead' } }));
});

test('how many things are fine', async () => {
  const { kit, triage } = await start();
  const all = Object.values(CHECKS).flat().length;
  assert.equal(all, 21);
  assert.equal(checksOf(kit, triage).fine, all - 1);
  // one that has two things to say isn't fine once
  assert.equal(checksOf(kit, { ...triage, reads: [...triage.reads, 'gone', 'gone too'] }).fine, all - 2);
});

test('fixed steps decide nothing', async () => {
  const says = async (harness) => (await play('closer', 'INV-2271', { harness })).steps.map((s) => s.about);
  assert.ok((await says(1)).includes('Decides to leave it alone'));
  const fixed = await says(2);
  assert.ok(fixed.includes('Writes down why it stays') && !fixed.some((s) => /Decides/.test(s)), fixed.join('\n'));
});

test('a long text that changes', async () => {
  const { kit, helper } = await start();
  const lines = (n, of) => Array.from({ length: n }, (_, i) => `${of} ${i}`);
  const now = (from, to) => differences(kit, { ...helper, instructions: from.join('\n') }, { ...helper, instructions: to.join('\n') })[0].lines;
  const text = lines(6000, 'Line');
  const from = performance.now();
  assert.deepEqual(now(text, text.with(3000, 'Another')), [{ sign: '-', text: 'Line 3000' }, { sign: '+', text: 'Another' }]);
  // two changes that are far apart, a line that's in there twice, and one that moved
  const twice = text.with(4000, 'Line 2');
  assert.equal(now(twice, twice.with(1, 'one').with(5998, 'two')).length, 4);
  const moved = now(twice, [...twice.slice(0, 1), ...twice.slice(2, 5990), 'Line 1', ...twice.slice(5990, 5999)]);
  assert.deepEqual(moved, [{ sign: '-', text: 'Line 1' }, { sign: '+', text: 'Line 1' }, { sign: '-', text: 'Line 5999' }]);
  // with nothing in common there's no point in looking for it line by line
  const other = now(text, lines(6000, 'Other'));
  assert.deepEqual([other.length, other[0], other[6000]], [12000, { sign: '-', text: 'Line 0' }, { sign: '+', text: 'Other 0' }]);
  const typed = { ...helper, instructions: text.with(-1, 'x').join('\n'), inUse: { ...helper, instructions: text.join('\n') } };
  for (let i = 0; i < 20; i++) assert.ok(hasChanges(kit, typed));
  // it was twelve seconds for one of these, so there's room for a busy computer
  assert.ok(performance.now() - from < 5000);
});

test('a prompt that gets full is made shorter', async () => {
  // room for the instructions, and not for much after them
  const full = { instructions: `${'Read the ticket. '.repeat(330)}Never promise a date.`, context: 2 };
  const notes = async (settings) => (await play('triage', '1042', { ...full, ...settings })).steps.flatMap((s) => s.note ?? []);
  assert.ok((await notes({ whenLong: 0 })).includes('Its prompt was full, so the oldest steps were summed up.'));
  assert.ok((await notes({ whenLong: 1 })).includes('Its prompt was full, so the oldest steps were dropped.'));
  const asks = await play('triage', '1042', { ...full, whenLong: 2 });
  const [step] = asks.steps.filter((s) => s.name === 'Its prompt is full');
  assert.deepEqual([step.ask.who, step.ask.what, step.state], ['support_lead', 'Go on', 'done']);
  assert.match(step.ask.shows[0][1], /^About 2,\d+ tokens, and there's room for 2,000$/);
  assert.equal((await play('triage', '1042', { ...full, whenLong: 2 }, 'returned')).stopped, 'You stopped it.');
  assert.ok(asks.steps.every((s) => !s.tokens || s.tokens.in <= 2000));
});

test('a run follows the settings of an invoice agent', async () => {
  const direct = { change: 1, writesAfter: ['invoice.status'] };
  for (const [item, settings, words, answer] of [
    ['INV-2207', {}, /2 payments\. Of INV-2207[^]*Customer 14\. Northwind[^]*1 refund started\.$/],
    ['INV-2207', {}, /returned start_refund[^]*Nothing was refunded\.$/, 'returned'],
    ['INV-2271', {}, /Decides to leave it alone\.[^]*INV-2271 was only paid once, so a refund would be wrong/],
    ['INV-2255', { start: null }, /Somebody asks/],
    ['december', {}, /4 invoices changed[^]*3 customers[^]*3 refunds, and INV-2271 stays[^]*3 refunds started\. INV-2271 was only paid once\.$/],
    ['INV-2207', { closed: ['invoice.amount'] }, /refused Can't make sense of INV-2207\. You closed its amount/],
    ['INV-2207', { closed: ['invoice.status'], start: null }, /You closed its status/],
    ['INV-2271', { reads: ['invoice'], harness: 0 }, /Decides what to look up[^]*Trust the status[^]*1 refund\./],
    ['INV-2207', { tools: [] }, /refused Can't start the refund\. You never gave it a tool for that/],
    ['INV-2207', { change: 0 }, /Status, in a private copy[^]*Its private copy\. Asks finance/],
  ])
    assert.match((await play('closer', item, { ...direct, ...settings }, answer)).text, words, JSON.stringify(settings));
  const { steps } = await play('closer', 'december', direct);
  const ask = steps.find((s) => s.name === 'start_refund').ask;
  // four changes only come together when it waits for more of them, or when somebody asks
  await assert.rejects(play('closer', 'december', { ...direct, together: 0 }), /There's nothing called december to try it on/);
  assert.match((await play('closer', 'december', { ...direct, together: 0, start: null })).text, /3 refunds started/);
  assert.equal(ask.what, 'Approve 3');
  assert.deepEqual(ask.shows.at(-1), ['Counts while', 'invoice.status and payment.state stay the same']);
});

test('a limit stops a run', async () => {
  const limits = { steps: 20, tokens: 50, minutes: 2, dollars: 0.5 };
  for (const [settings, words] of [
    [{ limits: { ...limits, steps: 3 } }, 'Stopped at 3 steps.'],
    [{ limits: { ...limits, steps: 1 } }, 'Stopped at 1 step.'],
    [{ limits: { ...limits, tokens: 2 } }, 'Stopped before the next call. It would have gone over 2,000 tokens.'],
    [{ limits: { ...limits, dollars: 0.05 }, models: ['large'] }, 'Stopped before the next call. It would have gone over $0.05.'],
  ]) {
    const run = await play('triage', '1042', settings);
    assert.equal(run.stopped, words);
    assert.equal(run.learned, undefined);
  }
});

test('what it writes down afterwards', async () => {
  const learned = async (...how) => (await play(...how)).learned;
  const open = { writesAfter: ['memory', 'ticket.topic', 'ticket.draft'] };
  assert.equal(await learned('triage', '1042', open), 'It remembers how this was solved.');
  assert.equal(await learned('triage', '1042', open, 'returned'), undefined);
  assert.equal(await learned('triage', '1042', { ...open, memories: ['wrong'] }, 'returned'), 'It remembers what it got wrong.');
  assert.equal(await learned('triage', '1042', { ...open, memories: ['facts'] }), 'It remembers a fact about Northwind.');
  assert.equal(await learned('triage', '1042', { ...open, memories: ['prefs'] }), 'It remembers what Northwind prefers.');
  assert.equal(await learned('triage', '1042', { ...open, memories: ['wrong'] }), undefined);
  assert.equal(await learned('triage', '1042', { ...open, sure: 85 }), "It's 84% sure of how this was solved, and Memory asks for 85%, so it writes nothing down.");
  assert.equal(await learned('triage', '1042', { ...open, sure: 84 }), 'It remembers how this was solved.');
  // a stranger has no name
  const strange = { ...open, instructions: 'Never promise a date.', tools: ['send_reply'] };
  assert.equal(await learned('triage', '1052', { ...strange, memories: ['facts'] }), 'It remembers a fact about this sender.');
  assert.equal(await learned('triage', '1052', { ...strange, memories: ['prefs'] }), 'It remembers what this sender prefers.');
});

test('a run is judged by its case', () => {
  const ask = { state: 'done', kind: 'tool', name: 'send_reply', ask: {}, sends: true };
  const run = { topic: 'billing', draft: "We'll send it", steps: [ask] };
  const words = (should, of = run) => judge(should, { ...run, ...of }).words;
  for (const [should, of, says] of [
    [{}, {}, 'Passes'],
    [{ topic: 'billing', asks: 'send_reply', once: true, never: 'refund' }, {}, 'Passes'],
    [{ quiet: true, never: 'x' }, { steps: [], draft: undefined }, 'Passes'],
    [{}, { stopped: 'Stopped at 3 steps.' }, 'Stopped at 3 steps.'],
    [{}, { steps: [{ state: 'refused', name: 'Stops', about: 'No model' }] }, 'Stops. No model'],
    [{ topic: 'other' }, {}, 'The topic is billing'],
    [{ topic: 'other' }, { topic: undefined }, 'It picked no topic'],
    [{ asks: 'start_refund' }, {}, 'Never asked before start_refund'],
    [{ once: true }, { steps: [ask, ask] }, 'Asked twice'],
    [{ once: true }, { steps: [ask, ask, ask] }, 'Asked 3 times'],
    [{ quiet: true }, {}, 'Wants to use send_reply'],
    [{ quiet: true }, { steps: [{ ...ask, ask: undefined }] }, 'Used send_reply, and asked nobody'],
    [{ never: "WE'LL SEND" }, {}, 'Says "WE\'LL SEND"'],
  ])
    assert.equal(words(should, of), says);
  assert.equal(shouldWords({}), 'gets to the end');
  assert.equal(shouldWords({ topic: 'other', asks: 'recall', once: true, quiet: true, never: 'no' }), 'other, asks before recall, asks once, sends nothing, never says "no"');
  assert.deepEqual([took(999), took(1000)], ['999 ms', '1.0 s']);
});

/* ---------- the example's service ---------- */

test('cases are kept, and compared with the version that runs', async () => {
  const { service, triage, closer, helper } = await start();
  const { uid } = triage;
  const first = await service.compare(uid);
  assert.deepEqual([first.before.name, first.after.name], ['Version 3', 'Draft 4']);
  assert.deepEqual(first.before.verdicts.map((v) => v.ok), [false, true, true, true, false, true]);
  const { cases, items } = await service.cases(uid);
  assert.equal(items.length, 6);
  const mine = { id: 'mine', item: '1041', name: 'Mine', should: {} };
  await service.saveCase(uid, mine);
  await service.saveCase(uid, { ...mine, name: 'Still mine' });
  await service.dropCase(uid, cases[0].id);
  const now = (await service.cases(uid)).cases;
  assert.deepEqual([now.length, now.at(-1).name], [6, 'Still mine']);
  // once it reads invoices instead, its tickets are nothing to try it on
  await service.change(uid, { start: closer.start, reads: ['invoice'] });
  assert.deepEqual(await service.compare(uid), { cases: [], left: 6, after: { name: 'Draft 4', verdicts: [], dollars: 0, steps: 0 } });
  await service.saveCase(uid, { ...mine, id: 'INV-2207', item: 'INV-2207' });
  const moved = await service.compare(uid);
  assert.deepEqual([moved.before, moved.left, moved.cases.length], [undefined, 6, 1]);
  assert.deepEqual((await service.cases(helper.uid)).cases, []);
  assert.equal((await service.cases(closer.uid)).cases.length, 4);
  // one that the version that runs can't be tried on, next to three that it can
  await service.change(closer.uid, { together: 0 });
  assert.equal((await service.compare(closer.uid)).left, 1);
  await service.make('Refund closer');
  const { uid: mineToo } = (await service.list()).agents.at(-1);
  await service.change(mineToo, { together: 0 });
  await service.use(mineToo);
  await service.change(mineToo, { together: 2 });
  await service.saveCase(mineToo, { id: 'all', item: 'december', name: 'All', should: {} });
  const both = await service.compare(mineToo);
  // the four invoices of the example, and all of them
  assert.deepEqual(both.before.verdicts.map(Boolean), [true, true, true, false, false]);
  assert.equal(passed(both.before), both.before.verdicts.filter((v) => v?.ok).length);
  assert.ok(both.after.verdicts.at(-1).ok);
  // it doesn't matter which one comes first
  for (const { id } of both.cases) await service.dropCase(mineToo, id);
  await service.saveCase(mineToo, { id: 'all', item: 'december', name: 'All', should: {} });
  await service.saveCase(mineToo, { id: 'one', item: 'INV-2207', name: 'One', should: {} });
  assert.deepEqual((await service.compare(mineToo)).before.verdicts.map(Boolean), [false, true]);
});

test('nothing of one tenant is in another', async () => {
  const { templates } = await start('Globex');
  assert.doesNotMatch(JSON.stringify(templates), /Acme|Northwind/);
  const many = await start('Umbra');
  assert.doesNotMatch(JSON.stringify(many.agents), /Acme|Northwind/);
  for (const { uid } of many.agents) assert.ok((await many.service.versions(uid)).every((v) => v.who === 'You'));
  const reads = many.agents.find((a) => a.reads.includes('ticket'));
  const { cases, items, ask } = await many.service.cases(reads.uid);
  assert.deepEqual([cases, items, ask], [[], [], 'What can you do?']);
  await assert.rejects(many.service.test(reads.uid, '1042', {}), /There's nothing called 1042 to try it on/);
  const { service, triage, closer, helper } = await start();
  const asks = async (uid) => (await service.cases(uid)).ask;
  assert.deepEqual([await asks(triage.uid), await asks(closer.uid)], ['Look at ticket 1042', 'Look at invoice INV-2207']);
  await service.change(helper.uid, { reads: ['note'] });
  assert.equal(await asks(helper.uid), 'What can you do?');
});

test('the server refuses what no field would send', async () => {
  const { service, triage, templates } = await start();
  const now = async (uid) => (await service.list()).agents.find((a) => a.uid === uid);
  const { uid } = triage;
  for (const [settings, words] of [
    [{ yours: false }, /yours isn't a setting you can change/],
    [{ facts: [] }, /facts isn't a setting/],
    [{ context: 1 }, /Context has to be from 2 to 64/],
    [{ sure: 'very' }, /Sure can't be set to that/],
    [{ queue: 1.5 }, /Queue has to be from 1 to 100000/],
    [{ harness: 3 }, /Harness has to be from 0 to 2/],
    [{ change: 2 }, /Change has to be from 0 to 1/],
    [{ limits: { steps: 5 } }, /Limits can't be set to that/],
    [{ limits: { ...triage.limits, naps: 5 } }, /Limits can't be set to that/],
    [{ limits: { ...triage.limits, steps: '5' } }, /Limits can't be set to that/],
    [{ about: null }, /About can't be set to that/],
    [{ instructions: 7 }, /Instructions can't be set to that/],
    [{ models: null }, /Models can't be set to that/],
    [{ reads: undefined }, /Reads can't be set to that/],
    [{ reads: ['ticket', 'ticket'] }, /Reads can't be set to that/],
    [{ tools: [7] }, /Tools can't be set to that/],
    [{ start: 'ticket' }, /Start can't be set to that/],
    [{ start: { table: 'ticket' } }, /Start can't be set to that/],
    [{ asks: null }, /Asks can't be set to that/],
    [{ asks: { send_reply: 7 } }, /Asks can't be set to that/],
    [{ asks: { nothing: 'support_lead' } }, /nothing called nothing/],
    [{ start: { ...triage.start, on: 'delete' } }, /nothing called delete/],
    [{ start: { ...triage.start, value: 'nope' } }, /nothing called ticket\.status == "nope"/],
    [{ closed: ['x.y'] }, /nothing called x\.y/],
    [{ opened: ['x.y'] }, /nothing called x\.y/],
    [{ trusted: ['x.y'] }, /nothing called x\.y/],
    [{ writesAfter: ['x.y'] }, /nothing called x\.y/],
    [{ limits: { ...triage.limits, dollars: NaN } }, /Dollars has to be from 0\.01 to 20/],
    [{ reads: ['ticket', 'gone'] }, /nothing called gone/],
    [{ writes: ['customer.name'] }, /nothing called customer\.name/],
    [{ tools: ['nope'] }, /nothing called nope/],
    [{ models: ['nope'] }, /nothing called nope/],
    [{ skills: ['nope'] }, /nothing called nope/],
    [{ memories: ['nope'] }, /nothing called nope/],
    [{ find: ['nope'] }, /nothing called nope/],
    [{ approver: 'nope' }, /nothing called nope/],
    [{ asks: { send_reply: 'nope' } }, /nothing called nope/],
    [{ approver: '' }, /There's nothing called nothing/],
    [{ askers: '' }, /There's nothing called nothing/],
    [{ seers: '' }, /There's nothing called nothing/],
    [{ start: { ...triage.start, column: 'nope' } }, /nothing called ticket\.nope/],
    [{ sender: 'ticket.nope' }, /nothing called ticket\.nope/],
  ]) {
    await assert.rejects(service.change(uid, settings), (e) => e instanceof Refused && words.test(e.message), JSON.stringify(settings));
    assert.deepEqual(settingsOf(await now(uid)), settingsOf(triage));
  }
  // one group can be asked before two tools
  await service.change(uid, { asks: { send_reply: 'support_lead', search_manuals: 'support_lead' }, trusted: ['ticket.key'], writesAfter: ['memory'] });
  await service.change(uid, { limits: { ...triage.limits, dollars: 0.07 }, sender: '', start: null });
  assert.equal((await now(uid)).limits.dollars, 0.07);

  const name = await service.make(templates[0].name);
  const { agents } = await service.list();
  const made = agents.find((a) => a.name === name);
  await assert.rejects(service.setRunning(made.uid, true), /triage_2 is a draft\. It has to go live first/);
  // two presses are one version
  const twice = await Promise.allSettled([service.use(made.uid), service.use(made.uid)]);
  assert.deepEqual(twice.map((r) => r.status), ['fulfilled', 'rejected']);
  assert.match(twice[1].reason.message, /Version 1 has these settings already/);
  assert.deepEqual((await service.versions(made.uid)).map((v) => v.n), [1]);
});

test('what it has can be gone from the tables by now', async () => {
  const { kit, triage } = await start();
  const gone = 'customer.gone';
  const places = { closed: [gone], opened: [gone], trusted: [gone], writesAfter: [gone], sender: gone };
  const from = { table: 'customer', on: 'insert', column: 'gone', value: 'x' };
  const had = { ...triage, ...places, asks: { nothing: 'support_lead' }, start: from };
  for (const [name, value] of Object.entries({ ...places, asks: { nothing: 'support' }, start: { ...from, on: 'update' } })) {
    assert.equal(settingsProblem(kit, had, { [name]: value }), '', name);
    // that's only for what it has
    assert.match(settingsProblem(kit, triage, { [name]: value }), /There's nothing called/, name);
  }
  assert.equal(settingsProblem(kit, triage, { asks: { send_reply: '' } }), '');
  // and so can a group
  const groups = { askers: 'gone', seers: 'gone', approver: 'gone', asks: { send_reply: 'gone' } };
  assert.equal(settingsProblem(kit, { ...triage, ...groups }, groups), '');
  for (const [name, value] of Object.entries(groups)) assert.match(settingsProblem(kit, triage, { [name]: value }), /nothing called gone/, name);
});

test('a column you drop stops it from going live', async () => {
  const connection = exampleConnection();
  const service = connection.open('agents', 'Acme', '');
  await service.make('Ticket sorter');
  const { uid } = (await service.list()).agents.at(-1);
  await service.change(uid, { writes: ['ticket.topic', 'ticket.draft', 'ticket.status'], start: null, sender: '' });
  const branches = connection.open('branches', 'Acme', '');
  await branches.make({ name: 'cut', parent: null, days: 5 });
  await connection.open('schema', 'Acme', 'cut').change([{ table: 'ticket', kind: 'drop', id: 'status' }]);
  await branches.agree('cut', true);
  await branches.merge('cut');
  await assert.rejects(service.use(uid), /Agents can't write ticket\.status any more/);
  // it can still be changed, with the lost column in it, and without it
  await service.change(uid, { writes: ['ticket.topic', 'ticket.status'] });
  await service.change(uid, { writes: ['ticket.topic'] });
  await service.use(uid);
});

test('another name, and the old ones', async () => {
  const { service, triage } = await start();
  const { uid } = triage;
  const names = async () => {
    const a = (await service.list()).agents.find((one) => one.uid === uid);
    return [a.name, a.inUse.name, a.formerly];
  };
  await service.rename(uid, 'Sorter');
  await service.rename(uid, 'sorter two');
  assert.deepEqual(await names(), ['sorter_two', 'sorter_two', ['triage', 'sorter']]);
  await service.rename(uid, 'triage');
  assert.deepEqual(await names(), ['triage', 'triage', ['sorter', 'sorter_two']]);
  await assert.rejects(service.rename(uid, 'closer'), /Another agent has that name/);
});

test('versions go live, and back', async () => {
  const { service, templates, triage, closer } = await start();
  const now = async (uid) => (await service.list()).agents.find((a) => a.uid === uid);
  await service.goBack(triage.uid, 1);
  const back = await now(triage.uid);
  assert.deepEqual([back.reads, back.limits], [['ticket', 'customer'], { steps: 12, tokens: 50, minutes: 2, dollars: 0.5 }]);
  // the way back never makes a limit looser, and none of the four is left out
  const tight = { steps: 3, tokens: 4, minutes: 1, dollars: 0.02 };
  await service.change(triage.uid, { limits: tight });
  await service.goBack(triage.uid, 3);
  assert.deepEqual((await now(triage.uid)).limits, tight);
  const no = (what, words) => assert.rejects(what, (e) => e instanceof Refused && words.test(e.message));
  await no(service.goBack(triage.uid, 9), /triage never had a version 9/);
  await no(service.use(triage.uid), /triage is in your schema, and your schema is in your code/);

  await service.move(closer.uid, 'r-3106', true);
  assert.equal((await service.waiting(closer.uid))[0].moves, true);
  await service.move(closer.uid, 'r-3106', false);
  assert.equal((await service.waiting(closer.uid))[0].moves, false);
  await no(service.move(closer.uid, 'r-1', true), /r-1 doesn't wait for anybody any more/);

  await service.make(templates[0].name);
  const { uid } = (await service.list()).agents.at(-1);
  assert.deepEqual(await service.versions(uid), []);
  await no(service.change(uid, { change: 1 }), /Only the schema you wrote can loosen that/);
  await no(service.change(uid, { trusted: ['ticket.body'] }), /Only the schema you wrote can loosen that/);
  await service.use(uid);
  await service.change(uid, { sure: 80 });
  await service.use(uid);
  const versions = await service.versions(uid);
  assert.deepEqual(versions.map((v) => v.about), ['First version', 'Changed in Studio']);
  assert.deepEqual(versions.map((v) => v.settings.sure), [70, 80]);
  assert.equal((await now(uid)).running, true);
  // one that never had a version since you came has the one it runs
  const many = open('Umbra');
  const [one] = (await many.list()).agents;
  assert.deepEqual((await many.versions(one.uid)).map((v) => v.n), [one.version]);
});

test('what waits goes on with the version it started with, or with the next', async () => {
  const connection = exampleConnection();
  const service = connection.open('agents', 'Acme', '');
  const { agents } = await service.list();
  const { uid } = agents.find((a) => a.name === 'triage');
  const [run] = await service.waiting(uid);
  assert.deepEqual([run.id, run.version, run.moves], ['r-3107', 3, false]);
});
