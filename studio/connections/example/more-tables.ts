import { inSchema, type Merge, type TableKind } from '@lotaki/studio/plugins/tables/share';

/*
 * The other tables in the example database. There are 30 in all, because that's when finding one starts
 * to matter. Their rows are worked out from the lists here. None of it is real.
 */

type Kind = 'text' | 'choice' | 'money' | 'date' | 'link' | 'set' | 'count';
export type MoreField = {
  id: string;
  name: string;
  kind: Kind;
  width: number;
  /** What a text can be, or the choices with their colours. */
  from?: string[] | Record<string, string>;
  /** The table a link goes to. */
  to?: 'customer' | 'ticket' | 'invoice' | 'contact' | 'workspace';
  merge?: Merge;
  /** The other table's grid starts with how many rows link to it. */
  counted?: boolean;
  /** The value in a row, for the ones that depend on another column. */
  at?: (row: number) => string;
  sealed?: boolean;
  outside?: boolean;
  /** It fills itself in, such as when something happened and who did it. */
  filled?: boolean;
};
export type MoreTable = {
  name: string;
  one: string;
  count: number;
  fields: MoreField[];
  kind?: TableKind;
  /** The columns the key is made of, when there's more than one. */
  keys?: string[];
};

const TEAL = '#86d3c6';
const CLAY = '#f0a08a';
const SAND = '#e9cf98';
const BLUE = '#a9bfe0';
const GREY = '#a3a3a9';

const text = (id: string, name: string, width: number, from: string[]): MoreField => ({
  id,
  name,
  kind: 'text',
  width,
  from,
});
const outside = (field: MoreField): MoreField => ({ ...field, outside: true });
const sealed = (id: string, name: string): MoreField => ({
  id,
  name,
  kind: 'text',
  width: 130,
  sealed: true,
});
const choice = (id: string, name: string, from: Record<string, string>): MoreField => ({
  id,
  name,
  kind: 'choice',
  width: 140,
  from,
});
const money = (id: string, name: string): MoreField => ({ id, name, kind: 'money', width: 130 });
const day = (id: string, name: string): MoreField => ({ id, name, kind: 'date', width: 150 });
/** When it happened. */
const date = (id: string, name: string): MoreField => ({ ...day(id, name), filled: true });
const link = (to: MoreField['to'], name: string): MoreField => ({
  id: to!,
  name,
  kind: 'link',
  width: 180,
  to,
});
const counted = (field: MoreField): MoreField => ({ ...field, counted: true });
const customer = link('customer', 'Customer');
const person = (name: string) =>
  text(inSchema(name), name, 130, ['Jo', 'Mika', 'Sam']);
/** Who did it. */
const by = (name: string): MoreField => ({ ...person(name), filled: true });
const table = (name: string, one: string, count: number, ...fields: MoreField[]): MoreTable => ({
  name,
  one,
  count,
  fields,
});

const ofKind = (kind: TableKind, made: MoreTable, keys?: string[]): MoreTable => ({
  ...made,
  kind,
  keys,
});
const merges = (merge: Merge, field: MoreField): MoreField => ({ ...field, merge });
const set = (id: string, name: string, from: string[]): MoreField =>
  merges('set', { id, name, kind: 'set', width: 200, from });
const counter = (id: string, name: string): MoreField =>
  merges('count', { id, name, kind: 'count', width: 190 });

const SETTINGS = { language: 'en', time_zone: 'Europe/Lisbon', week_starts_on: 'monday', invoice_day: '1', currency: 'EUR' };
const SETTING_NAMES = Object.keys(SETTINGS);

const DISCOUNTS = ['Paid by the year', 'Charity', 'School', 'Second location', 'Student', 'Brought a friend', 'First month', 'Ten seats or more'];

