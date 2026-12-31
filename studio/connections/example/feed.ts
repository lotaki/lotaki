import { Db, type Row, type Value } from '@lotaki/studio/plugins/tables/share';
import { change, insert, type Written } from './log';
import { isSpecial, mix, newTicket, TODAY } from './rows';
import type { Place } from './world';

/*
 * Made-up writes from the other people and services in the example, so you can see a table change while
 * you look at it. The same number always makes the same write.
 */

const PEOPLE = ['Jo', 'Mika', 'Sam'];
/** Where a row goes from here. A row that isn't in this list is done. */
const NEXT: Record<string, string> = {
  'ticket New': 'Open',
  'ticket Open': 'In progress',
  'ticket In progress': 'Waiting',
  'ticket Waiting': 'Solved',
  'invoice Open': 'Paid',
  'customer Free': 'Team',
  'customer Team': 'Business',
  'attachment Waiting': 'Clean',
  'export Running': 'Ready',
  'payment Pending': 'Arrived',
  'refund Waiting': 'Sent',
  'renewal Asked': 'Renewed',
  'seat Invited': 'In use',
  'webhook Off': 'On',
};
const LANGUAGES = ['en', 'de', 'pt', 'nl'];
/** Rows of these are only ever added, or they're added as often as they change. */
const GROWS = `ticket invoice note payment reply rating export attachment reminder refund survey`.split(' ');

/** The next row of a table. It looks like one that's there, with today's date. */
function newRow({ fieldsOf }: Db, table: string, rows: Row[], n: number): Row {
  const like = rows[mix(n) % rows.length];
  if (table === 'seat') {
    // a seat is a contact in a workspace, and each pair is there once
    const taken = new Set(rows.map((r) => r.key));
    const workspace = (n % 61) + 1;
    let contact = ((n * 5) % 126) + 1;
    while (taken.has(`${workspace}-${contact}`)) contact = (contact % 126) + 1;
    return {
      ...like,
      key: `${workspace}-${contact}`,
      workspace: String(workspace),
      contact: String(contact),
      state: 'Invited',
      since: TODAY,
    };
  }
  const number = 1 + Math.max(...rows.map((r) => Number(r.key.replace(/\D/g, ''))));
  const dates = fieldsOf(table).filter((f) => f.kind === 'date').map((f) => [f.id, TODAY]);
  const starts = Object.keys(NEXT).find((from) => from.startsWith(`${table} `));
  const choice = fieldsOf(table).find((f) => f.choices);
  return {
    ...like,
    ...(table === 'ticket' && newTicket(n)),
    ...Object.fromEntries(dates),
    ...(starts && choice && { [choice.id]: starts.slice(table.length + 1) }),
    key: table === 'invoice' ? `INV-${number}` : String(number),
  };
}

const edit = (table: string, row: Row, field: string, to: Value, by: string) =>
  change({ table, row, field, to, by });

/** Two people at once, which a merging table keeps both of. */
function merging(db: Db, table: string, rows: Row[], n: number): Written[] {
  if (table === 'setting') {
    const own = rows.filter((r) => r.name === 'language');
    const row = own[mix(n) % own.length];
    const to = LANGUAGES[(LANGUAGES.indexOf(String(row.value)) + 1) % LANGUAGES.length];
    return [edit(table, row, 'value', to, PEOPLE[n % 3])];
  }
  const row = rows[mix(n) % Math.min(rows.length, 12)];
  const counter = db.fieldsOf(table).find((f) => f.kind === 'count');
  // that column can be dropped
  if (!counter) return [];
  const { id } = counter;
  const once = { ...row, [id]: Number(row[id]) + 1 } as Row;
  return [
    edit(table, row, id, once[id], PEOPLE[n % 3]),
    edit(table, once, id, Number(once[id]) + 1, 'web-app'),
  ];
}

/** What gets written to a table next, which can be nothing. */
function writeTo(db: Db, rows: Row[], table: string, n: number): Written[] {
  const { kind } = db.tableOf(table);
  if (kind === 'merge') return merging(db, table, rows, n);
  const by = table === 'invoice' || table === 'payment' ? 'billing' : 'web-app';
  if (kind === 'events' || (GROWS.includes(table) && n % 3 === 0))
    return [insert(table, newRow(db, table, rows, n), table === 'note' ? PEOPLE[n % 3] : by)];
  const choice = db.fieldsOf(table).find((f) => f.choices);
  const next = (r: Row) => NEXT[`${table} ${r[choice!.id]}`];
  // near the top, where you can see it
  const ready = choice
    ? rows.slice(0, 14).filter((r) => next(r) && !isSpecial(table, r.key))
    : [];
  if (!ready.length) return [];
  const row = ready[mix(n) % ready.length];
  return [edit(table, row, choice!.id, next(row), by === 'billing' ? by : PEOPLE[n % 3])];
}

/**
 * The next writes for somebody looking at `table`. Now and then it's a row in another table that links
 * here, so you see that number go up.
 */
export function nextWrites(place: Place, table: string, n: number): Written[] {
  const db = new Db({ tables: place.tables(), rows: {}, lsn: 0, today: TODAY, log: [], differs: {} });
  const links = db.linksTo(table).filter(({ from }) => GROWS.includes(from) || from === 'seat');
  const own = links.length && n % 4 === 3 ? [] : writeTo(db, place.rows(table), table, n);
  if (own.length || !links.length) return own;
  const { from, field } = links[n % links.length];
  const row = newRow(db, from, place.rows(from), n);
  if (from === 'seat') return [insert(from, row, 'web-app')];
  const seen = place.rows(table).slice(0, 9);
  const to = seen[mix(n) % seen.length].key;
  return [insert(from, { ...row, [field]: to }, from === 'invoice' ? 'billing' : 'web-app')];
}

/** Writes while somebody looks at a table of a tenant, and not while the window is hidden. */
export function feed(place: Place, table: string, changed: () => void) {
  // a branch keeps what it started with, and the others write to main
  if (place.name || !place.rows(table).length) return () => {};
  let n = 0;
  const every = place.table(table).kind === 'events' ? 1100 : 2000;
  const timer = setInterval(() => {
    if (globalThis.document?.hidden) return;
    const made = nextWrites(place, table, n++);
    if (!made.length) return;
    place.write(made);
    changed();
  }, every);
  return () => clearInterval(timer);
}
