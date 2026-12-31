import type { Meaning } from '@lotaki/studio/ui';
import type { Column, Db, Merge, TableKind } from './model';

/* What the kinds of tables and columns are called, for every screen that shows one. */

const KIND_SIGNS = ['choice', 'money', 'date', 'link', 'set', 'count', 'rows'] as const;
/** The icon of a column. A kind that a plugin brings along looks like text. */
export const fieldIcon = ({ id, kind, sealed }: Column): Meaning =>
  sealed ? 'sealed' : id === 'key' ? 'rowKey' : (KIND_SIGNS.find((k) => k === kind) ?? 'text');

export const KINDS: Record<TableKind, { of: Meaning; tag: string; name: string; about: string }> = {
  rows: {
    of: 'tables',
    tag: 'Rows',
    name: 'An ordinary table',
    about: 'Your save is refused if somebody changed the row since you loaded it, and you see what they changed.',
  },
  merge: {
    of: 'merge',
    tag: 'CRDT',
    name: 'A merging table',
    about: 'Two edits of a merging column never clash. Lotaki keeps both and works out one result. The other columns keep the usual check.',
  },
  events: {
    of: 'events',
    tag: 'Events',
    name: 'A time series',
    about: 'New rows are stored as rows first, and later packed by column in blocks of time.',
  },
  edge: {
    of: 'edge',
    tag: 'Edges',
    name: 'An edge table',
    about: 'Every row links two others and has columns of its own. You can follow it from both sides.',
  },
  shared: {
    of: 'shared',
    tag: 'Shared',
    name: 'A shared table',
    about: "It's stored once, and every tenant reads the same rows.",
  },
};
export const MERGES: Record<Merge, string> = {
  value: 'The newest edit wins',
  count: 'Everything added and taken off counts',
  set: 'Both changes count',
  text: 'Merges letter by letter',
};

/** Why you can't change a column, where you'd expect to. What's sealed says so itself. */
export function whyFixed(db: Db, table: string, { id, kind, sealed, edit }: Column) {
  const { kind: made, keys, locked } = db.tableOf(table);
  if (edit || sealed || locked) return undefined;
  if (made === 'events') return 'A row of a time series stays the way it was written';
  if (made === 'shared') return "Every tenant reads the same row, so you can't change it from one of them";
  if (keys?.includes(id)) return "It's part of the key, and a key stays the same";
  if (kind === 'count') return 'A counter only goes up and down, so nobody types it in';
  return 'It fills itself in';
}

/** The keys a column is part of, each with what it means. */
export function keysOf(db: Db, table: string, { id, to }: Column): [tag: string, about: string][] {
  const { keys, name } = db.tableOf(table);
  const tags: [string, string][] = [];
  if (id === 'key') tags.push(['PK', keys ? `Primary key, made of ${keys.join(' and ')}` : 'Primary key']);
  const place = keys?.indexOf(id) ?? -1;
  if (place >= 0) tags.push([`PK ${place + 1}`, `Part ${place + 1} of the primary key`]);
  if (to) tags.push(['FK', `Links to ${db.tableOf(to).name}. Many ${name.toLowerCase()}, one ${db.tableOf(to).one.toLowerCase()}`]);
  return tags;
}
