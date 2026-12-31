// When something runs: cron, intervals, time zones and the words for them. Without a screen.
import assert from 'node:assert/strict';
import { test } from 'node:test';
// this lets plain Node find '@lotaki/studio' and read TypeScript
import '../../scripts/read-edition.mjs';

const share = await import('../../plugins/jobs/share/index.ts');
const { clockAt, cronWords, fieldAt, fromNow, momentOf, nextFor, nextOf, readCron, span, startWords, took, tookOf, whenWords } = share;

const at = (text) => Date.parse(`${text}Z`);
const iso = (times) => times.map((t) => new Date(t).toISOString().slice(0, 16));
const next = (cron, zone, after, count) => iso(nextOf(readCron(cron).cron, zone, at(after), count));

test('an expression in words', () => {
  for (const [cron, words] of [
    ['* * * * *', 'Every minute'],
    ['*/1 * * * *', 'Every minute'],
    [' */15  * * * * ', 'Every 15 minutes'],
    // it starts again at every full hour, so it isn't every 45 minutes
    ['*/45 * * * *', 'Every hour at 0 and 45 minutes past'],
    ['0 * * * *', 'Every hour on the hour'],
    ['1 * * * *', 'Every hour at 1 minute past'],
    ['5/20 * * * *', 'Every hour at 5, 25 and 45 minutes past'],
    ['0 */6 * * *', 'Every 6 hours from midnight, on the hour'],
    ['30 */6 * * *', 'Every 6 hours from midnight, at 30 minutes past'],
    ['*/10 */6 * * *', 'Every 10 minutes in every 6th hour from midnight'],
    ['0 */5 * * *', 'At 00:00, 05:00, 10:00, 15:00 and 20:00 every day'],
    ['*/5 9-17 * * *', 'Every 5 minutes from 09:00 to 17:55'],
    ['*/5 9,14 * * *', 'Every 5 minutes in the hours of 09 and 14'],
    ['0 9-17 * * *', 'Every hour on the hour, from 09:00 to 17:00'],
    ['0 9-17 * * 1-5', 'Every hour on the hour, from 09:00 to 17:00, on weekdays'],
    ['0,30 1,2,3,5 * * *', 'Every hour at 0 and 30 minutes past, in the hours of 01, 02, 03 and 05'],
    ['30 7 * * MON', 'At 07:30 on Mondays'],
    ['0 9 * * 1-5', 'At 09:00 on weekdays'],
    ['0 3 * * 6,0', 'At 03:00 at weekends'],
    ['0 3 * * 7', 'At 03:00 on Sundays'],
    ['0 3 * * 5-7', 'At 03:00 on Fridays, Saturdays and Sundays'],
    ['0 3 * * 2-4', 'At 03:00 from Tuesday to Thursday'],
    ['0 3 1,15 * *', 'At 03:00 on the 1st and 15th of every month'],
    ['0 3 1-7 * *', 'At 03:00 on the 1st to the 7th of every month'],
    ['0 3 */2 * *', 'At 03:00 on every 2nd day from the 1st of every month'],
    ['0 3 11,12,13,21,22,23 * *', 'At 03:00 on the 11th, 12th, 13th, 21st, 22nd and 23rd of every month'],
    ['0 3 * 1,7 *', 'At 03:00 every day in January and July'],
    ['0 3 * jan 1', 'At 03:00 on Mondays in January'],
    ['0 3 1 jan *', 'At 03:00 on the 1st of January'],
    // either day is enough, unless one of them starts with a star
    ['0 3 13 * 5', 'At 03:00 on the 13th of every month, and also on Fridays'],
    ['0 3 13 2 5', 'At 03:00 on the 13th of February, and also on Fridays then'],
    ['0 3 */2 * 1', 'At 03:00 on every 2nd day from the 1st of every month, but only on Mondays'],
    ['@daily', 'At 00:00 every day'],
    ['@Hourly', 'Every hour on the hour'],
  ])
    assert.equal(cronWords(readCron(cron).cron), words, cron);
});

