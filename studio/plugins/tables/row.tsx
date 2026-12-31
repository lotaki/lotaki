'use client';

import {
  Answer,
  Go,
  IconButton,
  names,
  num,
  plural,
  Scroll,
  Sign,
  useAct,
  useAsk,
  useService,
} from '@lotaki/studio/ui';
import { RAMP, Relief, type Picture } from '@lotaki/studio/paper';
import { useMemo, useRef, useState, type CSSProperties } from 'react';
import { useDb } from './db';
import type { Story } from './points';
import {
  fieldIcon,
  MERGES,
  rowAfter,
  type Change,
  type Db,
  type Relation,
  type Row,
  whyFixed,
  type Value as Kept,
} from './share';
import { Editor, KeyTags, Value, type Step } from './value';

const sheetColor = (i: number) => RAMP[(i * 2 + 1) % RAMP.length];
/** One sheet for each record in the log about this row, the first at the bottom. */
const pile = (seed: number, history: Change[], until: number, touched: number | null): Picture => ({
  view: { seed, rx: 0.4, ry: 0.42, y: 0.48 },
  sheets: history.map((_, i) => ({
    id: i,
    t: i >= until ? 1.2 : 0.06 + (Math.min(0.62, 0.17 * history.length) * i) / history.length,
    c: sheetColor(i),
    lift: i === touched ? 1 : 0,
    x: i === touched ? 0.1 : 0,
    y: i === touched ? 0.05 : 0,
  })),
});

type Props = {
  table: string;
  /** The key in the address. */
  open: string;
  /** Where this row is in the grid, and how many there are. */
  place: [index: number, of: number];
  onStep: (by: number) => void;
  onClose: () => void;
  /** The day you look back to, or null for now. */
  day: string | null;
  /** Stops looking back. */
  onNow: () => void;
  /** Opens the other table with the rows that link to this one. */
  onLinked: (of: Relation, key: string) => void;
  onEdit: (row: Row, field: string, to: Kept) => void;
};

/** One row: what's in it, how it got that way, and who can read it. */
export function RowView({
  table,
  open: key,
  place: [index, of],
  onStep,
  onClose,
  day,
  onNow,
  onLinked,
  onEdit,
}: Props) {
  const db = useDb();
  const { one, name } = db.tableOf(table);
  const story = useAsk('tables', (s) => s.story(table, key), [table, key]);
  return (
    <section
      className="rv"
      tabIndex={-1}
      aria-label={`${one} ${key}`}
      onKeyDown={(e) => {
        if (e.key === 'Escape') onClose();
      }}
    >
      <div className="rvh">
        <button className="bk" type="button" onClick={onClose}>
          <Sign of="back" />
          {name}
        </button>
        <span className="rvn">
          {one} <code>{db.keyName(table, key)}</code>
        </span>
        {index >= 0 && (
          <>
            <small>
              {index + 1} of {of}
            </small>
            <IconButton
              of="up"
              label="Previous row"
              disabled={index < 1}
              onClick={() => onStep(-1)}
            />
            <IconButton
              of="down"
              label="Next row"
              disabled={index > of - 2}
              onClick={() => onStep(1)}
            />
          </>
        )}
        <IconButton of="close" label={`Close ${key}`} tip="Close" className="cls" onClick={onClose} />
      </div>
      <Answer of={story}>
        {(told) =>
          day && !told.history.some((c) => c.day <= day) ? (
            <div className="rvx">
              <p>
                {one} {db.keyName(table, key)} wasn&apos;t there yet on {db.dayName(day)}.
              </p>
              <button className="btn" type="button" onClick={onNow}>
                Back to now
              </button>
            </div>
          ) : (
            <Body
              key={`${key} ${day}`}
              table={table}
              day={day}
              onLinked={onLinked}
              onEdit={onEdit}
              {...told}
            />
          )
        }
      </Answer>
    </section>
  );
}

