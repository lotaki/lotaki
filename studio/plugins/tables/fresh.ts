'use client';

import { useEffect, useMemo, useState } from 'react';
import type { Db } from './share';

/** The cells somebody else just wrote to, with their names. They stay marked for a moment. */
export function useFresh(db: Db, table: string) {
  const { log: changes, lsn } = db.now;
  const last = changes.at(-1)?.lsn ?? lsn;
  const [seen, setSeen] = useState(last);
  useEffect(() => {
    // each write has its own moment, so the next one doesn't make this one stay longer
    setTimeout(() => setSeen((now) => Math.max(now, last)), 2200);
  }, [last]);
  return useMemo(() => {
    const cells = new Map<string, string>();
    const add = (cell: string, by: string) =>
      cells.set(cell, cells.has(cell) && cells.get(cell) !== by ? `${cells.get(cell)} + ${by}` : by);
    for (const c of changes) {
      if (c.lsn <= seen || c.who !== 'other') continue;
      if (c.table === table) add(`${c.key} ${c.field ?? 'key'}`, c.by);
      for (const { id, from, field } of db.linksTo(table))
        if (c.row && c.table === from) add(`${c.row[field]} ${id}`, c.by);
    }
    return cells;
  }, [db, table, changes, seen]);
}

/** The last write somebody else made to this table, in words. */
export function lastWrite(db: Db, table: string) {
  const c = db.now.log.findLast((c) => c.table === table && c.who === 'other');
  if (!c) return '';
  const key = db.keyName(table, c.key);
  if (!c.field) return `${c.by} added ${db.tableOf(table).one.toLowerCase()} ${key}`;
  const field = db.fieldOf(table, c.field);
  if (field.kind === 'count') return `${c.by} added 1 to ${field.name} of ${key}`;
  return `${c.by} set ${field.name} of ${key} to ${db.shown(table, field, c.to)}`;
}
