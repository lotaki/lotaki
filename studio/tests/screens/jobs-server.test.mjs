// What the example server does with jobs, asked directly. What it refuses, a real one has to refuse too.
import assert from 'node:assert/strict';
import { test } from 'node:test';
// this lets plain Node find '@lotaki/studio' and read TypeScript
import '../../scripts/read-edition.mjs';

const { Refused } = await import('../../core/index.ts');
const { exampleConnection } = await import('../../connections/example/index.ts');
const { runsOf } = await import('../../plugins/jobs/share/index.ts');

const refuses = (does, words) =>
  assert.rejects(does, (e) => {
    assert.ok(e instanceof Refused, String(e));
    assert.match(e.message, words);
    return true;
  });
const NOW = Date.parse('2026-12-29T18:00:00Z');
const HOUR = 3_600_000;
const open = (tenant = 'Acme') => {
  const jobs = exampleConnection().open('jobs', tenant, '');
  const job = async (id) => (await jobs.look()).jobs.find((j) => j.id === id);
  const run = async (id) => (await jobs.look()).runs.find((r) => r.id === id);
  return { jobs, job, run };
};
const CRON = { kind: 'cron', cron: ' 0 6 * * * ', zone: 'Europe/Berlin' };
const MINE = { id: 'mine', calls: 'find_late_invoices', starts: CRON, overlaps: false };