export const MORE = {
  address: table(
    'Addresses',
    'Address',
    45,
    customer,
    sealed('street', 'Street'),
    text('city', 'City', 160, ['Lisbon', 'Utrecht', 'Aarhus', 'Leeds', 'Graz', 'Ghent']),
    choice('used_for', 'Used for', { Billing: SAND, Shipping: BLUE }),
    date('added', 'Added'),
  ),
  attachment: table(
    'Attachments',
    'Attachment',
    97,
    outside(
      text('file', 'File', 260, ['december.csv', 'screenshot.png', 'bank-statement.pdf', 'error.txt']),
    ),
    link('ticket', 'Ticket'),
    choice('scan', 'Scan', { Clean: TEAL, Waiting: BLUE, Blocked: CLAY }),
    date('added', 'Added'),
  ),
  consent: table(
    'Consents',
    'Consent',
    84,
    customer,
    choice('what', 'What', { Newsletter: BLUE, 'Phone calls': SAND, Research: TEAL }),
    choice('answer', 'Answer', { Yes: TEAL, No: CLAY }),
    date('given', 'Given'),
  ),
  contact: table(
    'Contacts',
    'Contact',
    126,
    text('name', 'Name', 200, ['Ana', 'Bo', 'Chidi', 'Dana', 'Emre', 'Farah', 'Gus', 'Hana']),
    customer,
    choice('role', 'Role', { Owner: SAND, Billing: BLUE, Member: GREY }),
    sealed('email', 'Email'),
    date('added', 'Added'),
  ),
  contract: table(
    'Contracts',
    'Contract',
    19,
    customer,
    choice('length', 'Length', { 'One year': BLUE, 'Two years': TEAL }),
    money('worth', 'Worth'),
    day('signed', 'Signed'),
  ),
  credit: table(
    'Credits',
    'Credit',
    14,
    customer,
    money('amount', 'Amount'),
    text('why', 'Why', 280, ['Paid too much', 'A week without exports', 'Moved to a smaller plan']),
    date('given', 'Given'),
  ),
  discount: table(
    'Discounts',
    'Discount',
    8,
    { ...text('name', 'Name', 240, []), at: (i) => DISCOUNTS[i] },
    choice('state', 'State', { 'In use': TEAL, Ended: GREY }),
    day('starts', 'Starts'),
  ),
  escalation: table(
    'Escalations',
    'Escalation',
    11,
    link('ticket', 'Ticket'),
    text('why', 'Why', 280, ['Asked for a manager', 'Waiting for three days', 'It is about money']),
    person('Taken by'),
    date('raised', 'Raised'),
  ),
  export: table(
    'Exports',
    'Export',
    204,
    customer,
    choice('state', 'State', { Ready: TEAL, Running: BLUE, Failed: CLAY }),
    text('covers', 'Covers', 180, ['One month', 'One year', 'Everything']),
    date('asked', 'Asked'),
  ),
  label: table(
    'Labels',
    'Label',
    18,
    text('name', 'Name', 200, ['urgent', 'refund', 'bug', 'question', 'thanks', 'login']),
    by('Made by'),
    date('made', 'Made'),
  ),
  login: ofKind(
    'events',
    table(
      'Logins',
      'Login',
      1240,
      customer,
      choice('result', 'Result', { Worked: TEAL, 'Wrong password': SAND, Blocked: CLAY }),
      sealed('address', 'IP address'),
      date('tried', 'Tried'),
    ),
  ),
  payment: table(
    'Payments',
    'Payment',
    188,
    counted(link('invoice', 'Invoice')),
    money('amount', 'Amount'),
    choice('state', 'State', { Arrived: TEAL, Pending: BLUE, Failed: CLAY }),
    choice('method', 'Method', { Card: SAND, 'Bank transfer': BLUE }),
    date('paid', 'Paid'),
  ),
  plan: ofKind(
    'shared',
    table(
      'Plans',
      'Plan',
      3,
      text('name', 'Name', 200, ['Business', 'Free', 'Team']),
      date('changed', 'Changed'),
    ),
  ),
  rating: table(
    'Ratings',
    'Rating',
    133,
    link('ticket', 'Ticket'),
    choice('score', 'Score', { Good: TEAL, Fine: SAND, Bad: CLAY }),
    outside(text('words', 'Words', 280, ['Quick answer', 'Took a while', 'Solved it', 'Still broken'])),
    date('given', 'Given'),
  ),
  refund: table(
    'Refunds',
    'Refund',
    27,
    link('invoice', 'Invoice'),
    money('amount', 'Amount'),
    choice('state', 'State', { Sent: TEAL, Waiting: BLUE, Refused: CLAY }),
    by('Approved by'),
    date('asked', 'Asked'),
  ),
  reminder: table(
    'Reminders',
    'Reminder',
    52,
    link('invoice', 'Invoice'),
    choice('which', 'Which', { First: BLUE, Second: SAND, Last: CLAY }),
    date('sent', 'Sent'),
  ),
  renewal: table(
    'Renewals',
    'Renewal',
    16,
    customer,
    choice('state', 'State', { Renewed: TEAL, Asked: BLUE, Left: GREY }),
    person('Looked after by'),
    day('due', 'Due'),
  ),
  reply: table(
    'Replies',
    'Reply',
    412,
    counted(link('ticket', 'Ticket')),
    text('text', 'Text', 320, [
      'Here is how to change the card.',
      'Your export is ready again.',
      'We sent the invoice to Ana.',
      'Could you send us a screenshot?',
    ]),
    by('Sent by'),
    date('sent', 'Sent'),
  ),
  saved_answer: ofKind(
    'merge',
    table(
      'Saved answers',
      'Saved answer',
      24,
      merges('value', text('title', 'Title', 260, ['Change a card', 'Export one month', 'Add a colleague', 'New password'])),
      set('tags', 'Tags', ['billing', 'refunds', 'exports', 'login']),
      counter('used', 'Used'),
      by('Written by'),
      date('changed', 'Changed'),
    ),
  ),
  seat: ofKind(
    'edge',
    table(
      'Seats',
      'Seat',
      310,
      { ...counted(link('workspace', 'Workspace')), at: (i) => String(((i * 7 + Math.floor(i / 126) * 5) % 61) + 1) },
      { ...counted(link('contact', 'Contact')), at: (i) => String((i % 126) + 1) },
      choice('state', 'State', { 'In use': TEAL, Invited: BLUE, Free: GREY }),
      date('since', 'Since'),
    ),
    ['workspace', 'contact'],
  ),
  setting: ofKind(
    'merge',
    table(
      'Settings',
      'Setting',
      33,
      { ...customer, at: (i) => String(Math.floor(i / 2) + 1) },
      { ...text('name', 'Name', 180, []), at: (i) => SETTING_NAMES[i % 5] },
      merges('value', { ...text('value', 'Value', 180, []), at: (i) => Object.values(SETTINGS)[i % 5] }),
      by('Changed by'),
      date('changed', 'Changed'),
    ),
    ['customer', 'name'],
  ),
  survey: table(
    'Surveys',
    'Survey',
    38,
    customer,
    outside(
      text('answer', 'Answer', 320, ['We need more seats', 'Exports are slow', 'Happy so far', 'Too many emails']),
    ),
    date('answered', 'Answered'),
  ),
  webhook: table(
    'Webhooks',
    'Webhook',
    12,
    customer,
    text('event', 'Event', 200, ['invoice.paid', 'ticket.solved', 'export.ready']),
    choice('state', 'State', { On: TEAL, Off: GREY }),
    date('added', 'Added'),
  ),
  webhook_call: ofKind(
    'events',
    table(
      'Webhook calls',
      'Webhook call',
      2400,
      text('event', 'Event', 200, ['invoice.paid', 'ticket.solved', 'export.ready']),
      choice('result', 'Result', { Arrived: TEAL, 'Tried again': SAND, Failed: CLAY }),
      date('sent', 'Sent'),
    ),
  ),
  workspace: table(
    'Workspaces',
    'Workspace',
    61,
    text('name', 'Name', 220, ['Front desk', 'Back office', 'Webshop', 'Test', 'Second location']),
    customer,
    date('made', 'Made'),
  ),
} satisfies Record<string, MoreTable>;
export type MoreId = keyof typeof MORE;