function Body({
  table,
  row,
  history,
  readers,
  runs,
  day,
  onLinked,
  onEdit,
}: Story & Pick<Props, 'table' | 'day' | 'onLinked' | 'onEdit'>) {
  const db = useDb();
  const service = useService('tables');
  const act = useAct();
  const records = history.length;
  /** How many of its records count when you look at the past. Null is now, with all of them. */
  const [asOf, setAsOf] = useState(() => (day ? history.filter((c) => c.day <= day).length : null));
  const past = asOf !== null && asOf < records;
  const until = past ? asOf : records;
  const [touched, setTouched] = useState<number | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const box = useRef<HTMLDivElement>(null);

  const seen = past ? rowAfter(row, history, until) : row;
  const last = history[until - 1];
  const seed = 40 + (Number(row.key.replace(/\D/g, '')) || row.key.length * 7) % 50;
  const picture = useMemo(
    () => pile(seed, history, until, touched),
    [seed, history, until, touched],
  );
  const into = db.linksTo(table)
    .map((of) => ({
      of,
      count: db.rowsOf(of.from).filter((r) => String(r[of.field]) === row.key).length,
    }))
    .filter(({ count }) => count);

  /** What had the focus is gone once the row has changed. Where you clicked in the meantime keeps it. */
  const focusOn = (what: string) =>
    requestAnimationFrame(() => {
      if (document.activeElement === document.body)
        box.current?.querySelector<HTMLElement>(what)?.focus();
    });
  const fields = db.fieldsOf(table).slice(1);
  /** You're done with a field, and go on to the next one you can change if you pressed Tab. */
  const leave = (field: string, by: Step) => {
    const all = fields.filter((f) => f.edit).map((f) => f.id);
    const next = by && all[all.indexOf(field) + by];
    setEditing(next || null);
    if (!next) focusOn(`[data-field="${field}"]`);
  };

  return (
    <Scroll className="rvb" ref={box}>
      <div className="rvt">
        <Relief
          picture={picture}
          onPoint={(sheet) => setTouched(sheet as number | null)}
          onPick={(sheet) => setAsOf((sheet as number) + 1)}
        />
        <h2 tabIndex={-1}>
          {db.titleOf(table, seen)}
          <span>
            {' '}
            {records === 1 ? 'It never changed.' : `${records} records made it what it is.`}
          </span>
        </h2>
      </div>

      <div className={names('rvf sub lks', past && 'past')}>
        <div className="rvs">
          <h3>{past ? `As it was at LSN ${num(last.lsn)}` : 'Now'}</h3>
          {past && (
            <button className="lk" type="button" onClick={() => setAsOf(null)}>
              Back to now
            </button>
          )}
        </div>
        <dl>
          {fields.map((field) => {
            const value = seen[field.id];
            const label = `${field.name} of ${row.key}`;
            const why = past ? undefined : whyFixed(db, table, field);
            const because = why && <span className="sr">. {why}</span>;
            return (
              <div key={field.id} className={past && last.field === field.id ? 'hot' : undefined}>
                <dt>
                  <Sign of={fieldIcon(field)} />
                  {field.name}
                  <KeyTags table={table} column={field} />
                </dt>
                <dd>
                  {editing === field.id ? (
                    <Editor
                      column={field}
                      value={value}
                      label={label}
                      long
                      steps
                      onCancel={(then) => leave(field.id, then)}
                      onSave={(to, then) => {
                        leave(field.id, then);
                        onEdit(row, field.id, to);
                      }}
                    />
                  ) : field.to && value ? (
                    <span className="ch2" data-tip={why}>
                      <Go className="lk" page="tables" rest={[field.to, String(value)]}>
                        {db.shown(table, field, value)}
                      </Go>
                      {because}
                      {field.edit && !past && (
                        <IconButton
                          of="change"
                          label={`Change ${label}`}
                          tip="Pick another one"
                          data-field={field.id}
                          onClick={() => setEditing(field.id)}
                        />
                      )}
                    </span>
                  ) : field.edit && !past ? (
                    <button
                      type="button"
                      className="ch1"
                      data-field={field.id}
                      onClick={() => setEditing(field.id)}
                    >
                      <Value table={table} column={field} value={value} />
                      <Sign of="change" />
                      <span className="sr">, change {label}</span>
                    </button>
                  ) : (
                    <span data-tip={why}>
                      <Value table={table} column={field} value={value} />
                      {because}
                    </span>
                  )}
                  {field.outside && value && (
                    <small>From outside, so agents are careful with it</small>
                  )}
                  {field.merge && !past && <small>{MERGES[field.merge]}</small>}
                  {field.sealed && <small>Personal. Your rules decide who sees it</small>}
                </dd>
              </div>
            );
          })}
        </dl>
      </div>

      {into.length > 0 && !past && (
        <div className="rvl sub">
          <h3>What links to it</h3>
          <ul className="rda lks">
            {into.map(({ of, count }) => (
              <li key={of.id}>
                <button className="lk" type="button" onClick={() => onLinked(of, row.key)}>
                  {db.tableOf(of.from).name}
                </button>
                <span>{plural(count, 'row')}</span>
              </li>
            ))}
          </ul>
        </div>
      )}

      <div className="rvl sub">
        <h3>How it got there</h3>
        <ol>
          {history
            .map((change, i) => ({ change, i }))
            .toReversed()
            .map(({ change, i }) => (
              <li
                key={change.lsn}
                className={names(i >= until && 'off', i === touched && 'lit')}
                style={{ '--c': sheetColor(i) } as CSSProperties}
                onPointerEnter={() => setTouched(i)}
                onPointerLeave={() => setTouched(null)}
              >
                <button
                  type="button"
                  aria-pressed={past && i === until - 1}
                  onClick={() => setAsOf(i + 1)}
                  onFocus={() => setTouched(i)}
                  onBlur={() => setTouched(null)}
                >
                  <span>{sentence(db, table, change)}</span>
                  <small>
                    {change.who === 'you' ? 'You' : change.by}
                    {change.note && `, ${change.note}`}
                    {change.run && ` in ${change.run}`}. {db.dayName(change.day)}, LSN {num(change.lsn)}
                  </small>
                </button>
                {i === records - 1 && change.who === 'you' && !past && !db.tableOf(table).locked && (
                  <IconButton
                    of="undo"
                    label="Undo"
                    onClick={async () => {
                      await act(() => service.undo(table, row.key), 'Took back what you changed.');
                      focusOn('.rvl ol button');
                    }}
                  />
                )}
              </li>
            ))}
        </ol>
      </div>

      <div className="rvl sub">
        <h3>Who can read it</h3>
        <ul className="rda lks">
          {readers.map(({ name, not }) => (
            <li key={name}>
              <Go className="lk" page="agents" rest={[name, 'knowledge']}>
                {name}
              </Go>
              <span>{not.length ? `Everything but ${not.join(' and ')}` : 'All of it'}</span>
            </li>
          ))}
          {runs.map((r) => (
            <li key={r.id}>
              <Go className="lk" page="runs" rest={[r.id]}>
                {r.id}
              </Go>
              <span>{r.agent} read it in this run</span>
            </li>
          ))}
          {!readers.length && <li className="mu">No agent in use can read this table.</li>}
        </ul>
      </div>
    </Scroll>
  );
}

const sentence = (db: Db, table: string, { field, from, to }: Change) => {
  if (!field) return `${db.tableOf(table).one} was added`;
  const f = db.fieldOf(table, field);
  const words = (v: Kept) => db.shown(table, f, v) || 'empty';
  // a long text would push everything else away
  if (f.kind === 'text') return to ? (from ? `${f.name} changed` : `${f.name} filled in`) : `${f.name} cleared`;
  if (f.kind === 'count') return `${f.name} went up by ${Number(to) - Number(from)}`;
  return `${f.name} went from ${words(from)} to ${words(to)}`;
};