test('a schedule of your own', async () => {
  const { jobs, job, run } = open();
  await jobs.save(MINE);
  const made = await job('mine');
  assert.deepEqual([made.from, made.per, made.starts.cron, made.writes, 'overlaps' in made], ['here', 'tenant', '0 6 * * *', ['invoice.status'], false]);
  const id = await jobs.runNow('mine');
  assert.equal((await run(id)).cause.by, 'You');

  // changing it keeps whether it's paused, and its runs go along with a new name
  await jobs.setPaused('mine', true);
  await jobs.save({ ...MINE, id: 'yours', calls: 'send_weekly_numbers', starts: { kind: 'every', each: 2, unit: 'hour', from: 0 }, overlaps: true }, 'mine');
  const changed = await job('yours');
  assert.deepEqual([changed.paused, changed.overlaps, changed.starts.from, changed.writes], [true, true, NOW, []]);
  assert.equal(await job('mine'), undefined);
  assert.equal((await run(id)).job, 'yours');
  await jobs.remove('yours');
  assert.equal(await job('yours'), undefined);
  // what it did stays, and nothing starts again
  assert.equal((await run(id)).job, 'yours');
  // another one with that name starts without them, and doesn't take them along
  const ofJob = async (name) => runsOf((await jobs.look()).runs, name).map((r) => r.id);
  await jobs.save({ ...MINE, id: 'yours' });
  assert.deepEqual(await ofJob('yours'), []);
  await jobs.save(MINE, 'yours');
  assert.equal((await run(id)).job, 'yours');
  // nor the ones somebody planned, which have the name of the function
  await jobs.save({ ...MINE, id: 'find_late_invoices' });
  assert.deepEqual(await ofJob('find_late_invoices'), []);
  await jobs.save({ ...MINE, id: 'late' }, 'find_late_invoices');
  assert.equal((await run('j-381')).job, 'find_late_invoices');
  await jobs.remove('mine');

  for (const [parts, words] of [
    [{ id: 'new' }, /A name starts with a letter/],
    [{ id: 'Not this' }, /A name starts with a letter/],
    [{ id: 'sync_crm' }, /There's a job called sync_crm already/],
    [{ calls: 'nothing' }, /no function called nothing/],
    [{ calls: 'send_reminder' }, /needs to know which invoice, so it can't be on a schedule/],
    [{ starts: { ...CRON, cron: '61 * * * *' } }, /The minute goes from 0 to 59/],
    [{ starts: { ...CRON, zone: 'Mars/Base' } }, /no time zone called Mars\/Base/],
    [{ starts: { kind: 'every', each: 0, unit: 'hour', from: 0 } }, /Every how many/],
    [{ starts: { kind: 'every', each: 1.5, unit: 'hour', from: 0 } }, /Every how many/],
    [{ starts: { kind: 'every', each: 1, unit: 'blink', from: 0 } }, /Every how many/],
    [{ starts: { kind: 'every', each: 1, unit: 'toString', from: 0 } }, /Every how many/],
    [{ starts: { kind: 'every', each: 1e300, unit: 'day', from: 0 } }, /a whole number from 1 to 9999/],
    [{ starts: { ...CRON, cron: 'constructor' } }, /It has 1 part, and it needs 5/],
    [{ starts: { ...CRON, zone: undefined } }, /no time zone called undefined/],
  ])
    await refuses(() => jobs.save({ ...MINE, ...parts }), words);
  await refuses(() => jobs.save(MINE, 'nothing'), /no job called nothing in Acme/);
  await refuses(() => jobs.save(MINE, 'chase_invoices'), /chase_invoices comes with your code/);
  await refuses(() => jobs.remove('rank_customers'), /comes with your plugin. Pause it/);
  await refuses(() => jobs.setPaused('nothing', true), /no job called nothing in Acme/);
});

test('running one now', async () => {
  const { jobs, run } = open();
  assert.equal(await jobs.runNow('weekly_numbers'), 'j-432');
  assert.equal((await run('j-432')).state, 'done');
  await refuses(() => jobs.runNow('sync_crm'), /follows changes/);
  await refuses(() => jobs.runNow('rank_customers'), /rank_customers is still running/);
  // once that one is stopped it can
  await jobs.cancel('j-430');
  await jobs.runNow('rank_customers');
  await refuses(() => jobs.runNow('nothing'), /no job called nothing/);
  // a job for the whole server belongs to whoever runs it
  const theirs = exampleConnection({}, { operator: false }).open('jobs', 'Acme', '');
  await refuses(() => theirs.runNow('exchange_rates'), /./);
  await refuses(() => theirs.setPaused('exchange_rates', true), /./);
  await refuses(() => theirs.cancel('j-429'), /the right "server"/);
  await refuses(() => theirs.retry('j-429'), /the right "server"/);
  await refuses(() => theirs.setAside('j-429'), /the right "server"/);
  await theirs.setPaused('weekly_numbers', true);
});

test('one that failed', async () => {
  const { jobs, job, run } = open();
  await refuses(() => jobs.retry('j-429'), /didn't fail/);
  await refuses(() => jobs.retry('j-1'), /no run called j-1 in Acme/);
  // the job stopped there, so it goes on with the two that waited behind it
  await jobs.retry('j-418');
  assert.deepEqual([(await run('j-418')).state, (await run('j-418')).tries.length], ['done', 6]);
  assert.deepEqual([(await job('sync_crm')).stuck, (await job('sync_crm')).place.behind], [undefined, 0]);
  const after = (await jobs.look()).runs.filter((r) => r.job === 'sync_crm').map((r) => r.cause.words);
  assert.deepEqual(after, ['Alpine Foods', 'Northwind', 'Contoso']);
  // in the order they were made
  const places = runsOf((await jobs.look()).runs, 'sync_crm').map((r) => r.cause.lsn);
  assert.deepEqual(places, places.toSorted((a, b) => b - a));
  // one that was set aside holds nothing up
  const { length } = (await jobs.look()).runs;
  await jobs.retry('j-404');
  assert.equal((await jobs.look()).runs.length, length);
  await refuses(() => jobs.setAside('j-418'), /No job waits at j-418/);

  const other = open();
  await other.jobs.setAside('j-418');
  assert.equal((await other.run('j-418')).state, 'aside');
  assert.equal((await other.job('sync_crm')).stuck, undefined);
});

test('a paused job leaves what waits', async () => {
  for (const does of ['setAside', 'retry']) {
    const { jobs, job, run } = open();
    const ran = async () => runsOf((await jobs.look()).runs, 'sync_crm').length;
    // it's stuck, so carrying on alone doesn't run them either
    await jobs.setPaused('sync_crm', true);
    await jobs.setPaused('sync_crm', false);
    assert.deepEqual([await ran(), (await job('sync_crm')).place.behind], [1, 3]);
    await jobs.setPaused('sync_crm', true);
    await jobs[does]('j-418');
    const now = await job('sync_crm');
    assert.deepEqual([await ran(), now.stuck, now.place.behind], [1, undefined, 2], does);
    // it's right behind that one
    assert.equal(now.place.at, (await run('j-418')).cause.lsn);
    await jobs.setPaused('sync_crm', false);
    assert.deepEqual([await ran(), (await job('sync_crm')).place.behind], [3, 0]);
    // and once is enough
    await jobs.setPaused('sync_crm', false);
    assert.equal(await ran(), 3);
  }
});

test('trying again while another run goes on', async () => {
  const { jobs, run } = open();
  await refuses(() => jobs.retry('j-377'), /rank_customers is still running/);
  await jobs.cancel('j-430');
  await jobs.retry('j-377');
  assert.equal((await run('j-377')).state, 'done');
});

test('stopping one', async () => {
  const { jobs, run } = open();
  await jobs.cancel('j-430');
  const stopped = await run('j-430');
  assert.deepEqual([stopped.state, stopped.tries[0].ms], ['cancelled', 240_000]);
  // the change it was for isn't lost
  await jobs.cancel('j-431');
  const aside = await run('j-431');
  assert.deepEqual([aside.state, aside.again, aside.tries[0].ms], ['aside', undefined, 10_000]);
  await refuses(() => jobs.cancel('j-431'), /j-431 is over already/);
});

test('one that is planned', async () => {
  const { jobs } = open();
  const zone = 'Europe/Berlin';
  const ids = async () => (await jobs.look()).planned.map((p) => p.id);
  assert.deepEqual(await ids(), ['p-31', 'p-32']);
  // the next one comes first
  const id = await jobs.plan({ calls: 'send_reminder', input: ' INV-2271 ', at: NOW + HOUR, zone });
  assert.deepEqual(await ids(), [id, 'p-31', 'p-32']);
  assert.equal((await jobs.look()).planned[0].input, 'INV-2271');
  await jobs.move(id, NOW + 1000 * HOUR);
  assert.deepEqual(await ids(), ['p-31', 'p-32', id]);
  await jobs.unplan(id);
  // what a function has no use for isn't kept, and an id is never used twice
  const other = await jobs.plan({ calls: 'find_late_invoices', input: 'x', at: NOW + HOUR, zone });
  assert.notEqual(other, id);
  assert.equal((await jobs.look()).planned[0].input, '');

  for (const [parts, words] of [
    [{ input: ' ' }, /needs to know which invoice/],
    [{ at: NOW }, /over already/],
    [{ at: NaN }, /over already/],
    [{ at: Infinity }, /before the year 10000/],
    [{ at: Date.UTC(10_000, 0) }, /before the year 10000/],
    [{ zone: 'Mars/Base' }, /no time zone/],
    [{ calls: 'nothing' }, /no function called nothing/],
  ])
    await refuses(() => jobs.plan({ calls: 'send_reminder', input: 'INV-2271', at: NOW + HOUR, zone, ...parts }), words);
  await refuses(() => jobs.move('p-31', NOW - 1), /over already/);
  await refuses(() => jobs.move('p-1', NOW + HOUR), /Nothing called p-1 is planned in Acme/);
  await refuses(() => jobs.unplan('p-1'), /Nothing called p-1/);
});

test('a tenant without any, and one for the whole server', async () => {
  const { jobs } = open('Globex');
  const { jobs: all, planned, runs, works, zone } = await jobs.look();
  assert.deepEqual([all, planned, runs, works, zone], [[], [], [], [], 'UTC']);
  await refuses(() => jobs.save(MINE), /no function called find_late_invoices/);
  // Umbra has functions and no job yet
  const umbra = open('Umbra');
  assert.ok((await umbra.jobs.look()).works.length);
  assert.equal(await umbra.jobs.plan({ calls: 'find_late_invoices', input: '', at: NOW + HOUR, zone: 'UTC' }), 'p-1');
  assert.equal(await (await umbra.jobs.save(MINE), umbra.jobs.runNow('mine')), 'j-1');
});
