/*
 * The ticket desk at the top of the home page. Every change is a record in a log, and `at` says how many
 * of them have happened, so moving it back shows the tickets as they were.
 */

export const STATUSES = [
  { name: 'Open', color: '#f0a08a' },
  { name: 'In progress', color: '#e9cf98' },
  { name: 'Waiting', color: '#a9bfe0' },
  { name: 'Solved', color: '#86d3c6' },
];

export const TICKETS = [
  { id: '1042', subject: 'Charged twice for December', customer: 'Northwind', doubleCharge: true },
  { id: '1041', subject: "Can't add an admin", customer: 'Alpine Foods', doubleCharge: false },
  {
    id: '1039',
    subject: 'Export is missing rows',
    customer: 'Lakeside Clinic',
    doubleCharge: false,
  },
  { id: '1037', subject: 'Two charges on one card', customer: 'Contoso', doubleCharge: true },
  {
    id: '1036',
    subject: 'Invoice went to the wrong inbox',
    customer: 'Northwind',
    doubleCharge: false,
  },
  {
    id: '1035',
    subject: 'Receipt for our yearly payment',
    customer: 'Quiet Library',
    doubleCharge: false,
  },
  {
    id: '1034',
    subject: 'A colleague left, remove them',
    customer: 'Thistle Tea',
    doubleCharge: false,
  },
  {
    id: '1033',
    subject: 'Move us to the Business plan',
    customer: 'Little Fern',
    doubleCharge: false,
  },
  {
    id: '1032',
    subject: 'Change the card on our account',
    customer: 'Paper Crane',
    doubleCharge: false,
  },
];

/** `made` is how many records it took so far. */
export type Row = { status: number; lsn: number; made: number };
/** `minute` counts from midnight. */
export type LogRecord = {
  ticket: number;
  status: number;
  who: string;
  lsn: number;
  minute: number;
};

export const QUERIES: { name: string; text: string; match: (row: Row, i: number) => boolean }[] = [
  { name: 'Tickets', text: 'source ticket | <b>limit</b> 20', match: () => true },
  {
    name: 'open_tickets',
    text: 'source ticket | <b>where</b> status == "open" | <b>limit</b> 20',
    match: (row) => row.status === 0,
  },
  {
    name: 'charged_twice',
    text: 'source ticket | <b>match</b> text for "charged twice" | <b>limit</b> 20',
    match: (_, i) => TICKETS[i].doubleCharge,
  },
];

const KEPT = 40;

export type Desk = {
  /** The tickets before the first record we still have. */
  before: Row[];
  start: { lsn: number; minute: number };
  log: LogRecord[];
  /** Records that have been folded into `before`. A sheet keeps its colour through that. */
  folded: number;
  at: number;
  ticket: number;
  query: number;
  /** It works by itself until someone touches it. */
  touched: boolean;
};

export type DeskAction =
  | { type: 'touch' }
  | { type: 'go'; at: number }
  | { type: 'ticket'; ticket: number }
  | { type: 'query'; query: number }
  | { type: 'record'; at: number }
  | { type: 'write'; ticket: number; status: number; who: string };

/** ticket, status, who, records since the last one, minutes since the last one */
const FIRST: [number, number, string, number, number][] = [
  [3, 1, 'Jo', 2, 3],
  [1, 1, 'Mika', 1, 9],
  [0, 1, 'triage', 3, 4],
  [2, 2, 'Jo', 1, 6],
  [3, 2, 'triage', 2, 2],
  [1, 2, 'Mika', 1, 11],
  [4, 3, 'Jo', 1, 8],
  [0, 2, 'triage', 2, 14],
  [3, 3, 'Jo', 1, 7],
  [2, 1, 'Mika', 1, 12],
  [1, 0, 'Mika', 1, 16],
  [0, 1, 'Jo', 2, 8],
];

export function openDesk(): Desk {
  const start = { lsn: 48201, minute: 16 * 60 };
  let { lsn, minute } = start;
  const log = FIRST.map(([ticket, status, who, records, minutes]) => ({
    ticket,
    status,
    who,
    lsn: (lsn += records),
    minute: (minute += minutes),
  }));
  const before = [
    [0, 1],
    [0, 2],
    [1, 3],
    [0, 1],
    [2, 4],
    [3, 3],
    [2, 2],
    [3, 5],
    [3, 4],
  ].map(([status, made]) => ({ status, made, lsn: start.lsn }));
  return { before, start, log, folded: 0, at: log.length, ticket: 0, query: 0, touched: false };
}

export function rowsAt(desk: Desk, at = desk.at): Row[] {
  const rows = [...desk.before];
  for (const r of desk.log.slice(0, at)) rows[r.ticket] = after(rows[r.ticket], r);
  return rows;
}

const after = (row: Row, { status, lsn }: LogRecord): Row => ({ status, lsn, made: row.made + 1 });

export const clock = (minute: number) =>
  `${Math.floor(minute / 60) % 24}:${String(minute % 60).padStart(2, '0')}`;

export function deskReducer(desk: Desk, action: DeskAction): Desk {
  switch (action.type) {
    case 'touch':
      return desk.touched ? desk : { ...desk, touched: true };
    case 'go':
      return { ...desk, at: Math.min(desk.log.length, Math.max(0, action.at)) };
    case 'ticket':
      return { ...desk, ticket: action.ticket };
    case 'query':
      return { ...desk, query: action.query };
    case 'record':
      return { ...desk, at: action.at, ticket: desk.log[action.at - 1].ticket };
    case 'write': {
      const { ticket, status, who } = action;
      const last = desk.log[desk.log.length - 1];
      const next = {
        ticket,
        status,
        who,
        lsn: last.lsn + 1 + (last.lsn % 3),
        minute: last.minute + 1,
      };
      const log = [...desk.log, next];
      const change = { ...desk, ticket, log };
      if (log.length > KEPT) {
        const oldest = log.shift()!;
        change.before = desk.before.map((r, i) => (i === oldest.ticket ? after(r, oldest) : r));
        change.start = { lsn: oldest.lsn, minute: oldest.minute };
        change.folded = desk.folded + 1;
      }
      return { ...change, at: log.length };
    }
  }
}