test('an expression that is wrong says why', () => {
  for (const [cron, why] of [
    ['', /^Write 5 parts: minute, hour/],
    ['*', /It has 1 part, and it needs 5/],
    // words every object in JavaScript has
    ['constructor', /It has 1 part, and it needs 5/],
    ['__proto__', /It has 1 part, and it needs 5/],
    ['* * *', /It has 3 parts/],
    ['* * * * * *', /It has 6 parts/],
    ['@nope', /isn't one of the words. They are @hourly, @daily/],
    ['60 * * * *', /The minute goes from 0 to 59, and 60 isn't in there/],
    ['0 0 0 * *', /The day of the month goes from 1 to 31/],
    ['a * * * *', /“a” isn't a minute/],
    ['0 0 * foo *', /“foo” isn't a month/],
    ['-5 * * * *', /“” isn't a minute/],
    ['1-2-3 * * * *', /isn't a range. Write one like 1-5/],
    ['5-1 * * * *', /goes backwards/],
    ['*/0 * * * *', /The step after the \/ is a whole number from 1, and “0” isn't/],
    ['*/1e1 * * * *', /and “1e1” isn't/],
    ['1/ * * * *', /“1\/” isn't a minute/],
    ['/2 * * * *', /“\/2” isn't a minute/],
    ['1/2/3 * * * *', /“1\/2\/3” isn't a minute/],
    ['1,, * * * *', /“1,,” isn't a minute/],
    ['0 0 31 2 *', /That day never comes/],
    ['0 0 31 2 */2', /That day never comes/],
  ])
    assert.match(readCron(cron).why ?? 'fine', why, cron);
});

test('when it runs next', () => {
  assert.deepEqual(next('0 9 * * 1-5', 'UTC', '2027-01-01T10:00', 2), ['2027-01-04T09:00', '2027-01-05T09:00']);
  assert.deepEqual(next('0 9 * * *', 'Asia/Kolkata', '2026-01-01T00:00', 1), ['2026-01-01T03:30']);
  // the moment itself is over
  assert.deepEqual(next('0 9 * * *', 'UTC', '2026-01-01T09:00', 1), ['2026-01-02T09:00']);
  assert.deepEqual(next('0 0 29 2 *', 'UTC', '2026-01-01T00:00', 2), ['2028-02-29T00:00', '2032-02-29T00:00']);
  // on a Sunday it's 28 years apart, and 40 around a year like 2100 that has none
  assert.deepEqual(next('0 0 29 2 */7', 'UTC', '2032-03-01T00:00', 1), ['2060-02-29T00:00']);
  assert.deepEqual(next('0 0 29 2 */7', 'UTC', '2088-03-01T00:00', 1), ['2128-02-29T00:00']);
  assert.deepEqual(next('0 0 13 * 5', 'UTC', '2026-01-10T00:00', 3), ['2026-01-13T00:00', '2026-01-16T00:00', '2026-01-23T00:00']);
  assert.deepEqual(next('0 0 */2 * 1', 'UTC', '2026-01-01T00:00', 2), ['2026-01-05T00:00', '2026-01-19T00:00']);
  assert.deepEqual(next('0 0 31 2 1', 'UTC', '2026-01-01T00:00', 2), ['2026-02-02T00:00', '2026-02-09T00:00']);
});

test('when the clock changes', () => {
  // it goes from 02:00 to 03:00 on 29 March, so 02:30 comes as an hour later, once
  assert.deepEqual(next('30 2 * * *', 'Europe/Berlin', '2026-03-28T00:00', 3), ['2026-03-28T01:30', '2026-03-29T01:30', '2026-03-30T00:30']);
  assert.deepEqual(next('0 2,3 * * *', 'Europe/Berlin', '2026-03-28T23:30', 2), ['2026-03-29T01:00', '2026-03-30T00:00']);
  // and from 03:00 back to 02:00 on 25 October, so a set hour runs in the first one and "every hour" in both
  assert.deepEqual(next('30 2 * * *', 'Europe/Berlin', '2026-10-24T12:00', 2), ['2026-10-25T00:30', '2026-10-26T01:30']);
  assert.deepEqual(next('30 * * * *', 'Europe/Berlin', '2026-10-24T23:00', 4), ['2026-10-24T23:30', '2026-10-25T00:30', '2026-10-25T01:30', '2026-10-25T02:30']);
});

test('an interval, and what follows changes', () => {
  const every = (each, unit) => ({ kind: 'every', each, unit, from: at('2026-01-01T00:05') });
  assert.deepEqual(iso(nextFor(every(15, 'minute'), at('2026-01-01T01:05'), 2)), ['2026-01-01T01:20', '2026-01-01T01:35']);
  assert.deepEqual([startWords(every(1, 'day')), startWords(every(3, 'hour'))], ['Every day', 'Every 3 hours']);
  const change = { kind: 'change', table: 'ticket', words: 'A new ticket' };
  assert.deepEqual(nextFor(change, 0, 3), []);
  assert.equal(startWords(change), 'A new ticket');
  assert.equal(startWords({ ...change, quiet: 30_000 }), "A new ticket, once it's been quiet for 30 seconds");
  const cron = (cron) => ({ kind: 'cron', cron, zone: 'UTC' });
  assert.deepEqual(nextFor(cron('nothing'), 0, 1), []);
  assert.match(startWords(cron('nothing')), /It has 1 part/);
  assert.deepEqual(iso(nextFor(cron('@daily'), 0, 1)), ['1970-01-02T00:00']);
  assert.equal(startWords(cron('@daily')), 'At 00:00 every day');
});

test('moments and lengths in words', () => {
  const now = at('2026-12-29T18:00');
  const when = (text, zone = 'UTC') => whenWords(at(text), zone, now);
  assert.equal(when('2026-12-29T18:30'), 'Today at 18:30');
  // there it's the next day already
  assert.equal(when('2026-12-29T23:30', 'Europe/Berlin'), 'Tomorrow at 00:30');
  assert.equal(when('2026-12-28T06:05'), 'Yesterday at 06:05');
  assert.match(when('2027-01-04T06:00'), /^Mon,? 4 January at 06:00$/);
  assert.match(when('2028-02-29T06:00'), /29 February 2028 at 06:00$/);
  assert.deepEqual([span(500), span(1000), span(90_000), span(7_200_000), span(86_400_000)], ['1 second', '1 second', '2 minutes', '2 hours', '1 day']);
  // never 60 minutes, or 24 hours
  assert.deepEqual([span(59.7 * 60_000), span(23.8 * 3_600_000)], ['1 hour', '1 day']);
  assert.deepEqual([fromNow(now, now), fromNow(now + 60_000, now), fromNow(now - 60_000, now)], ['Now', 'In 1 minute', '1 minute ago']);
  assert.deepEqual([took(210), took(3400), took(42_000), took(190_000)], ['210 ms', '3.4 s', '42 s', '3 min 10 s']);
  const run = (state, ...tries) => tookOf({ state, tries });
  assert.equal(run('done', { at: 0, ms: 5 }, { at: 100, ms: 7 }), 107);
  assert.equal(run('again', { at: 0, ms: 5 }), undefined);
  assert.equal(run('running', { at: 0 }), undefined);
  assert.equal(run('skipped'), undefined);
});

test('a field for a date and a time', () => {
  const zone = 'Europe/Berlin';
  assert.equal(fieldAt(at('2026-12-29T18:05'), zone), '2026-12-29T19:05');
  assert.equal(momentOf('2026-12-29T19:05', zone), at('2026-12-29T18:05'));
  assert.equal(momentOf('2026-03-29T02:30', zone), at('2026-03-29T01:30'));
  assert.equal(momentOf('', zone), undefined);
  assert.equal(clockAt(at('2026-12-29T18:05:09'), zone).second, 9);
});
