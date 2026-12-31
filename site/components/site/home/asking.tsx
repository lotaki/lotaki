'use client';

import { useEffect, useRef, useState, type ReactNode } from 'react';
import { RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture, type Sheet } from '../paper/types';
import { Chapter } from '../story';
import { Code, num, Options, Segmented, Trio, useEvery, type Tone } from '../ui';

/* ---------- one query, five endings ---------- */

const FOUND: [subject: string, customer: string][] = [
  ['Charged twice for December', 'Northwind'],
  ['December invoice paid twice', 'Northwind'],
  ['Second payment not refunded', 'Northwind'],
];
const ENDINGS = ['.all()', '.first()', '.count()', '.live()', '.explain()'];
const [FIRST, COUNT, LIVE, EXPLAIN] = [1, 2, 3, 4];
/** Which sheets match, for each ending. */
const MATCHES = [[1, 3, 5], [5], [1, 3, 5], [1, 3, 5], []];

const Found = ({ subject, note, fresh }: { subject: string; note: string; fresh?: boolean }) => (
  <li className={fresh ? 'nw' : undefined}>
    <span>{subject}</span>
    <span className="mu">{note}</span>
  </li>
);

export function QueryChapter() {
  const [ending, setEnding] = useState(LIVE);
  const [arrived, setArrived] = useState(false);
  /** Someone picked an ending, so say the answer aloud. Live updates stay quiet. */
  const [announce, setAnnounce] = useState(false);
  const [onScreen, setOnScreen] = useState(false);
  const results = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const seen = new IntersectionObserver(([e]) => setOnScreen(e.isIntersecting));
    seen.observe(results.current!);
    return () => seen.disconnect();
  }, []);
  useEvery(
    2600,
    () => {
      setAnnounce(false);
      setArrived(!arrived);
    },
    ending === LIVE && onScreen,
  );

  const matches = MATCHES[ending];
  const picture: Picture = {
    view: { x: 0.42, rx: 0.4, y: 0.53, ry: 0.38, seed: 7 },
    sheets: [
      ...pile(
        7,
        (i): Omit<Sheet, 'id' | 't'> => {
          const m = matches.indexOf(i);
          if (ending === EXPLAIN)
            return { c: TEAL[i], x: (i - 3) * 0.09, y: (i - 3) * 0.07, lift: 0.12 };
          if (m < 0) return { c: TEAL[i] };
          return { c: SUN[m * 2], lift: 0.12, ...(ending === COUNT ? {} : { x: 0.36, y: 0.1 }) };
        },
        0.7,
      ),
      { id: 7, t: ending === LIVE && arrived ? 0.62 : 1.2, c: SUN[1], x: 0.36, y: 0.1, lift: 0.12 },
    ],
    caption: [
      'The three sheets that match.',
      'The best match.',
      'Three match, and you only asked how many.',
      'The three that match, and any new one as it lands.',
      'Every step, laid out so you can see it.',
    ][ending],
  };

  const all = FOUND.map(([subject, note]) => <Found key={subject} subject={subject} note={note} />);
  let answer: ReactNode = <ul>{all}</ul>;
  if (ending === FIRST)
    answer = (
      <>
        <ul>{all[0]}</ul>
        <p className="mu">The best match, or nothing if there isn&apos;t one.</p>
      </>
    );
  if (ending === COUNT) answer = <span className="big">3</span>;
  if (ending === LIVE)
    answer = (
      <>
        <ul>
          {arrived && <Found subject="Two charges, one order" note="Just now" fresh />}
          {all}
        </ul>
        <p className="mu">
          {arrived
            ? 'A new match arrived, so the list changed.'
            : 'The list first, then every change to it.'}
        </p>
      </>
    );
  if (ending === EXPLAIN)
    answer = (
      <ul>
        <Found subject="Filter" note="Index on status and customer" />
        <Found subject="Match" note="Search index, plus rows changed since" />
        <Found subject="If live" note="Runs again when something it read changes" />
      </ul>
    );

  return (
    <Chapter
      id="query"
      picture={picture}
      title={
        <>
          <span>Write the query once.</span> Run it live, counted, or explained.
        </>
      }
    >
      <p className="mu">
        Filters, full-text search, joins, and live subscriptions live in one typed pipeline, so a
        misspelled column or missing tenant fails at compile time.
      </p>
      <div className="two">
        <Segmented
          className="five"
          label="How the query ends"
          options={ENDINGS}
          value={ending}
          onPick={(i) => {
            setAnnounce(true);
            setArrived(false);
            setEnding(i);
          }}
        />
        <div className="flu">
          <Code
            label="A query in Rust"
            lang="rust"
            text={`let tickets = acme.from::<Ticket>()
    .filter(|t| t.status.eq(Open)
        .and(t.customer.eq(customer)))
    .matching("charged twice")
    .with(|t| t.customer())
    .limit(20);

tickets${ENDINGS[ending]}.await?;`}
          />
        </div>
        <div className="res" ref={results} role="status" aria-live={announce ? 'polite' : 'off'}>
          {answer}
        </div>
      </div>
      <Trio
        items={[
          ['radio', 'Nearly any query can be live'],
          ['search', 'Search finds the row you just saved'],
          [
            'chart-line',
            <>
              <code>.explain()</code> says which index would have helped
            </>,
          ],
        ]}
      />
    </Chapter>
  );
}

