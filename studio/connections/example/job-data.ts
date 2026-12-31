import type { Changed, Job, JobRun, Line, Planned, Try, Work } from '@lotaki/studio/plugins/jobs/share';
import { ACME, NOW } from './rows';

/** What time it always is on the example's server. Its functions go by the same one. */
export const CLOCK = Date.parse('2026-12-29T18:00:00Z');
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const BERLIN = 'Europe/Berlin';

/** What your code has that can be started at a time you pick. */
export const WORKS: Work[] = [
  { name: 'find_late_invoices', about: 'Marks an open invoice as overdue after 30 days.', outside: false },
  { name: 'send_weekly_numbers', about: 'Mails the numbers of the week to the team.', outside: true },
  { name: 'forget_old_drafts', about: 'Empties the draft of a ticket that was solved a month ago.', outside: false },
  { name: 'send_reminder', about: 'Mails a customer about an invoice.', outside: true, takes: 'invoice' },
];

export const FIRST_JOBS: Job[] = [
  {
    id: 'send_receipt',
    about: 'Mails a receipt for a new invoice.',
    calls: 'send_receipt',
    outside: true,
    starts: { kind: 'change', table: 'invoice', words: 'A new invoice' },
    from: 'code',
    per: 'tenant',
    paused: false,
    fails: 'stop',
    writes: [],
    actsAs: 'job/send_receipt',
    place: { at: NOW, behind: 0 },
  },
  {
    id: 'embed_tickets',
    about: 'Keeps the embeddings of your tickets up to date.',
    calls: 'embed',
    outside: true,
    starts: { kind: 'change', table: 'ticket', words: 'A change to the text of a ticket', quiet: 30_000 },
    from: 'plugin',
    per: 'tenant',
    paused: false,
    fails: 'aside',
    writes: ['ticket.embedding'],
    actsAs: 'plugin/embed',
    place: { at: NOW - 6, behind: 4 },
  },
  {
    id: 'sync_crm',
    about: 'Sends a customer to the CRM.',
    calls: 'sync_customer',
    outside: true,
    starts: { kind: 'change', table: 'customer', words: 'A change to a customer' },
    from: 'code',
    per: 'tenant',
    paused: false,
    fails: 'stop',
    writes: [],
    actsAs: 'job/sync_crm',
    place: { at: NOW - 42, behind: 3 },
    stuck: 'j-418',
  },
  {
    id: 'chase_invoices',
    about: 'Looks for invoices nobody paid in time.',
    calls: 'find_late_invoices',
    outside: false,
    starts: { kind: 'cron', cron: '0 9 * * 1-5', zone: BERLIN },
    from: 'code',
    per: 'tenant',
    paused: false,
    fails: 'stop',
    writes: ['invoice.status'],
    actsAs: 'job/chase_invoices',
  },
  {
    id: 'weekly_numbers',
    about: 'Mails the team how the week went.',
    calls: 'send_weekly_numbers',
    outside: true,
    starts: { kind: 'cron', cron: '30 7 * * 1', zone: BERLIN },
    from: 'code',
    per: 'tenant',
    paused: false,
    fails: 'stop',
    writes: [],
    actsAs: 'job/weekly_numbers',
  },
  {
    id: 'rank_customers',
    about: 'Works out which customers matter most to the others.',
    calls: 'page_rank',
    outside: false,
    starts: { kind: 'cron', cron: '0 2 * * *', zone: 'UTC' },
    from: 'plugin',
    per: 'tenant',
    paused: false,
    fails: 'stop',
    writes: ['customer.rank'],
    actsAs: 'plugin/graph',
  },
  {
    id: 'exchange_rates',
    about: 'Gets the exchange rates that every tenant uses.',
    calls: 'get_exchange_rates',
    outside: true,
    starts: { kind: 'every', each: 15, unit: 'minute', from: Date.parse('2026-11-03T08:05:00Z') },
    from: 'code',
    per: 'server',
    paused: false,
    fails: 'stop',
    writes: ['rate.value'],
    actsAs: 'job/exchange_rates',
  },
  {
    id: 'clear_drafts',
    about: 'Empties the draft of a ticket that was solved a month ago.',
    calls: 'forget_old_drafts',
    outside: false,
    starts: { kind: 'cron', cron: '0 3 1 * *', zone: BERLIN },
    from: 'here',
    per: 'tenant',
    paused: true,
    fails: 'stop',
    writes: ['ticket.draft'],
    actsAs: 'job/clear_drafts',
  },
];

