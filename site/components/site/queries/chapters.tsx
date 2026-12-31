'use client';

import { useState, type ReactNode } from 'react';
import { Icon } from '../icon';
import { RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { Cells, Code, Options, type Tone } from '../ui';

/* ---------- four ways to ask ---------- */

const WAYS = [
  {
    name: 'Query builder',
    where: 'App code',
    what: 'Rust or TypeScript. Everything is type checked, so a wrong column or the wrong kind of ID is caught before you run it.',
    color: SUN[0],
  },
  {
    name: 'DQL',
    where: 'Reports, agents',
    what: 'A text language that DQL users already know, with new steps for search, vectors, relationships and history.',
    color: SUN[3],
  },
  {
    name: 'SQL',
    where: 'After 1.0',
    what: 'For existing tools, and for people who already know it.',
    color: RED[1],
  },
  {
    name: 'JSON over HTTP',
    where: 'Any language',
    what: 'The same query as a document, for everything that has no client library yet.',
    color: '#33306b',
  },
];
const SQL = 2;

export function WaysChapter() {
  const [way, setWay] = useState(1);
  const picture: Picture = {
    view: { seed: 22 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i + 1] }), 0.4),
      // the one that's paper goes last, so no outline is drawn over it
      ...WAYS.map((w, i) => ({
        id: 9 + i,
        t: 0.5 + i * 0.09,
        c: w.color,
        outline: i !== way || i === SQL,
      })).sort((a, b) => +b.outline - +a.outline),
    ],
    caption:
      way === SQL
        ? "Its sheet is only an outline, because it isn't in 1.0."
        : 'Whichever way you ask, it lands on the same plan.',
  };
  return (
    <Chapter
      id="ways"
      picture={picture}
      title={
        <>
          <span>Your app, your reports and your agents</span> all end up with the same plan.
        </>
      }
    >
      <div className="two">
        <Options
          label="Ways to ask"
          options={WAYS.map((w) => ({ name: w.name, note: w.where, tone: 'mu' }))}
          value={way}
          onPick={setWay}
        />
        <div>
          <p role="status">{WAYS[way].what}</p>
          <ul className="ticks">
            {['Customers kept apart', 'Access rules', 'Limits', 'Live updates'].map((name) => (
              <li key={name}>
                <Icon name="check" />
                {name}
              </li>
            ))}
          </ul>
        </div>
      </div>
      <p className="mu">
        The plan is what gets checked, so no language can skip a rule. One test suite asks the same
        questions through each and compares the answers.
      </p>
    </Chapter>
  );
}

/* ---------- an update with no filter ---------- */

const UPDATES: {
  name: string;
  result: string;
  tone: Tone;
  code: string;
  why: ReactNode;
  refused: boolean;
}[] = [
  {
    name: 'Close the old ones',
    result: '12 rows',
    tone: 'k',
    code: '<b>update</b> ticket\n| <b>where</b> status == "waiting" and last_seen < $cutoff\n| <b>set</b> status = "solved"',
    why: '12 tickets change in one transaction, with your name in the log.',
    refused: false,
  },
  {
    name: 'Forget the filter',
    result: 'Refused',
    tone: 'n',
    code: '<b>update</b> ticket\n| <b>set</b> status = "solved"',
    why: (
      <>
        Every ticket would change, so it wants you to add <code>all</code> if you mean it.
      </>
    ),
    refused: true,
  },
  {
    name: 'Leave $cutoff empty',
    result: 'Refused',
    tone: 'n',
    code: '<b>update</b> ticket\n| <b>where</b> last_seen < $cutoff\n| <b>set</b> status = "solved"',
    why: "A parameter with nothing in it isn't allowed to decide which rows change.",
    refused: true,
  },
  {
    name: 'Set a word without quotes',
    result: 'Refused',
    tone: 'n',
    code: '<b>update</b> ticket\n| <b>set</b> status = <u>solved</u>',
    why: 'It could mean the word or a column, so text goes in quotes and sums go in backticks.',
    refused: true,
  },
];

export function ChangeChapter() {
  const [picked, setPicked] = useState(1);
  const update = UPDATES[picked];
  const picture: Picture = {
    view: { seed: 23 },
    sheets: [
      ...pile(6, (i) => ({ c: TEAL[i] }), 0.5),
      { id: 9, t: 0.58, c: update.refused ? RED[4] : SUN[1], outline: update.refused },
    ],
    caption: update.refused ? 'Nothing was written.' : 'One new record, holding all twelve rows.',
  };
  return (
    <Chapter
      id="change"
      picture={picture}
      title={
        <>
          <span>An update with no filter</span> gets sent back.
        </>
      }
    >
      <div className="two">
        <Options
          label="Updates to try"
          options={UPDATES.map((u) => ({ name: u.name, note: u.result, tone: u.tone }))}
          value={picked}
          onPick={setPicked}
        />
        <div className="flu">
          <Code label="An update in DQL" text={update.code} />
          <p className="nt" role="status">
            {update.why}
          </p>
        </div>
      </div>
      <Cells
        cells={[
          [
            'lock',
            'Saved queries only read',
            "A saved query says whether it may write, and it can't unless you allow it. Handing one to somebody stays safe.",
          ],
          [
            'shield-check',
            'Only your own queries',
            'In production you can accept just the ones that were in your code when you built it.',
          ],
        ]}
      />
    </Chapter>
  );
}

/* ---------- getting it wrong ---------- */

