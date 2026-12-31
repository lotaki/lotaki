import type { Mine, Version } from '@lotaki/studio/plugins/functions/share';

/** One the example keeps. */
export type Own = Mine & { versions: Version[] };

/** What your code brings along. It's the same for every tenant. */
export const FROM_CODE: Mine[] = [
  {
    name: 'days_waiting',
    text: `-- Whole days a ticket has waited. A solved one stops counting.
fn days_waiting(arrived: datetime, solved: datetime) -> int:
  diff(arrived, solved ?? now(), "days")`,
    tests: [
      { call: 'days_waiting("2026-12-21T09:00:00Z", null)', gives: '8' },
      { call: 'days_waiting("2026-12-21T09:00:00Z", "2026-12-22T17:00:00Z")', gives: '1' },
      { call: 'days_waiting("2026-12-21T09:00:00Z", "2026-12-21T11:30:00Z")', gives: '0' },
    ],
  },
  {
    name: 'is_overdue',
    text: `-- True when a ticket has waited longer than it may.
fn is_overdue(arrived: datetime, solved: datetime, most: int = 3) -> bool:
  days_waiting(arrived, solved) > most`,
    tests: [
      { call: 'is_overdue("2026-12-21", null)', gives: 'true' },
      { call: 'is_overdue("2026-12-21", null, 14)', gives: 'false' },
    ],
  },
];

const CLEAN = `-- One line, no longer than you say.
fn clean_subject(subject: string, keep: int = 60) -> string:
  subject | normalize_space | truncate(keep)`;
const NOTE = `-- What to say about a ticket that waits.
fn waiting_note(arrived: datetime, solved: datetime) -> string:
  let days = days_waiting(arrived, solved)
  if days == 0 then "Arrived today"
  else "Waits {days} {if days == 1 then "day" else "days"}"`;
/** What somebody made in Acme. */
export const FIRST_FUNCTIONS: Own[] = [
  {
    name: 'clean_subject',
    text: CLEAN,
    tests: [
      { call: 'clean_subject("  Charged   twice ")', gives: '"Charged twice"' },
      { call: 'clean_subject("Where is my refund?", 12)', gives: '"Where is ..."' },
    ],
    versions: [
      { text: CLEAN, by: 'Mika', when: 'on 12 December' },
      { text: CLEAN.replace('normalize_space', 'trim'), by: 'Jo', when: 'on 3 November' },
    ],
  },
  {
    name: 'waiting_note',
    text: NOTE,
    tests: [
      { call: 'waiting_note("2026-12-21", null)', gives: '"Waits 8 days"' },
      { call: 'waiting_note("2026-12-28", null)', gives: '"Waits 1 day"' },
    ],
    versions: [{ text: NOTE, by: 'Mika', when: 'on 12 December' }],
  },
];