export const FIRST_PLANNED: Planned[] = [
  { id: 'p-31', calls: 'send_reminder', input: 'INV-2207', at: Date.parse('2026-12-30T08:00:00Z'), zone: BERLIN, by: 'Jo', made: CLOCK - 5 * HOUR },
  { id: 'p-32', calls: 'find_late_invoices', input: '', at: Date.parse('2027-01-02T11:00:00Z'), zone: BERLIN, by: 'Mika', made: CLOCK - 2 * DAY },
];

/* ---------- runs ---------- */

const nameOf = (table: string, key: string) => {
  const row = ACME.rows(table).find((r) => r.key === key)!;
  const title = ACME.tables.find((t) => t.id === table)!.title!;
  return String(row[title]);
};
const keyOf = (customer: string) => ACME.rows('customer').find((r) => r.name === customer)!.key;
const log = (start: number, ...lines: [after: number, words: string, level?: Line['level']][]): Line[] =>
  lines.map(([after, words, level = 'info']) => ({ at: start + after, level, words }));
/** One that worked the first time. */
const went = (id: string, job: string, at: number, ms: number, more: Partial<JobRun> & Pick<JobRun, 'cause'>): JobRun => ({
  id,
  job,
  at,
  state: 'done',
  tries: [{ at, ms }],
  log: [],
  changed: [],
  ...more,
});
const ofChange = (table: string, key: string, words: string, by: string, lsn: number, run?: string): JobRun['cause'] => ({
  kind: 'change',
  table,
  key,
  words,
  by,
  lsn,
  ...(run && { run }),
});

const [LATE, LATER] = ACME.rows('invoice').filter((r) => r.status === 'Overdue');
const marked = (row: typeof LATE): Changed => ({ table: 'invoice', key: row.key, name: row.key, field: 'status', before: 'Open', after: 'Overdue' });
const NIGHT = { kind: 'schedule', words: 'Every day at 02:00' } as const;
const QUARTER = { kind: 'schedule', words: 'Every 15 minutes' } as const;
const MORNING = { kind: 'schedule', words: 'At 09:00 on weekdays' } as const;
/** When the exchange rates were due, that many turns ago. */
const turn = (n: number) => CLOCK - 10 * MINUTE - n * 15 * MINUTE;
const rates = (id: string, n: number, ms: number) =>
  went(id, 'exchange_rates', turn(n), ms, {
    cause: QUARTER,
    result: '31 rates came in.',
    log: log(turn(n), [12, 'Asking for the rates'], [ms - 40, '31 rates came in']),
  });
const missed = (id: string, n: number): JobRun => ({
  id,
  job: 'exchange_rates',
  at: turn(n),
  state: 'skipped',
  cause: QUARTER,
  tries: [],
  result: "The run before it wasn't finished.",
  log: [],
  changed: [],
});

const FAILED = CLOCK - 3 * HOUR;
/** Each time it waits longer. */
const FIVE: Try[] = [0, 2_000, 12_000, 72_000, 372_000].map((after, i) => ({
  at: FAILED + after,
  ms: 380 + i * 20,
  why: 'The CRM answered 422: unknown plan “Team”.',
}));
const FORGOTTEN = CLOCK - 26 * HOUR;
const BUSY = CLOCK - 20_000;

