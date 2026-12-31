'use client';

import { Badge, Coloured, Part, plural, Sign } from '@lotaki/studio/ui';
import { Value } from '@lotaki/studio/plugins/tables/pieces';
import type { Db } from '@lotaki/studio/plugins/tables/share';
import { useState } from 'react';
import { useEnter } from './enter';
import { linesOf } from './lines';
import { canKeepEach, chosen, type QueryDifference, type RowDifference, type Side } from './share';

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
  const sidesOf = ({ by, ...d }: RowDifference): [side: Side, name: string, by: string][] => [
    ['theirs', other, by.theirs!],
    ['mine', mine, by.mine],
    ...(canKeepEach(d) ? [['each', 'Both edits', `${by.theirs} and ${by.mine}`] as [Side, string, string]] : []),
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
                {sidesOf(d).map(([side, name, by]) => (
                  <button
                    key={side}
                    className={side}
                    type="button"
                    aria-pressed={picks[d.id] === side}
                    onClick={() => onPick(d, side)}
                  >
                    <span className="clt">
                      <b>{name}</b>
                      <small>by {by}</small>
                      <i>{picks[d.id] === side && <Sign of="yes" />}</i>
                    </span>
                    {d.cells
                      .filter((c) => !c.lost)
                      .map((c) => {
                        const value = chosen(c, side);
                        return (
                          <span key={c.field.id} className={value === c.before ? 'clv same' : 'clv'}>
                            <small>{c.field.name}</small>
                            <Value db={db} table={d.table} column={c.field} value={value} />
                          </span>
                        );
                      })}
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
              {d.clash && <Badge words={`${other} changed it too`} />}
            </button>
            <dl>
              {d.cells.filter((c) => c.mine !== c.before).map(({ field, before, mine, both, lost }, i) => (
                // two can have the same name, when one of them is gone
                <div key={i}>
                  <dt>{field.name}</dt>
                  <dd>
                    <s>
                      <span className="sr">{other} has </span>
                      <Value db={db} table={table} column={field} value={before} />
                    </s>
                    <Sign of="next" />
                    <Value db={db} table={table} column={field} value={both ?? mine} />
                    {both !== undefined && both !== mine && <small>with {other}&apos;s change</small>}
                    {lost && <small className="a">not kept, {other} doesn&apos;t have this column any more</small>}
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

/** What a saved query says now, with the lines that came and the ones that went. */
const Lines = ({ query: { before, mine } }: { query: Pick<QueryDifference, 'before' | 'mine'> }) => (
  <ol className="qdf">
    {linesOf(before?.text, mine?.text).map(({ is, text }, i) => (
      <li key={i} className={is}>
        <span className="sr">{{ in: 'Added: ', out: 'Removed: ', same: '' }[is]}</span>
        <code>
          <Coloured text={text} language="dql" />
        </code>
      </li>
    ))}
  </ol>
);

/** One saved query, and what this branch did to it. */
export function QueryChange({ query, branch, other }: { query: QueryDifference; branch: string; other: string }) {
  const { name, before, mine, usedBy, clash } = query;
  const enter = useEnter();
  const both = before && mine;
  return (
    <div className="qch">
      <Part name={name} note={(both ? 'Changed' : mine ? 'New' : 'Deleted') + (clash ? `, and ${other} changed it too` : '')} />
      {both && mine.about !== before.about && (
        <p className="mu">
          <s>{before.about}</s> {mine.about}
        </p>
      )}
      {both && mine.writes !== before.writes && <p className="mu">{mine.writes ? 'It may write now.' : 'It only reads now.'}</p>}
      <Lines query={query} />
      {usedBy.length > 0 && (
        <p className="mu">{usedBy.join(' and ')} can use it, so this counts there too once it&apos;s on main.</p>
      )}
      {mine && (
        <button className="lk" type="button" onClick={() => enter(branch, { page: 'queries', rest: [name] })}>
          Open it in {branch}
        </button>
      )}
    </div>
  );
}

/** Saved queries that both sides changed. */
export const QueryClashes = ({
  clashes,
  mine,
  other,
  picks,
  onPick,
}: {
  clashes: QueryDifference[];
  mine: string;
  other: string;
  picks: Record<string, Side>;
  onPick: (query: QueryDifference, side: Side) => void;
}) => {
  const sides: ['mine' | 'theirs', string][] = [
    ['theirs', other],
    ['mine', mine],
  ];
  return (
    <div className="clh">
      <Part name="Saved queries" note={String(clashes.length)} />
      <ul className="lns">
        {clashes.map((q) => (
          <li key={q.id} role="group" aria-label={`Query ${q.name}`}>
            <p>
              <code>{q.name}</code>
            </p>
            <div>
              {sides.map(([side, name]) => (
                <button key={side} type="button" aria-pressed={picks[q.id] === side} onClick={() => onPick(q, side)}>
                  <span className="clt">
                    <b>{name}</b>
                    <i>{picks[q.id] === side && <Sign of="yes" />}</i>
                  </span>
                  {q[side] ? <Lines query={{ before: q.before, mine: q[side] }} /> : <span className="mu">Deleted</span>}
                </button>
              ))}
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
};
