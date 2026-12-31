'use client';

import { useRef, useState } from 'react';
import { Icon } from '../icon';
import { SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { num, Options, plural } from '../ui';

/* ---------- one record, and who reads it ---------- */

const RECORD: [name: string, value: string][] = [
  ['Tenant', 'Acme'],
  ['When', '17:40:12'],
  ['Who', 'triage, acting for Mika'],
  ['Run', 'r-3107'],
  ['Row', 'Ticket 1042'],
  ['Status was', 'Waiting'],
  ['Status is', 'In progress'],
];
const READERS: { name: string; what: string; caption: string }[] = [
  {
    name: 'Live screens',
    what: 'Any query that read ticket 1042 gets the change, and nobody else hears about it.',
    caption: 'Record 48,219, on its way to the screens that need it.',
  },
  {
    name: 'Search',
    what: 'The indexer picks the new text up from here and saves when enough has changed.',
    caption: 'Record 48,219, on its way to the search index.',
  },
  {
    name: 'Background jobs',
    what: 'Your own code can run when a row changes. It keeps its place, so a restart carries on where it left off.',
    caption: 'Record 48,219, on its way to your job.',
  },
  {
    name: 'Undo',
    what: 'Run r-3107 can be reversed, because the old value is right there in the record.',
    caption: 'Record 48,219, on its way to undo.',
  },
  {
    name: 'Backups',
    what: 'The record is streamed to object storage, a few moments after it was written.',
    caption: 'Record 48,219, on its way to object storage.',
  },
  {
    name: 'Copies',
    what: 'Other machines follow the same log and answer reads. These come in version 1.1.',
    caption: 'A copy is built from a snapshot and this log.',
  },
];
const COPIES = 5;

export function LogChapter() {
  const [reader, setReader] = useState(0);
  const picture: Picture = {
    view: { seed: 14, y: 0.53, ry: 0.38 },
    sheets: pile(
      8,
      (i) =>
        i === 7
          ? { c: SUN[1], x: 0.12, y: 0.2, lift: 0.4 }
          : { c: TEAL[i], outline: reader === COPIES },
      0.72,
    ),
    caption: READERS[reader].caption,
  };
  return (
    <Chapter
      id="log"
      picture={picture}
      title={
        <>
          <span>The record holds who, when, and both versions of the row.</span> Six things read it.
        </>
      }
    >
      <div className="two">
        <div className="kvs">
          <h3>Record 48,219</h3>
          <dl>
            {RECORD.map(([name, value], i) => (
              <div key={name}>
                <dt>{name}</dt>
                <dd className={i === RECORD.length - 1 ? 'k' : undefined}>{value}</dd>
              </div>
            ))}
          </dl>
        </div>
        <div className="flu">
          <Options
            label="What reads the log"
            options={READERS.map((r) => ({ name: r.name }))}
            value={reader}
            onPick={setReader}
          />
          <p className="nt" role="status">
            {READERS[reader].what}
          </p>
        </div>
      </div>
      <p className="mu">
        You keep 7 days of it unless you change that. The rows are complete without the log, so
        anything that falls too far behind starts again from the rows and is told so.
      </p>
    </Chapter>
  );
}

/* ---------- a search index that's behind ---------- */

const NEW = [
  'Refund for a second payment',
  'Refund the late fee',
  'Refund in the wrong currency',
  'Refund a duplicate order',
];
const newTicket = (n: number) =>
  NEW[n % NEW.length] + (n < NEW.length ? '' : ` ${Math.floor(n / NEW.length) + 1}`);
const INDEXED = ['Refund not showing yet', 'Partial refund for March'];
const START = 48219;
/** The log position after `n` tickets. Other people write too, so it moves by 1 to 3 at a time. */
const positionAfter = (n: number) => {
  let position = START;
  for (let i = 1; i <= n; i++) position += 1 + (i % 3);
  return position;
};

export function SearchChapter() {
  const [saved, setSaved] = useState(1);
  /** How many of the saved tickets the index already holds. */
  const [indexed, setIndexed] = useState(0);
  const save = useRef<HTMLButtonElement>(null);

  const waiting = saved - indexed;
  const all = [
    ...Array.from({ length: saved }, (_, i) => ({
      name: newTicket(saved - 1 - i),
      recent: i < waiting,
    })),
    ...INDEXED.map((name) => ({ name, recent: false })),
  ];
  const shown = Math.min(4, waiting);
  const picture: Picture = {
    view: { seed: 15, y: 0.53, ry: 0.38 },
    sheets: [
      ...pile(6, (i) => ({ c: TEAL[i] }), 0.5),
      ...Array.from({ length: shown }, (_, i) => {
        const n = saved - 1 - i;
        return {
          id: `new ${n}`,
          t: 0.56 + (shown - 1 - i) * 0.08,
          c: SUN[n % 4],
          x: 0.08,
          y: 0.18,
          lift: 0.3,
        };
      }),
    ],
    caption: waiting
      ? 'The teal sheets are indexed. The rest are checked one by one when you search.'
      : 'The index has everything.',
  };

  return (
    <Chapter
      id="search"
      picture={picture}
      title={
        <>
          <span>Search indexes are slow to build,</span> so they run behind. You won&apos;t notice.
        </>
      }
    >
      <div className="win">
        <ul className="sts three">
          <li>
            <small>Latest write</small>
            {num(positionAfter(saved))}
          </li>
          <li>
            <small>Index saved at</small>
            {num(positionAfter(indexed))}
          </li>
          <li>
            <small>Changed since</small>
            {waiting ? (
              <span className="k">{plural(waiting, 'row')}</span>
            ) : (
              <span className="mu">Nothing</span>
            )}
          </li>
        </ul>
        <ul className="res late">
          {all.slice(0, 4).map(({ name, recent }) => (
            <li key={name}>
              <span>{name}</span>
              <span className={recent ? 'k' : 'mu'}>
                {recent ? 'From recent changes' : 'From the index'}
              </span>
            </li>
          ))}
        </ul>
        <div className="ft">
          <p role="status">&quot;refund&quot; finds {all.length} tickets.</p>
          <span className="row">
            <button ref={save} className="btn" type="button" onClick={() => setSaved(saved + 1)}>
              <Icon name="plus" />
              Save a ticket
            </button>
            <button
              className="btn"
              type="button"
              disabled={!waiting}
              onClick={() => {
                setIndexed(saved);
                // this button is about to be disabled, which would drop the focus
                save.current?.focus({ preventScroll: true });
              }}
            >
              Save the index
            </button>
          </span>
        </div>
      </div>
      <div className="fg win">
        <table>
          <thead>
            <tr>
              <th>Index</th>
              <th>When it&apos;s updated</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td className="pl">Keys, unique values, links, relationships</td>
              <td>In the write itself</td>
            </tr>
            <tr>
              <td className="pl">Full text, vectors, columns for reports</td>
              <td>Behind it, with recent changes merged in when you read</td>
            </tr>
          </tbody>
        </table>
      </div>
    </Chapter>
  );
}

/* ---------- a row through time ---------- */

const VERSIONS = [
  { day: '2 December', by: 'Jo', status: 'Draft' },
  { day: '4 December', by: 'Jo', status: 'Sent' },
  { day: '9 December', by: 'billing', status: 'Paid twice' },
  { day: '11 December', by: 'triage, for Mika', status: 'Refund started' },
  { day: '12 December', by: 'billing', status: 'Paid' },
];
const NOW = VERSIONS.length - 1;
const VERSION_COLORS = ['#17607a', '#2a93a3', '#d9473f', '#f3b65f', '#8dcfc4'];

export function PastChapter() {
  const [at, setAt] = useState(2);
  const [hidden, setHidden] = useState(false);
  const version = VERSIONS[at];
  const picture: Picture = {
    view: { seed: 16 },
    sheets: pile(5, (i) => ({ c: VERSION_COLORS[i], outline: hidden || i > at }), 0.62),
    caption: hidden
      ? 'Every version is hidden, old ones too.'
      : at === NOW
        ? 'Five versions, and the newest is on top.'
        : "Later versions are still there. You just aren't reading them.",
  };
  return (
    <Chapter
      id="past"
      picture={picture}
      title={
        <>
          <span>Turn history on for a table</span> and you can read a row as it was.
        </>
      }
    >
      <div className="win">
        <div className="scr">
          <label htmlFor="row-version">
            <b>{version.day}</b>
            <small>{at === NOW ? 'now' : `version ${at + 1} of 5`}</small>
          </label>
          <input
            type="range"
            id="row-version"
            className="grow"
            min={0}
            max={NOW}
            step={1}
            value={at}
            aria-valuetext={version.day}
            onChange={(e) => setAt(+e.target.value)}
          />
        </div>
        <div className="fg">
          <table>
            <tbody>
              {hidden ? (
                <tr>
                  <td>INV-2207</td>
                  <td className="mu">Not found</td>
                </tr>
              ) : (
                <>
                  <tr>
                    <td>INV-2207</td>
                    <td>{version.status}</td>
                  </tr>
                  <tr>
                    <td>Amount</td>
                    <td>$1,240.00</td>
                  </tr>
                  <tr>
                    <td>Written by</td>
                    <td>{version.by}</td>
                  </tr>
                </>
              )}
            </tbody>
          </table>
        </div>
        <div className="ft">
          <p role="status">
            {hidden
              ? "It's private today, so other people can't read what it used to say either."
              : 'Drag back to read the row as it was. Nothing is copied or restored.'}
          </p>
          <button className="btn" type="button" onClick={() => setHidden(!hidden)}>
            <Icon name={hidden ? 'rotate-ccw' : 'lock'} />
            {hidden ? 'Make it public again' : 'Make it private'}
          </button>
        </div>
      </div>
      <p className="mu">
        Today&apos;s access rules apply to old versions as well, so hiding a row hides its past too.
      </p>
    </Chapter>
  );
}