const MISTAKES = [
  {
    name: 'A misspelled column',
    error:
      '<u>error[LK118]</u>: ticket has no column "statsu"\n  | where statsu == "open"\n          <u>^^^^^^</u>\nDid you mean "status"?',
    fixed: 'source ticket\n| where <b>status</b> == "open"\n\n<i>4 rows</i>',
  },
  {
    name: 'A value nobody uses',
    error:
      '0 rows. No ticket has status "opne".\nValues in use: open, in_progress, waiting, solved.',
    fixed: 'source ticket\n| where status == <b>"open"</b>\n\n<i>4 rows</i>',
  },
  {
    name: 'A slow query',
    error:
      'Read 48,000 rows to return 20.\nAn index on status and created would have\nread about 20.',
    fixed: 'index <b>status, created</b>\n\n<i>Read 20 rows to return 20</i>',
  },
];

export function WrongChapter() {
  const [picked, setPicked] = useState(1);
  const [fixed, setFixed] = useState(false);
  const mistake = MISTAKES[picked];
  const picture: Picture = {
    view: { seed: 24, x: 0.44, rx: 0.4, y: 0.53, ry: 0.38 },
    sheets: [
      ...pile(6, (i) => ({ c: TEAL[i] }), 0.5),
      fixed
        ? { id: 9, t: 0.6, c: SUN[1] }
        : { id: 9, t: 0.6, c: RED[4], outline: true, x: 0.34, y: 0.16 },
    ],
    caption: fixed ? 'Corrected, and it fits.' : "It doesn't line up with anything that's there.",
  };
  return (
    <Chapter
      id="wrong"
      picture={picture}
      title={
        <>
          <span>You&apos;ll misspell a column.</span> The error should fix it for you.
        </>
      }
    >
      <div className="two">
        <Options
          label="Mistakes"
          options={MISTAKES.map((m) => ({ name: m.name }))}
          value={picked}
          onPick={(i) => {
            setPicked(i);
            setFixed(false);
          }}
        />
        <div className="flu">
          <Code
            className="wrap"
            label="The error"
            aria-live="polite"
            text={fixed ? mistake.fixed : mistake.error}
          />
          <div className="nt fxr">
            <button className="btn" type="button" onClick={() => setFixed(!fixed)}>
              <Icon name={fixed ? 'rotate-ccw' : 'check'} />
              {fixed ? 'Break it again' : 'Take the suggestion'}
            </button>
          </div>
        </div>
      </div>
      <p className="mu">
        Every error has a code, a place, a reason and a suggestion. An agent gets the same four
        things as JSON, so it can correct its own query and carry on.
      </p>
    </Chapter>
  );
}

/* ---------- staying live ---------- */

const KINDS: { name: string; how: string; tone: Tone; what: string; caption: string }[] = [
  {
    name: 'Filters, sorts, limits and totals',
    how: 'Updated from each change',
    tone: 'k',
    what: 'The change itself is enough to work out the new answer, so nothing runs again.',
    caption: 'One new sheet, and the rest stay put.',
  },
  {
    name: 'Joins, relationships and search',
    how: 'Run again when needed',
    tone: 'k',
    what: "When something it read changes, it runs again and you get the difference. Runs are spaced out, so a busy table can't cause a storm.",
    caption: 'Part of it is worked out again.',
  },
  {
    name: 'Anything using the time now',
    how: 'On an interval you choose',
    tone: 'a',
    what: '"Overdue today" changes even when no row does, so you say how often to look.',
    caption: 'It all turns over on a timer.',
  },
  {
    name: 'Random results',
    how: "Can't be live",
    tone: 'n',
    what: "There's no sensible difference to send you. The same goes for calls to outside services.",
    caption: "There's nothing steady to hold on to.",
  },
];
const AGAIN = 1;
const TIMED = 2;
const NEVER = 3;

export function LiveChapter() {
  const [kind, setKind] = useState(0);
  const color = (i: number) => {
    if (kind === NEVER) return RED[i % 5];
    if (kind === TIMED) return SUN[i % 5];
    return i === 7 ? SUN[1] : TEAL[i];
  };
  const picture: Picture = {
    view: { seed: 25 },
    sheets: pile(
      8,
      (i) => ({ c: color(i), outline: kind === NEVER || (kind === AGAIN && (i === 5 || i === 6)) }),
      0.74,
    ),
    caption: KINDS[kind].caption,
  };
  return (
    <Chapter
      id="live"
      picture={picture}
      title={
        <>
          <span>
            Put <code>.live()</code> on the end
          </span>{' '}
          and the answer keeps itself up to date.
        </>
      }
    >
      <div className="win">
        <Options
          label="Kinds of query"
          options={KINDS.map((k) => ({ name: k.name, note: k.how, tone: k.tone }))}
          value={kind}
          onPick={setKind}
        />
        <p className="nt" role="status">
          {KINDS[kind].what}
        </p>
      </div>
      <div className="two">
        <div className="flu">
          <h3 className="hd">React</h3>
          <Code
            label="A live list in React"
            text={
              'const { rows, status } =\n  <b>useLive</b>(tickets);\n\nreturn rows.map(renderTicket);'
            }
          />
        </div>
        <div className="flu">
          <h3 className="hd">After a dropped connection</h3>
          <p className="pd">
            The client sends back a sealed token with its place in the log, the query and what the
            person may see. Simple queries carry on from there, and anything else gets a fresh
            answer.
          </p>
        </div>
      </div>
    </Chapter>
  );
}
