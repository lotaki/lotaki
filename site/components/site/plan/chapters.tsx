'use client';

import { useState } from 'react';
import { RAMP, RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { Options, Segmented } from '../ui';
import { PHASES } from './phases';

/* ---------- previews ---------- */

const PREVIEWS = [
  {
    version: '0.1',
    after: 2,
    note: 'After phase 2',
    title: 'Embed it in a Rust program',
    what: 'Rows, transactions, DQL/DTL queries and migrations, inside your own process. There are no access rules yet, so your code has full access and says so.',
  },
  {
    version: '0.1.5',
    after: 4,
    note: 'After phase 4',
    title: 'Search, access rules and live queries',
    what: 'Embed it in Rust or use the shell with full-text search, roles, access rules, live queries, jobs, reactors, approvals and write previews.',
  },
  {
    version: '0.2-local',
    after: 5,
    note: 'Mid-phase 5',
    title: 'Local TypeScript and Python apps',
    what: 'Build an app in TypeScript or Python on your own machine with live data, server actions and procedures, and coding-agent tools. No Rust and no Docker.',
  },
  {
    version: '0.2',
    after: 5,
    note: 'After phase 5',
    title: 'Run it as a server',
    what: 'A server with TypeScript, Python and Go clients, React bindings, live data, access rules, streamed backups and Lotaki Studio.',
  },
  {
    version: '0.3',
    after: 7,
    note: 'After phase 7',
    title: 'Connect your agents',
    what: 'Recall, memory, limits, branches, cryptographic erasure and undo, for agents you run yourself and connect from outside.',
  },
  {
    version: '0.4',
    after: 11,
    note: 'After phase 11',
    title: 'Everything planned for 1.0',
    what: 'Fast totals, time series, locations, merging tables and shared documents, files, and agents that Lotaki runs itself.',
  },
];

export function PreviewsChapter() {
  const [picked, setPicked] = useState(3);
  const preview = PREVIEWS[picked];
  const picture: Picture = {
    view: { seed: 52 },
    sheets: PHASES.map((_, i) => ({
      id: i,
      t: 0.04 + i * 0.063,
      c: RAMP[(i + 1) % RAMP.length],
      outline: i > preview.after,
    })),
    caption: `${preview.after + 1} of ${PHASES.length} phases would be done.`,
  };
  return (
    <Chapter
      id="previews"
      picture={picture}
      title={
        <>
          <span>You can try it six times</span> before version 1.0.
        </>
      }
    >
      <div className="two">
        <Options
          label="Previews"
          options={PREVIEWS.map((p) => ({
            name: `Preview ${p.version}`,
            note: p.note,
            tone: 'mu',
          }))}
          value={picked}
          onPick={setPicked}
        />
        <div role="status">
          <h3>{preview.title}</h3>
          <p>{preview.what}</p>
        </div>
      </div>
      <p className="mu">
        The file format can still change between them, so only put data in one that you could afford
        to lose.
      </p>
    </Chapter>
  );
}

/* ---------- after 1.0 ---------- */

const LATER: Picture = {
  view: { seed: 53 },
  sheets: [
    ...pile(7, (i) => ({ c: TEAL[i] }), 0.46),
    ...[0, 1, 2].map((i) => ({ id: 20 + i, t: 0.55 + i * 0.1, c: SUN[i * 2], outline: true })),
  ],
  caption: 'Version 1.0 is the paper. The three outlines come later.',
};
const VERSIONS = [
  ['1.1', 'Copies on other machines, automatic failover, and live queries spread over them'],
  [
    '1.2',
    'SQL and the Postgres protocol, exports, layered summaries for agents, SAML and company directories, your own pages in Studio and native Windows',
  ],
  [
    '2.0',
    'Many machines, customers that move between them, splitting one huge customer, and apps that work offline for days',
  ],
];

export const AfterChapter = () => (
  <Chapter
    id="after"
    picture={LATER}
    title={
      <>
        <span>Some things wait,</span> and none of them should make you rewrite your app.
      </>
    }
  >
    <div className="win fg">
      <table>
        <tbody>
          {VERSIONS.map(([version, what]) => (
            <tr key={version}>
              <td>{version}</td>
              <td>{what}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  </Chapter>
);

/* ---------- what gets dropped first ---------- */

const CUTS = [
  ['Studio pages beyond the basics', "You'd still get tables, queries and backups"],
  ['Approximate vector search', "Exact search stays, and it's slower on big tables"],
  ['Background work in several steps', 'Single steps stay'],
  ['The sandbox for agents', "Agents keep their tools, and can't run code they wrote"],
  ['Re-running complicated live queries', 'Simple ones stay live'],
];

export function CutChapter() {
  const [dropped, setDropped] = useState(0);
  const label = dropped ? `${dropped} dropped` : 'Nothing dropped';
  const picture: Picture = {
    view: { seed: 54 },
    sheets: [
      ...pile(7, (i) => ({ c: TEAL[i] }), 0.46),
      ...SUN.map((c, i) => ({ id: 20 + i, t: 0.53 + i * 0.065, c, outline: 4 - i < dropped })),
    ],
    caption: dropped ? 'The top sheets go first. The base stays.' : 'Everything planned for 1.0.',
  };
  return (
    <Chapter
      id="cut"
      picture={picture}
      title={
        <>
          <span>If it runs long,</span> this is the order things get dropped in.
        </>
      }
    >
      <div className="win">
        <div className="scr">
          <label htmlFor="dropped">
            <b>{label}</b>
          </label>
          <input
            className="grow"
            type="range"
            id="dropped"
            min={0}
            max={CUTS.length}
            step={1}
            value={dropped}
            aria-valuetext={label}
            onChange={(e) => setDropped(+e.target.value)}
          />
        </div>
        <ul className="mem">
          {CUTS.map(([name, still], i) => (
            <li key={name} className={i < dropped ? 'old' : undefined}>
              <span>
                {name}
                <small>{still}</small>
              </span>
              <em>{i < dropped ? 'Dropped' : 'Kept'}</em>
            </li>
          ))}
        </ul>
      </div>
      <p className="mu">
        Safety, keeping customers apart, access rules and the plugin interface aren&apos;t on the
        list at any point.
      </p>
    </Chapter>
  );
}

/* ---------- risks ---------- */

const RISKS = [
  [
    "Three big ideas haven't been proven",
    "Cheap branches, search that's always current and keeping any query live. Each one gets a prototype before anything is built on it, and each has a simpler fallback.",
  ],
  [
    'Review bandwidth on critical code',
    'More than half of the pieces are critical. Development slows down whenever the review queue grows so nothing skips a thorough review.',
  ],
  [
    'The file format turns out wrong',
    'All five extra kinds of data get a storage page in phase 0, and the format can change until phase 13.',
  ],
  [
    'The storage engine loses data quietly',
    'Both candidates showed gaps when their files were damaged on purpose, so every stored value gets a checksum whichever one is picked.',
  ],
  [
    'Somebody else got there first',
    "SurrealDB is well ahead. If preview 0.2 or phase 12 doesn't show a clear win, the plan says to stop.",
  ],
];

export function RisksChapter() {
  const [picked, setPicked] = useState(0);
  const picture: Picture = {
    view: { seed: 55 },
    sheets: pile(
      9,
      (i) => (i === 8 - picked ? { c: RED[3], x: 0.16, y: 0.1 } : { c: TEAL[Math.min(6, i)] }),
      0.76,
    ),
    caption:
      picked === 0
        ? 'The top sheet rests on everything under it.'
        : picked === RISKS.length - 1
          ? 'The whole pile depends on it.'
          : "If this sheet goes, so does what's on top of it.",
  };
  return (
    <Chapter
      id="risks"
      picture={picture}
      title={
        <>
          <span>Plenty could go wrong.</span> These are the ones worth losing sleep over.
        </>
      }
    >
      <div className="win">
        <Options
          label="Risks"
          options={RISKS.map(([name]) => ({ name }))}
          value={picked}
          onPick={setPicked}
        />
        <p className="nt" role="status">
          {RISKS[picked][1]}
        </p>
      </div>
    </Chapter>
  );
}

/* ---------- decisions ---------- */

const DECIDED = [
  [
    'Time series, locations, documents, files, totals and inside agents are all in 1.0',
    'It makes the wait longer, so six previews ship on the way',
  ],
  [
    'Apache 2.0 licence for Lotaki and servekit',
    'Permissive core, with optional company Studio plugins separate',
  ],
  [
    'TypeScript, Python and Go clients in 1.0, SQL after 1.0',
    'With server functions in TypeScript and Python',
  ],
  ['Benchmarks decide engine choices', 'Before and after, and never a guess'],
];
const OPEN = [
  ['Hosted Lotaki', 'Whether to run a managed service for teams who do not want a server'],
  ['When to open the public repository', 'Planned once live queries work, after phase 4'],
  ['Default read logging', 'On from the start, revisited once piece 3.19 measures the cost'],
  ['Company edition of Studio', 'Which extra plugins belong in a larger-company variant'],
];

export function SettledChapter() {
  const [list, setList] = useState(0);
  const open = list === 1;
  const picture: Picture = {
    view: { seed: 56 },
    sheets: pile(
      8,
      (i) => (i < 4 ? { c: TEAL[i + 1] } : { c: SUN[i - 4], outline: open, hidden: !open }),
      0.7,
    ),
    caption: open ? 'Outlines, waiting for an answer.' : 'These sheets are glued down.',
  };
  return (
    <Chapter
      id="settled"
      picture={picture}
      title={
        <>
          <span>Some of it is settled.</span> The rest is still open.
        </>
      }
    >
      <div className="win">
        <Segmented
          className="flat"
          label="Decisions"
          options={['Decided', 'Still open']}
          value={list}
          onPick={setList}
        />
        <ul className="mem">
          {(open ? OPEN : DECIDED).map(([what, note]) => (
            <li key={what}>
              <span>
                {what}
                <small>{note}</small>
              </span>
              <em className={open ? 'a' : undefined}>{open ? 'Open' : 'Decided'}</em>
            </li>
          ))}
        </ul>
      </div>
    </Chapter>
  );
}
