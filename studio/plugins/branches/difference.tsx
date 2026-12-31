'use client';

import { Part, plural, Sign } from '@lotaki/studio/ui';
import { Value } from '@lotaki/studio/plugins/tables/pieces';
import type { Db } from '@lotaki/studio/plugins/tables/share';
import { useState } from 'react';
import { useEnter } from './enter';
import type { RowDifference, Side } from './share';

const FEW = 8;

const Name = ({ d: { key, name, title } }: { d: RowDifference }) => (
  <span className="dfn">
    <code>{name}</code>
    {title !== key && <span>{title}</span>}
  </span>
);

/** Rows both sides changed. You see both and choose. */
export function Clashes({
  db,
  clashes,
  mine,
  other,
  picks,
  onPick,
}: {
  db: Db;
  clashes: RowDifference[];
  /** The branch, and what it came from. */
  mine: string;
  other: string;
  picks: Record<string, Side>;
  onPick: (d: RowDifference, side: Side) => void;
}) {
  const sides: [Side, string][] = [
    ['theirs', other],
    ['mine', mine],
  ];
  return (
    <div className="clh">
      <Part name="Changed on both sides" note={plural(clashes.length, 'row')} />
      <ul className="lns">
        {clashes.map((d) => {
          const { one } = db.tableOf(d.table);
          return (
            <li key={d.id} role="group" aria-label={`${one} ${d.name}`}>
              <p>
                {one} <Name d={d} />
              </p>
              <div>
                {sides.map(([side, name]) => (
                  <button
                    key={side}
                    type="button"
                    aria-pressed={picks[d.id] === side}
                    onClick={() => onPick(d, side)}
                  >
                    <span className="clt">
                      <b>{name}</b>
                      <small>by {d.by[side]}</small>
                      <i>{picks[d.id] === side && <Sign of="yes" />}</i>
                    </span>
                    {d.cells.map(({ field, before, [side]: value }) => (
                      <span key={field.id} className={value === before ? 'clv same' : 'clv'}>
                        <small>{field.name}</small>
                        <Value db={db} table={d.table} column={field} value={value} />
                      </span>
                    ))}
                  </button>
                ))}
              </div>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

/** The rows of one table that changed, each with what was there and what's there now. */
export function Changed({
  db,
  rows,
  branch,
  other,
}: {
  db: Db;
  rows: RowDifference[];
  branch: string;
  other: string;
}) {
  const [all, setAll] = useState(false);
  const enter = useEnter();
  const { table } = rows[0];
  return (
    <div className="dfr">
      <Part name={db.tableOf(table).name} note={plural(rows.length, 'row')} />
      <ul className="lns">
        {rows.slice(0, all ? undefined : FEW).map((d) => (
          <li key={d.id}>
            <button type="button" onClick={() => enter(branch, { page: 'tables', rest: [table, d.key] })}>
              <Name d={d} />
            </button>
            <dl>
              {d.cells.map(({ field, before, mine, both }) => (
                <div key={field.id}>
                  <dt>{field.name}</dt>
                  <dd>
                    <s>
                      <span className="sr">{other} has </span>
                      <Value db={db} table={table} column={field} value={before} />
                    </s>
                    <Sign of="next" />
                    <Value db={db} table={table} column={field} value={both ?? mine} />
                    {both !== undefined && both !== mine && <small>with {other}&apos;s change</small>}
                  </dd>
                </div>
              ))}
            </dl>
          </li>
        ))}
      </ul>
      {rows.length > FEW && (
        <button className="lk shw" type="button" onClick={() => setAll(!all)}>
          {all ? 'Show fewer' : `Show all ${rows.length}`}
        </button>
      )}
    </div>
  );
}
