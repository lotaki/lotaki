'use client';

import { useRef, useState } from 'react';
import { Icon } from '../icon';
import { RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { Cells, Segmented } from '../ui';

/* ---------- what a run read and changed ---------- */

const READ = [
  ['Ticket 1042', '24', 'Status was Waiting'],
  ['Ticket 1039', '7', 'Status was Open'],
  ['Invoice 2207', '5', 'Read'],
  ['Note 88', '1', 'Read'],
  ['Customer 14, Northwind', '11', 'Read, with the email hidden'],
];
const CHANGED = [
  ['Ticket 1042', '25', 'Waiting to In progress'],
  ['Ticket 1039', '8', 'Open to In progress'],
  ['Memory 311', '1', 'New'],
];

export function SawChapter() {
  const [list, setList] = useState(0);
  const changed = list === 1;
  const picture: Picture = {
    view: { seed: 42 },
    sheets: [
      ...pile(6, (i) => ({ c: TEAL[i] }), 0.5),
      ...[0, 1, 2].map((i) => ({
        id: 20 + i,
        t: 0.58 + i * 0.08,
        c: SUN[i * 2],
        outline: !changed,
      })),
    ],
    caption: changed
      ? 'Three new sheets, and every one can be lifted off again.'
      : 'Reading leaves the data as it was.',
  };
  return (
    <Chapter
      id="saw"
      picture={picture}
      title={
        <>
          <span>Every run keeps two lists.</span> One is what it changed, and the other is what it
          read.
        </>
      }
    >
      <div className="win fg">
        <p className="ln">
          <span className="mu">Run r-3107 by</span> triage, <span className="mu">acting for</span>{' '}
          Mika
        </p>
        <Segmented
          className="flat"
          label="Which list"
          options={['Read, 5 rows', 'Changed, 3 rows']}
          value={list}
          onPick={setList}
        />
        <table>
          <thead>
            <tr>
              <th>Row</th>
              <th>Version</th>
              <th>{changed ? 'Change' : 'Note'}</th>
            </tr>
          </thead>
          <tbody>
            {(changed ? CHANGED : READ).map(([row, version, note]) => (
              <tr key={row}>
                <td className="pl">{row}</td>
                <td>{version}</td>
                <td className={changed ? 'c' : 'mu'}>{note}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <p className="nt" role="status">
          {changed
            ? 'Any of these can be put back, as long as the log still reaches that far.'
            : "It holds which rows and which versions, and none of what was in them. It's kept for 30 days unless you change that."}
        </p>
      </div>
      <Cells
        cells={[
          [
            'user',
            'It never gets more than its person',
            "If Mika can't see a ticket, an agent acting for Mika can't either. Take Mika's access away and the agent loses it too.",
          ],
          [
            'clock',
            "Limits that can't be raced",
            "Rows per run are counted when a write commits, so two writes at the same moment can't both slip under.",
          ],
        ]}
      />
    </Chapter>
  );
}

/* ---------- what it believed, by day ---------- */

const DAYS = ['3 December', '10 December', '16 December', '22 December', '29 December'];
const TODAY = DAYS.length - 1;
/** `until` is the day something newer replaced it. */
const FACTS: { what: string; from: string; sure: number; since: number; until?: number }[] = [
  { what: 'Northwind pays by card', from: 'ticket 0987', sure: 82, since: 0, until: 2 },
  { what: 'Northwind wants refunds as credit', from: 'ticket 1003', sure: 64, since: 0, until: 3 },
  { what: 'Ana looks after their billing', from: 'note 71', sure: 90, since: 1 },
  { what: 'Northwind pays by bank transfer', from: 'note 88', sure: 95, since: 2 },
  { what: 'Their year ends in March', from: 'invoice 2101', sure: 71, since: 2 },
  { what: 'Northwind wants refunds to their bank', from: 'ticket 1042', sure: 91, since: 3 },
];
const FACT_COLORS = [...SUN, RED[1]];

export function MemoryChapter() {
  const [day, setDay] = useState(TODAY);
  const replaced = (until?: number) => until !== undefined && until <= day;
  const picture: Picture = {
    view: { seed: 43 },
    sheets: [
      ...pile(3, (i) => ({ c: TEAL[i + 1] }), 0.2),
      ...FACTS.map((f, i) => ({
        id: 10 + i,
        t: f.since > day ? 1.2 : 0.28 + i * 0.105,
        c: FACT_COLORS[i],
        outline: replaced(f.until),
      })),
    ],
    caption:
      day < TODAY
        ? `What it thought it knew on ${DAYS[day]}.`
        : 'Solid sheets are what it believes now. Outlines were replaced.',
  };
  return (
    <Chapter
      id="memory"
      picture={picture}
      title={
        <>
          <span>It learns something new about a customer.</span> The old belief is kept, marked as
          replaced.
        </>
      }
    >
      <div className="win">
        <div className="scr">
          <label htmlFor="memory-day">
            <b>
              {DAYS[day]}
              {day === TODAY && ', today'}
            </b>
            <small>What it believed</small>
          </label>
          <input
            className="grow"
            type="range"
            id="memory-day"
            min={0}
            max={TODAY}
            step={1}
            value={day}
            aria-valuetext={DAYS[day]}
            onChange={(e) => setDay(+e.target.value)}
          />
        </div>
        <ul className="mem facts">
          {FACTS.filter((f) => f.since <= day)
            .reverse()
            .map((f) => (
              <li key={f.what} className={replaced(f.until) ? 'old' : undefined}>
                <span>
                  {f.what}
                  <small>
                    {replaced(f.until)
                      ? `Replaced on ${DAYS[f.until!]}`
                      : `From ${f.from}, since ${DAYS[f.since]}`}
                  </small>
                </span>
                <em>{replaced(f.until) ? 'Replaced' : `${f.sure}% sure`}</em>
              </li>
            ))}
        </ul>
      </div>
      <p className="mu">
        Each fact is an ordinary row holding what it is, where it came from, how sure the agent was
        and when it was true. So you can query it, correct it, or undo the run that wrote it.
      </p>
    </Chapter>
  );
}

/* ---------- an approval that only covers what you saw ---------- */

const REFUNDS = [
  { id: 'INV-2207', live: 'Paid twice', amount: '$1,240.00' },
  { id: 'INV-2231', live: 'Paid twice', amount: '$86.00' },
  { id: 'INV-2240', live: 'Paid twice', amount: '$410.00' },
];
const LATE = { id: 'INV-2255', live: 'Paid', amount: '$2,400.00' };
type Stage = 'waiting' | 'grown' | 'approved' | 'returned';
const SAYS: Record<Stage, string> = {
  waiting: 'Three refunds, waiting for you.',
  grown: "closer added INV-2255 after you'd looked, so you're being shown it again.",
  approved: 'Approved by you, and saved as one transaction.',
  returned: 'Sent back. Nothing live has changed.',
};

export function ProposeChapter() {
  const [stage, setStage] = useState<Stage>('waiting');
  const [four, setFour] = useState(false);
  const second = useRef<HTMLButtonElement>(null);
  const approved = stage === 'approved';
  const decided = approved || stage === 'returned';
  const rows = four ? [...REFUNDS, LATE] : REFUNDS;

  const next = () => {
    if (decided) {
      setFour(false);
      setStage('waiting');
    } else if (stage === 'grown') {
      setFour(false);
      setStage('returned');
    } else {
      setFour(true);
      setStage('grown');
    }
  };

  const picture: Picture = {
    view: { seed: 44, x: 0.4, rx: 0.37, y: 0.53, ry: 0.38 },
    sheets: [
      ...pile(6, (i) => ({ c: TEAL[i] }), 0.5),
      ...rows.map((_, i) => ({
        id: 20 + i,
        t: 0.57 + i * 0.075,
        c: i === 3 ? RED[1] : SUN[i],
        hidden: stage === 'returned',
        ...(approved ? {} : { x: 0.62, y: 0.1, lift: 0.35 }),
      })),
    ],
    caption: approved
      ? 'They land together.'
      : stage === 'returned'
        ? 'The copy is thrown away.'
        : 'The proposal floats beside the live data until you decide.',
  };

  return (
    <Chapter
      id="propose"
      picture={picture}
      title={
        <>
          <span>It works in a private copy.</span> You approve exactly what you were shown.
        </>
      }
    >
      <div className="win fg">
        <p className="ln">
          december-refunds <span className="mu">by closer, for Jo</span>
        </p>
        <table>
          <thead>
            <tr>
              <th>Invoice</th>
              <th>Live</th>
              <th>Proposed</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.id} className={r === LATE ? 'nwr' : undefined}>
                <td>{r.id}</td>
                <td>{approved ? <span className="c">Refunded {r.amount}</span> : r.live}</td>
                <td>
                  <span className={r === LATE ? 'r' : 'c'}>Refund {r.amount}</span>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        <div className="ft">
          <p role="status">
            {approved && four ? 'Approved by you, INV-2255 included.' : SAYS[stage]}
          </p>
          <span className="row">
            {!decided && (
              <button
                className="btn go"
                type="button"
                onClick={() => {
                  setStage('approved');
                  // this button goes away, so focus moves to the one that stays
                  second.current?.focus({ preventScroll: true });
                }}
              >
                <Icon name="check" />
                {four ? 'Approve all four' : 'Approve'}
              </button>
            )}
            <button ref={second} className="btn" type="button" onClick={next}>
              {decided && <Icon name="rotate-ccw" />}
              {decided ? 'Start over' : four ? 'Send it back' : 'Let the agent add one'}
            </button>
          </span>
        </div>
      </div>
      <Cells
        cells={[
          [
            'shield-check',
            "An agent can't approve",
            'Only a person can, and they need the right to make the change themselves.',
          ],
          [
            'git-branch',
            'Try a hundred, keep one',
            "Copies are cheap to make, so it can try different answers side by side. The ones you don't keep expire.",
          ],
        ]}
      />
    </Chapter>
  );
}