/* ---------- what the agent may touch ---------- */

const RULES = [
  <>
    agent <b>planner</b>:
  </>,
  '    read   ticket, invoice',
  '    write  invoice where status == "draft"',
  '    limit  200 rows per run, 2 minutes per run',
  '    ask    before delete',
];
const ATTEMPTS: {
  name: string;
  rule: number;
  tone: Tone;
  result: string;
  why: string;
  caption: string;
}[] = [
  {
    name: 'Read every open ticket',
    rule: 1,
    tone: 'k',
    result: 'Allowed',
    why: 'Reading is on for tickets, and it only sees what the person it works for can see.',
    caption: 'Reading adds nothing to the log.',
  },
  {
    name: 'Fix a typo on a draft invoice',
    rule: 2,
    tone: 'k',
    result: 'Allowed',
    why: 'The invoice is a draft, so the write goes through with the agent, the person and the run on record.',
    caption: 'The write lands, with the agent on record.',
  },
  {
    name: 'Change an invoice already sent',
    rule: 2,
    tone: 'n',
    result: 'Refused',
    why: 'That invoice is sent, and the rule only covers drafts. The database checks this itself, whatever the agent was told to do.',
    caption: 'The write never lands.',
  },
  {
    name: 'Update 5,000 drafts at once',
    rule: 3,
    tone: 'n',
    result: 'Stopped',
    why: 'It runs into the limit of 200 rows per run and gets an error that says so.',
    caption: 'None of these land.',
  },
  {
    name: 'Delete an old draft',
    rule: 4,
    tone: 'a',
    result: 'Asks first',
    why: 'The delete waits until a person says yes.',
    caption: 'It hangs there until someone answers.',
  },
];

/** The sheet each attempt would add. */
const ATTEMPT_SHEETS: Sheet[][] = [
  [],
  [{ id: 10, t: 0.58, c: RED[4] }],
  [{ id: 10, t: 0.58, c: RED[4], outline: true, x: 0.14, y: 0.24, lift: 0.6 }],
  [0, 1, 2, 3, 4].map((j) => ({
    id: 10 + j,
    t: 0.5 + j * 0.035,
    c: RED[j],
    outline: true,
    x: 0.1 + j * 0.06,
    y: 0.14 + j * 0.07,
  })),
  [{ id: 10, t: 0.58, c: RED[4], x: 0.14, y: 0.24, lift: 0.6 }],
];

export function AgentsChapter() {
  const [tried, setTried] = useState(2);
  const attempt = ATTEMPTS[tried];
  const picture: Picture = {
    view: { x: 0.42, rx: 0.4, y: 0.53, ry: 0.38, seed: 8 },
    sheets: [...pile(6, (i) => ({ c: TEAL[i] }), 0.52), ...ATTEMPT_SHEETS[tried]],
    caption: attempt.caption,
  };
  return (
    <Chapter
      id="agents"
      picture={picture}
      title={
        <>
          <span>Guardrails in the database,</span> not in a fragile prompt.
        </>
      }
    >
      <p className="mu">
        Every agent runs on behalf of a real user and inherits a strict subset of their rights.
        Write access stays off until you grant it table by table.
      </p>
      <div className="two">
        <div className="flu">
          <pre className="rules" tabIndex={0} role="group" aria-label="Rules for an agent">
            <code className="rul">
              {RULES.map((rule, i) => (
                <span key={i} className={i === attempt.rule ? `hit ${attempt.tone}` : undefined}>
                  {rule}
                </span>
              ))}
            </code>
          </pre>
          <p className="nt" role="status">
            {attempt.why}
          </p>
        </div>
        <Options
          label="Things the agent tries"
          options={ATTEMPTS.map((t) => ({ name: t.name, note: t.result, tone: t.tone }))}
          value={tried}
          onPick={setTried}
        />
      </div>
      <Trio
        items={[
          ['fingerprint-pattern', 'Every read and write carries the agent, the person and the run'],
          ['git-branch', 'It can work in a branch and wait for your approval'],
          ['modelcontextprotocol', 'The same tools over MCP or as plain functions'],
        ]}
      />
    </Chapter>
  );
}

