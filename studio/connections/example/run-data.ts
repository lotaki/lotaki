import type { Value } from '@lotaki/studio/plugins/tables/share';
import type { Approval } from '@lotaki/studio/plugins/approvals/share';
import type { End } from '@lotaki/studio/plugins/runs/share';

/* What the agents in the example did, and what they wait for. An agent is a number, so its name can change. */

export type Waiting = Omit<Approval, 'by'> & {
  by: number;
  /** What the agent did last, once you've approved or sent it back. */
  lately?: [approved: string, returned: string];
  /** Cells that change when you approve: table, row, field, value. */
  cells?: [table: string, key: string, field: string, to: Value][];
  /** A fact that's kept when you approve, and the one it replaces. */
  learns?: { what: string; from: string; sure: number; instead: string };
};
export const FIRST_APPROVALS: Waiting[] = [
  {
    id: 'refunds',
    by: 1,
    run: 'r-3106',
    forWhom: 'for Jo',
    what: 'Refund three double payments',
    note: 'Private copy, december-refunds',
    head: ['Invoice', 'Live', 'Proposed'],
    rows: [
      ['INV-2207', 'Paid twice', 'Refund $1,240.00'],
      ['INV-2231', 'Paid twice', 'Refund $86.00'],
      ['INV-2240', 'Paid twice', 'Refund $410.00'],
    ],
    lately: ['Refunded 3 double payments', 'You sent its 3 refunds back'],
    cells: ['INV-2207', 'INV-2231', 'INV-2240'].map((id) => ['invoice', id, 'status', 'Refunding']),
  },
  {
    id: 'reply',
    by: 0,
    run: 'r-3107',
    forWhom: 'for Mika',
    what: 'Send a reply on ticket 1042',
    note: "Leaves Lotaki, so it can't be undone",
    head: ['Field', 'Before', 'After'],
    rows: [
      ['To', '', 'Ana at Northwind'],
      ['Reply', 'Empty', "We'll send $1,240.00 back to your bank"],
      ['Status', 'In progress', 'Waiting'],
    ],
    cells: [['ticket', '1042', 'status', 'Waiting']],
  },
  {
    id: 'memory',
    by: 0,
    forWhom: 'for Mika',
    what: 'Change a memory about Northwind',
    note: 'The old fact is kept, marked as replaced',
    head: ['Fact', 'Before', 'After'],
    rows: [
      ['Their year ends in', 'March', 'June'],
      ['How sure', '71%', '88%'],
    ],
    learns: {
      what: 'Their year ends in June',
      from: 'ticket 1042',
      sure: 88,
      instead: 'Their year ends in March',
    },
  },
];


export type PastRun = {
  id: string;
  agent: number;
  why: string;
  on: string;
  end: End;
  cost: string;
  steps: string[];
  /** The rows it read, as "Ticket 1042". */
  read: string[];
};
export const RUNS: PastRun[] = [
  {
    id: 'r-3107',
    agent: 0,
    why: 'Mika asked',
    on: 'Ticket 1042',
    end: 'waiting',
    cost: '$0.03',
    steps: [
      'Reads ticket 1042',
      'Reads the customer, email sealed',
      'Remembers 2 facts',
      'Calls search_manuals',
      'Writes a reply',
      'Wants to send it',
    ],
    read: ['Ticket 1042', 'Customer 14', 'Manual refunds'],
  },
  {
    id: 'r-3106',
    agent: 1,
    why: 'an invoice changed',
    on: '4 invoices paid twice',
    end: 'waiting',
    cost: '$0.11',
    steps: [
      'Finds 4 invoices',
      'Reads 3 customers',
      'Leaves INV-2271 alone, which was only paid once',
      'Prepares 3 refunds in a copy',
    ],
    read: [
      'Invoice 2207',
      'Invoice 2231',
      'Invoice 2240',
      'Invoice 2271',
      'Customer 14',
      'Customer 31',
      'Customer 9',
    ],
  },
  {
    id: 'r-3104',
    agent: 0,
    why: 'a ticket arrived',
    on: 'Ticket 1039',
    end: 'finished',
    cost: '$0.02',
    steps: ['Reads ticket 1039', 'Sets the topic to billing', 'Saves a draft'],
    read: ['Ticket 1039', 'Manual refunds'],
  },
  {
    id: 'r-3101',
    agent: 2,
    why: 'Jo asked',
    on: '"Who was charged twice?"',
    end: 'finished',
    cost: '$0.00',
    steps: ['Runs paid_twice', 'Answers with 4 sources'],
    read: ['Invoice 2207', 'Invoice 2231', 'Invoice 2240', 'Invoice 2271'],
  },
  {
    id: 'r-3098',
    agent: 0,
    why: 'a ticket arrived',
    on: 'Ticket 1038',
    end: 'unsure',
    cost: '$0.02',
    steps: ['Reads ticket 1038', 'Saves a draft', 'Sends the reply, and the process died here'],
    read: ['Ticket 1038'],
  },
  {
    id: 'r-3095',
    agent: 0,
    why: 'a ticket arrived',
    on: 'Ticket 1052',
    end: 'limit',
    cost: '$0.50',
    steps: ['Reads ticket 1052', 'Tries to refund every open invoice, refused', 'Stops at $0.50'],
    read: ['Ticket 1052'],
  },
];

/** The words a run uses for a row, as the table and the key. */
export function rowOfName(name: string): [table: string, key: string] {
  const [word, key] = name.split(' ');
  const table = word.toLowerCase();
  return [table, table === 'invoice' ? `INV-${key}` : key];
}
