import type { Saved } from '@lotaki/studio/plugins/queries/share';

/** The ones Acme has saved. */
export const FIRST_QUERIES: Saved[] = [
  {
    name: 'open_tickets',
    about: 'What still needs an answer',
    text: 'source ticket\n| where status in ("open", "in_progress")\n| sort arrived desc',
    writes: false,
    params: {},
  },
  {
    name: 'paid_twice',
    about: 'Invoices with a payment too many',
    text: 'source invoice\n| where status == "paid_twice"\n| sort amount desc',
    writes: false,
    params: {},
  },
  {
    name: 'search_manuals',
    about: 'Pages that mention something',
    text: 'source manual\n| match text for $words\n| limit 5',
    writes: false,
    params: { words: 'login' },
  },
  {
    name: 'tickets_by_topic',
    about: 'Where the questions come from',
    text: 'source ticket\n| where topic is not null\n| groupBy topic\n| aggregate count(*) as tickets\n| sort tickets desc',
    writes: false,
    params: {},
  },
  {
    name: 'overdue_since',
    about: 'Money that should have come in',
    text: 'source invoice\n| where status == "overdue" and issued >= $since\n| sort issued',
    writes: false,
    params: { since: '2026-11-15' },
  },
  {
    name: 'close_waiting',
    about: 'Solves tickets nobody wrote back on',
    text: 'update ticket\n| where status == "waiting" and arrived < $before\n| set status = "solved"',
    writes: true,
    params: { before: '2026-12-27' },
  },
];