/* ---------- a token budget ---------- */

const PIECES: { text: string; source: string; tokens: number; color: string }[] = [
  {
    text: 'Ticket 1042: "Two payments of $1,240 for one invoice."',
    source: 'ticket 1042, version 24',
    tokens: 240,
    color: '#14485c',
  },
  {
    text: 'INV-2207, $1,240.00, paid twice on 2 December',
    source: 'invoice 2207, version 5',
    tokens: 180,
    color: '#267f8f',
  },
  {
    text: 'Note from Jo: the first payment timed out, so the customer tried again',
    source: 'note 88, version 1',
    tokens: 310,
    color: '#8dcfc4',
  },
  {
    text: 'Ticket 0987: the same thing in March, second payment refunded',
    source: 'ticket 0987, version 9',
    tokens: 420,
    color: '#f7d18a',
  },
  {
    text: 'INV-1954, the one they paid twice in March',
    source: 'invoice 1954, version 6',
    tokens: 260,
    color: '#ee7d52',
  },
  {
    text: 'Note on how to refund a second payment',
    source: 'note 41, version 3',
    tokens: 390,
    color: '#a92d44',
  },
];

/** How many of the pieces fit, best first. It stops at the first one that doesn't. */
function fitting(budget: number) {
  let used = 0;
  let n = 0;
  while (n < PIECES.length && used + PIECES[n].tokens <= budget) used += PIECES[n++].tokens;
  return { n, used };
}

export function RecallChapter() {
  const [budget, setBudget] = useState(1000);
  const { n, used } = fitting(budget);
  const picture: Picture = {
    view: { seed: 9 },
    sheets: PIECES.map((p, i) => ({ id: i, t: 0.05 + i * 0.14, c: p.color, outline: i >= n })),
    caption: 'Solid sheets fit the budget. Outlines were left out.',
  };
  return (
    <Chapter
      id="recall"
      picture={picture}
      title={
        <>
          <span>Token-budgeted LLM context,</span> with a citation on every row.
        </>
      }
    >
      <p className="mu">
        Hybrid recall combines full-text, vectors, and graph links, then packs the highest-signal
        rows into your exact token budget after enforcing permissions.
      </p>
      <div className="two">
        <div className="flu">
          <Code
            label="Recall in Rust"
            lang="rust"
            text={`let context = acme
    .recall("why was Northwind charged twice?")
    .from(["ticket", "invoice", "note"])
    .budget(${num(budget).replace(',', '_')})          // tokens
    .await?;`}
          />
          <div className="bud" style={{ marginTop: 'auto' }}>
            <label htmlFor="recall-budget">Budget</label>
            <input
              type="range"
              id="recall-budget"
              min={250}
              max={2000}
              step={250}
              value={budget}
              onChange={(e) => setBudget(+e.target.value)}
            />
            <output htmlFor="recall-budget">
              {num(used)} of {num(budget)} used
            </output>
          </div>
        </div>
        <ul className="pcs">
          {PIECES.map((p, i) => (
            <li key={p.source} className={i < n ? undefined : 'no'}>
              <span>
                {p.text}
                <small style={{ display: 'block' }}>{p.source}</small>
              </span>
              <em>{i < n ? `${p.tokens} tokens` : 'Left out'}</em>
            </li>
          ))}
        </ul>
      </div>
      <Trio
        items={[
          ['waypoints', 'Words, meaning and relationships are searched together'],
          ['table-2', 'Every piece comes back with its table, row and version'],
          ['shield-check', 'Access rules run before anything is ranked'],
        ]}
      />
    </Chapter>
  );
}
