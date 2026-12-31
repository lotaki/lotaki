'use client';

import { Go, num, Pop, Shown, Sign, useStudio } from '@lotaki/studio/ui';
import type { CSSProperties } from 'react';
import { useDb } from './db';
import { KINDS, MERGES, type Relation } from './share';

/** What kind of table this is, what its key is and what it links to. */
export function TableFacts({
  table,
  onOpen,
}: {
  table: string;
  onOpen: (table: string) => void;
}) {
  const db = useDb();
  const panels = useStudio().items('tables/panel');
  const { kind, keys, name } = db.tableOf(table);
  const { of, tag, name: what, about } = KINDS[kind];
  const out = db.fieldsOf(table).filter((f) => f.to);
  const into = db.linksTo(table);
  const merges = db.fieldsOf(table).filter((f) => f.merge);
  const link = (to: string, by: string, how: string) => (
    <li key={`${to} ${by}`}>
      <button type="button" onClick={() => onOpen(to)}>
        <span>
          {db.tableOf(to).name}
          <small>{by}</small>
        </span>
        <em>{how}</em>
      </button>
    </li>
  );
  return (
    <Pop
      className="kdp"
      label={`${tag}, about ${name}`}
      tip="What kind of table this is"
      summary={
        <>
          <Sign of={of} />
          <span>{tag}</span>
        </>
      }
    >
      <h3>{what}</h3>
      <p>{about}</p>
      <h3>Key</h3>
      <p className="mono">{keys ? keys.join(', ') : 'id'}</p>
      {merges.length > 0 && (
        <>
          <h3>How edits merge</h3>
          <dl>
            {merges.map((f) => (
              <div key={f.id}>
                <dt>{f.name}</dt>
                <dd>{MERGES[f.merge!]}</dd>
              </div>
            ))}
          </dl>
        </>
      )}
      {out.length > 0 && (
        <>
          <h3>Links to</h3>
          <ul>{out.map((f) => link(f.to!, `by ${f.id}`, 'many to one'))}</ul>
        </>
      )}
      {into.length > 0 && (
        <>
          <h3>Linked from</h3>
          <ul>{into.map((r) => link(r.from, `by ${r.field}`, 'one to many'))}</ul>
        </>
      )}
      {panels.map((panel) => (
        <section key={panel.id} aria-label={panel.title}>
          <h3>{panel.title}</h3>
          <Shown item={panel} props={{ table: db.tableOf(table) }} />
        </section>
      ))}
    </Pop>
  );
}

/** How many of the linked rows unfold under a row, and how high that is. */
const FEW = 5;
export const relatedHeight = (count: number) => 62 + Math.min(count, FEW) * 44;

/** The rows of another table that link to a row, under it. */
export function Related({
  of: { from, field },
  row,
  title,
  onAll,
}: {
  of: Relation;
  row: string;
  /** What the row they link to is called. */
  title: string;
  onAll: () => void;
}) {
  const db = useDb();
  const { name, one } = db.tableOf(from);
  const linked = db.rowsOf(from).filter((r) => String(r[field]) === row);
  const choice = db.fieldsOf(from).find((f) => f.choices);
  const day = db.fieldsOf(from).find((f) => f.kind === 'date');
  return (
    <div className="rel2" role="group" aria-label={`${name} that link to ${title}`}>
      <div className="rlh">
        <span>
          {num(linked.length)} {(linked.length === 1 ? one : name).toLowerCase()} {linked.length === 1 ? 'links' : 'link'} to{' '}
          <b>{title}</b>
        </span>
        <button className="lk" type="button" onClick={onAll}>
          Open in {name}
        </button>
      </div>
      <ul>
        {linked.slice(0, FEW).map((r) => (
          <li key={r.key}>
            <Go page="tables" rest={[from, String(r.key)]}>
              <code>{db.keyName(from, r.key)}</code>
              <span>{db.titleOf(from, r)}</span>
              {choice && r[choice.id] && (
                <span className="cho vl" style={{ '--c': choice.choices![String(r[choice.id])] } as CSSProperties}>
                  {db.shown(from, choice, r[choice.id])}
                </span>
              )}
              {day && <small>{db.shown(from, day, r[day.id])}</small>}
            </Go>
          </li>
        ))}
      </ul>
    </div>
  );
}
