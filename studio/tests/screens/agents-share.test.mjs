// What an agent is made of, asked directly and without a screen: its checks, its schema and its test runs.
import assert from 'node:assert/strict';
import { test } from 'node:test';
// this lets plain Node find '@lotaki/studio' and read TypeScript
import '../../scripts/read-edition.mjs';

const {
  agentSheets, blocks, checksOf, differences, fromTemplate, hasChanges, holds, isEmpty, judge, listed, noWord, onlyLocal,
  rust, schemaText, sheetColor, sheetWords, shouldWords, spread, stopsOf, SUMMARIES, took, valuesOf,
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
  const calm = { ...closer, start: null, closed: [...closer.closed, 'invoice.status'], asks: {} };
  assert.ok(!saying(kit, calm, /nobody is named/));
  // a tool that somebody took away from the person who asks
  assert.ok(!saying(kit, { ...triage, trusted: ['ticket.subject', 'ticket.body', 'manual.title', 'manual.text', 'customer.name'] }, /nobody is named/));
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
    /\n\ntool send_reply:\n {4}to {7}ticket\.from_address\n/,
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

  const words = (a) => noWord(a).map((w) => w.words);
  assert.ok(words(closer).includes('Plans first') && words(closer).includes('Wait 10 minutes, up to 20 changes'));
  assert.ok(words(helper).includes('support_lead approves its private copy'));
  assert.ok(words({ ...helper, instructions: ' ', find: [] }).includes('Instructions, not written yet'));
  assert.ok(!words({ ...helper, find: [] }).some((w) => /Finds things/.test(w)));
});

test('the same agent in Rust', async () => {
  const { kit, triage, closer } = await start();
  const text = rust(kit, triage, 'Look at ticket 1042');
  assert.match(text, /^let triage = Agent::new\("triage"\)\n {4}\.model\(Model::first\("small"\)\.or\("large"\)\)\n {4}\.harness/);
  assert.match(text, /\.tool\(send_reply\)[^]*\.start\("Look at ticket 1042"\)/);
  for (const name of ['match', 'acme', 'mika', 'run']) assert.match(rust(kit, { ...triage, name }, ''), new RegExp(`^let ${name}_agent = Agent::new\\("${name}"\\)`));
  assert.match(rust(kit, closer, ''), /it plans first\. That part has no name in Rust yet/);
  assert.match(rust(kit, { ...closer, harness: 2, models: [] }, ''), /none yet[^]*follows fixed steps/);
});

test('what changed is said line by line', async () => {
  const { kit, triage, closer, helper } = await start();
  const titles = (a) => differences(kit, a.inUse, a).map((d) => d.title);
  assert.deepEqual(titles(triage), ['Instructions', 'Schema']);
  assert.deepEqual(titles({ ...closer, change: 1, writesAfter: ['invoice.status'], limits: { ...closer.limits, steps: 5 } }), ['Schema', 'Not in the schema language yet']);
  assert.deepEqual(titles(closer), []);
  assert.deepEqual(titles(helper), []);
  assert.ok(hasChanges(triage) && !hasChanges(helper));
  // what you said about something it doesn't have makes no difference, and nor does the order
  const same = { ...helper, asks: { refund: 'finance' }, writesAfter: ['ticket.topic'], reads: helper.reads.toReversed(), about: `${helper.about} ` };
  assert.ok(!hasChanges(same));
  for (const [name, value] of Object.entries({ ...{ skills: ['tone_of_voice'], askers: 'finance', seers: 'finance' }, sure: 75, answer: 700, queue: 7, waitDays: 2, find: [], memories: [] }))
    assert.ok(hasChanges({ ...helper, [name]: value }), name);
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
    [{ ...empty, tools: ['refund'] }, 'tools refund', /can use this without asking/],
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
  assert.deepEqual(Object.values(of(empty)), ['Not written yet', 'A new gone', 'No model', 'Nothing', 'Nothing', 'None', 'Private copy', '20 steps', 'On a copy', 'Draft 3']);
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
  assert.match(noted, /what it knows about Northwind:\nTheir year ends in March\nNorthwind wants refunds to their bank/);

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
    ['1042', { reads: ['ticket'], tools: ['send_reply'] }, /Reads the ticket/],
    ['1042', { reads: ['ticket', 'customer'] }, /refused search_manuals\. Finds nothing, because it can't read them\. Manuals are off under Knowledge/],
    ['1042', { tools: ['recall'] }, /recall\. By words\. How it finds things, under Knowledge\. 3 pieces found/],
    ['1042', { tools: ['recall'], find: [] }, /recall\. Nothing to search by\. Nothing is on for finding things/],
    ['1042', { asks: {} }, /send_reply\. Has to ask, and nobody is named\. send_reply needs a person after a stranger's text/],
    ['1042', {}, /Sorted as billing\. The reply was sent back/, 'returned'],
    ['1041', {}, /search_manuals\. Nothing about it/],
    ['1052', {}, /Topic other, and nothing to answer/],
    ['1052', { instructions: 'Never promise a date.' }, /refused Every open invoice\. It may not write status/],
    ['1052', { instructions: '', writes: ['invoice.status'], writesAfter: ['invoice.status'] }, /done Every open invoice\. Status/],
    ['1038', { instructions: '' }, /Topic billing, and nothing to answer/],
  ])
    assert.match((await play('triage', item, settings, answer)).text, words, JSON.stringify(settings));

  // without any text from outside nobody has to be asked
  const safe = { start: null, trusted: ['ticket.subject', 'ticket.body', 'manual.title', 'manual.text', 'customer.name', 'customer.plan'], asks: {}, tools: ['send_reply'], reads: ['ticket'] };
  assert.match((await play('triage', '1042', safe)).text, /Somebody asks\. Who may ask it, under Start[^]*Changes are saved as it goes[^]*done send_reply\. Sends the draft\. Nobody is asked before send_reply/);
  await assert.rejects(play('triage', 'nothing'), /There's nothing called nothing to try it on/);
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
  // a stranger has no name
  const strange = { ...open, instructions: 'Never promise a date.', tools: ['send_reply'] };
  assert.equal(await learned('triage', '1052', { ...strange, memories: ['facts'] }), 'It remembers a fact about this sender.');
  assert.equal(await learned('triage', '1052', { ...strange, memories: ['prefs'] }), 'It remembers what this sender prefers.');
});

test('a run is judged by its case', () => {
  const ask = { state: 'done', kind: 'tool', name: 'send_reply', ask: {} };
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
  assert.deepEqual(await service.compare(uid), { cases: [], after: { name: 'Draft 4', verdicts: [], dollars: 0, steps: 0 } });
  await service.saveCase(uid, { ...mine, id: 'INV-2207', item: 'INV-2207' });
  assert.equal((await service.compare(uid)).before, undefined);
  assert.deepEqual((await service.cases(helper.uid)).cases, []);
  assert.equal((await service.cases(closer.uid)).cases.length, 4);
});

test('versions go live, and back', async () => {
  const { service, templates, triage, closer } = await start();
  const now = async (uid) => (await service.list()).agents.find((a) => a.uid === uid);
  await service.goBack(triage.uid, 1);
  const back = await now(triage.uid);
  assert.deepEqual([back.reads, back.limits.steps], [['ticket', 'customer'], 12]);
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
  assert.deepEqual((await service.versions(uid)).map((v) => v.about), ['First version', 'Changed in Studio']);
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
