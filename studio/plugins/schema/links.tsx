'use client';

import { Go } from '@lotaki/studio/ui';
import type { Db, Table } from '@lotaki/studio/plugins/tables/share';

/** A table in the middle, what links to it on its left, and what it links to on its right. */
export function Links({ db, table: { id, name, one, keys } }: { db: Db; table: Table }) {
  const into = db.linksTo(id);
  const out = db.links.filter((r) => r.from === id);
  if (!into.length && !out.length) return <p className="emp">It isn&apos;t linked to anything.</p>;
  const side = (label: string, tables: [link: string, table: string][]) => (
    <ul aria-label={label}>
      {tables.map(([link, to]) => (
        <li key={link}>
          <Go page="schema" rest={[to]}>
            {db.tableOf(to).name}
          </Go>
        </li>
      ))}
    </ul>
  );
  return (
    <div className="lnk">
      {side(`Tables that link to ${name}`, into.map((r) => [r.id, r.from]))}
      <p>
        <b>{name}</b>
        <small>one row for each {keys ? keys.join(' and ') : one.toLowerCase()}</small>
      </p>
      {side(`Tables ${name} links to`, out.map((r) => [r.id, r.to]))}
    </div>
  );
}