export const FIRST_RUNS: JobRun[] = [
  {
    id: 'j-431',
    job: 'embed_tickets',
    at: BUSY,
    state: 'again',
    again: CLOCK + 40_000,
    cause: ofChange('ticket', '1042', nameOf('ticket', '1042'), 'Mika', NOW - 5),
    tries: [{ at: BUSY, ms: 10_000, why: "The model didn't answer in 10 seconds." }],
    log: log(BUSY, [4, 'The row was quiet for 30 seconds'], [30, 'Asking the model for an embedding'], [10_000, "The model didn't answer in 10 seconds", 'error']),
    changed: [],
  },
  {
    id: 'j-430',
    job: 'rank_customers',
    at: CLOCK - 4 * MINUTE,
    state: 'running',
    cause: { kind: 'person', by: 'Mika' },
    tries: [{ at: CLOCK - 4 * MINUTE }],
    log: log(CLOCK - 4 * MINUTE, [20, 'Reading a snapshot of 3 tables'], [41_000, 'Pass 1 of 20'], [160_000, 'Pass 7 of 20']),
    changed: [],
  },
  rates('j-429', 0, 640),
  rates('j-428', 1, 710),
  missed('j-427', 2),
  rates('j-426', 3, 17 * MINUTE),
  {
    ...rates('j-425', 4, 690),
    tries: [
      { at: turn(4), ms: 500, why: "The service with the rates didn't answer." },
      { at: turn(4) + 2_500, ms: 690 },
    ],
    log: log(
      turn(4),
      [12, 'Asking for the rates'],
      [500, "The service with the rates didn't answer", 'warn'],
      [2_512, 'Asking for the rates'],
      [3_150, '31 rates came in'],
    ),
  },
  went('j-424', 'send_receipt', CLOCK - 95 * MINUTE, 820, {
    cause: ofChange('invoice', 'INV-2275', 'INV-2275', 'Jo', NOW - 20),
    result: 'The mail server took it.',
    log: log(CLOCK - 95 * MINUTE, [8, 'Writing the receipt for INV-2275'], [790, 'The mail server took it']),
  }),
  {
    id: 'j-418',
    job: 'sync_crm',
    at: FAILED,
    state: 'failed',
    cause: ofChange('customer', keyOf('Contoso'), 'Contoso', 'Mika', NOW - 41),
    tries: FIVE,
    result: FIVE[0].why,
    log: log(
      FAILED,
      [6, 'Sending Contoso to the CRM'],
      ...FIVE.map((t, i): [number, string, Line['level']] => [
        t.at - FAILED + t.ms!,
        i < 4 ? `Try ${i + 1}: the CRM answered 422` : 'Try 5: the CRM answered 422. Stopping here',
        i < 4 ? 'warn' : 'error',
      ]),
    ),
    changed: [],
  },
  went('j-415', 'chase_invoices', Date.parse('2026-12-29T08:00:00Z'), 240, {
    cause: MORNING,
    result: '1 invoice is overdue.',
    log: log(Date.parse('2026-12-29T08:00:00Z'), [3, 'Looking at 13 open invoices'], [210, `${LATE.key} is late`]),
    changed: [marked(LATE)],
  }),
  went('j-411', 'rank_customers', Date.parse('2026-12-29T02:00:00Z'), 11 * MINUTE + 12_000, { cause: NIGHT, result: 'It took 20 passes.' }),
  {
    id: 'j-404',
    job: 'embed_tickets',
    at: FORGOTTEN,
    state: 'aside',
    cause: ofChange('ticket', '1038', nameOf('ticket', '1038'), 'An agent', NOW - 260, 'r-3098'),
    tries: [0, 5_000, 30_000].map((after) => ({ at: FORGOTTEN + after, ms: 90, why: 'The text is too long for the model.' })),
    result: 'The text is too long for the model.',
    log: log(FORGOTTEN, [30, 'Asking the model for an embedding'], [30_090, 'The text is too long for the model', 'error']),
    changed: [],
  },
  went('j-398', 'chase_invoices', Date.parse('2026-12-28T08:00:00Z'), 260, {
    cause: MORNING,
    result: '1 invoice is overdue.',
    log: log(Date.parse('2026-12-28T08:00:00Z'), [3, 'Looking at 14 open invoices'], [230, `${LATER.key} is late`]),
    changed: [marked(LATER)],
  }),
  went('j-397', 'weekly_numbers', Date.parse('2026-12-28T06:30:00Z'), 3_400, {
    cause: { kind: 'schedule', words: 'At 07:30 on Mondays' },
    result: 'The mail server took it.',
    log: log(Date.parse('2026-12-28T06:30:00Z'), [15, 'Counting the week'], [3_360, 'The mail server took it']),
  }),
  went('j-396', 'rank_customers', Date.parse('2026-12-28T02:00:00Z'), 10 * MINUTE + 48_000, { cause: NIGHT, result: 'It took 20 passes.' }),
  went('j-381', 'find_late_invoices', CLOCK - 3 * DAY, 230, {
    alone: true,
    cause: { kind: 'once', words: 'Planned for 26 December', by: 'Jo' },
    result: 'Nothing was late.',
    log: log(CLOCK - 3 * DAY, [3, 'Looking at 14 open invoices'], [200, 'Nothing was late']),
  }),
  {
    ...went('j-377', 'rank_customers', CLOCK - 4 * DAY, 95_000, { cause: { kind: 'person', by: 'Sam' } }),
    state: 'cancelled',
    result: 'Sam stopped it.',
  },
];
/** The changes that wait behind the one where the CRM stopped. They run once it goes on. */
export const WAITS = 'sync_crm';
export const HELD: [id: string, customer: string, by: string][] = [
  [keyOf('Northwind'), 'Northwind', 'Jo'],
  [keyOf('Alpine Foods'), 'Alpine Foods', 'Sam'],
];
