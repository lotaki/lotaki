'use client';

import {
  Foot,
  Go,
  IconGo,
  type Meaning,
  num,
  plural,
  Rows,
  Scroll,
  Sign,
  useHasPage,
  useStudio,
} from '@lotaki/studio/ui';
import { Value } from '@lotaki/studio/plugins/tables/pieces';
import { Db, type Column, type Value as Kept } from '@lotaki/studio/plugins/tables/share';
import { useMemo, useState, type CSSProperties } from 'react';
import { nameIn, type Parsed, type QueryAnswer } from './share';

const PAGE = 50;

const useAnswerDb = ({ tables, links, today }: QueryAnswer) =>
  useMemo(() => Db.of({ tables, rows: links, today }), [tables, links, today]);

/** The rows it found. */
export function Result({ table, answer }: { table: string; answer: QueryAnswer }) {
  const db = useAnswerDb(answer);
  const [count, setCount] = useState(PAGE);
  const { rows, hint } = answer;
  if (!rows.length)
    return (
      <p className="emp" role="status">
        0 rows. {hint}
      </p>
    );
  // a long text is for the row itself
  const columns = answer.columns.map((c, i) => ({ ...c, i })).filter((c) => !c.column?.hidden);
  /** The largest of each total, for the bar behind the numbers. */
  const most = answer.columns.map((_, i) => Math.max(...rows.map((r) => Number(r.values[i]))));
  return (
    <>
      <Rows
        label="The rows"
        head={columns.map((c) => c.name)}
        rows={rows.slice(0, count).map(({ key, values }, n) => ({
          key: key ?? String(n),
          cells: columns.map(({ i, column }) => {
            const value = values[i];
            const words = column ? db.shown(table, column, value) : num(Number(value));
            if (key && column!.id === 'key')
              return (
                <Go key={i} className="lk" page="tables" rest={[table, key]}>
                  {words}
                </Go>
              );
            if (!key && typeof value === 'number' && rows.length > 1)
              return (
                <span
                  key={i}
                  className="tot"
                  style={{ '--p': `${(value / most[i]) * 100}%` } as CSSProperties}
                >
                  {words}
                </span>
              );
            return column ? (
              <Value key={i} db={db} table={table} column={column} value={value} />
            ) : (
              words
            );
          }),
        }))}
      />
      {rows.length > count && (
        <button className="lk shw" type="button" onClick={() => setCount(count + PAGE)}>
          Show {num(Math.min(PAGE, rows.length - count))} more of {num(rows.length)}
        </button>
      )}
    </>
  );
}

/** What an update would do. Nothing is written until you say so. */
export function Update({
  table,
  answer,
  may,
  onWrite,
}: {
  table: string;
  answer: QueryAnswer;
  may: boolean;
  onWrite: () => void;
}) {
  const { branch } = useStudio();
  const hasBranches = useHasPage('branches');
  const db = useAnswerDb(answer);
  const { changes } = answer;
  const shown = (column: Column, value: Kept) => (
    <Value db={db} table={table} column={column} value={value} />
  );
  return (
    <div className="qup">
      {changes.length > 0 && (
        <Rows
          label="What would change"
          head={[db.tableOf(table).one, 'Column', 'Now', 'Then']}
          rows={changes.slice(0, PAGE).map(({ key, column, from, to }) => ({
            key: `${key} ${column.id}`,
            cells: [
              <Go key="key" className="lk" page="tables" rest={[table, key]}>
                {key}
              </Go>,
              column.name,
              shown(column, from),
              shown(column, to),
            ],
          }))}
        />
      )}
      <Foot
        actions={
          <>
            {!branch && changes.length > 0 && hasBranches && (
              <IconGo of="branches" label="Try it in a branch" className="btn" page="branches" rest={['new']} />
            )}
            <button className="btn go" type="button" disabled={!may || !changes.length} onClick={onWrite}>
              Write {plural(changes.length, 'change')}
            </button>
          </>
        }
      >
        <p className="mu">
          {!changes.length
            ? "There's nothing to change: no row matches, or they all have it already."
            : may
              ? branch
                ? `This writes to ${branch}. main doesn't change until you merge it.`
                : "This writes to the real rows. Try it in a branch first if you're not sure."
              : 'A saved query can only read until you say it may write.'}
          {changes.length > PAGE && ` These are the first ${PAGE} of ${plural(changes.length, 'change')}.`}
        </p>
      </Foot>
    </div>
  );
}

const named = (columns: Column[]) => columns.map(nameIn).join(' and ');

/** What it did to get the rows, in words, and what would make it quicker. */
export function Explained({ query, answer }: { query: Parsed; answer: QueryAnswer }) {
  const { branch } = useStudio();
  const { index, looked, total, wish, again } = answer;
  const steps = [
    index
      ? `Looks up ${index} in its index, so it reads ${num(looked)} of ${num(total)} rows.`
      : `Reads all ${num(total)} rows of ${query.table}.`,
    ...query.steps.map((s, i) => {
      switch (s.kind) {
        case 'where':
          return i === 0 && index
            ? 'Checks the rest of the filter on those.'
            : 'Keeps the rows that pass the filter.';
        case 'match':
          return `Searches ${nameIn(s.field)} and keeps what it finds.`;
        case 'sort':
          return `Puts them in order of ${s.by.map((b) => `${nameIn(b)}${b.desc ? ', the last first' : ''}`).join(' and then ')}.`;
        case 'limit':
          return `Stops after ${num(s.count)}.`;
        case 'groupBy':
          return `Makes one row for each ${named(s.fields)}.`;
        default:
          return `Works out ${s.totals.map((t) => t.name).join(' and ')}.`;
      }
    }),
    ...(query.set ? [`Sets ${named(query.set.map((s) => s.field))} in one transaction.`] : []),
  ];
  const notes: { of: Meaning; words: string; when: unknown }[] = [
    {
      of: 'find',
      words: `An index on ${wish?.column} would help. It would read ${plural(wish?.rows ?? 0, 'row')}.`,
      when: wish,
    },
    {
      of: 'live',
      words: again
        ? 'Live, it runs again when something it read changes, because it searches.'
        : "Live, it's updated straight from each change.",
      when: !query.set,
    },
    {
      of: 'branches',
      words: `Reads what ${branch} has of its own first, and the rest from where it started.`,
      when: branch,
    },
    { of: 'sealed', words: 'Your rules are part of it, so you only get rows you may read.', when: true },
  ];
  return (
    <Scroll className="qex">
      <ol>
        {steps.map((s, i) => (
          <li key={i}>{s}</li>
        ))}
      </ol>
      <ul>
        {notes
          .filter((n) => n.when)
          .map(({ of, words }) => (
            <li key={of}>
              <Sign of={of} />
              {words}
            </li>
          ))}
      </ul>
    </Scroll>
  );
}
