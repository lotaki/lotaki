'use client';

import { useState } from 'react';
import { RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { Cells, Code, Options, Segmented, type Tone } from '../ui';

/* ---------- live diff stream simulator ---------- */

const EVENTS: {
  name: string;
  event: string;
  tone: Tone;
  code: string;
  note: string;
}[] = [
  {
    name: 'Initial subscribe',
    event: 'Live::Start',
    tone: 'k',
    code: `Live::Start(vec![
    ticket("1042", "Bill", Open),
    ticket("1039", "Sync", Open),
])`,
    note: 'Sends the initial snapshot once. Any future access-rule change also emits a fresh Start so restricted rows vanish cleanly.',
  },
  {
    name: 'New matching ticket saved',
    event: 'Live::Added',
    tone: 'k',
    code: `Live::Added {
    row: ticket("1045", Open),
    at: 0, // sorted position
}`,
    note: 'Because Lotaki tracks every query’s read set on the commit path, only subscribers whose filter matches hear about the write.',
  },
  {
    name: 'Teammate updates status',
    event: 'Live::Changed',
    tone: 'a',
    code: `Live::Changed {
    row: ticket("1042", Waiting),
    at: 2, // new sort index
}`,
    note: 'Sends the updated row and its new sorted position. Slow readers coalesce multiple rapid edits automatically so memory never piles up.',
  },
  {
    name: 'Row hidden by access rule',
    event: 'Live::Removed',
    tone: 'n',
    code: `Live::Removed {
    id: Id("1039"),
} // access revoked or moved team`,
    note: 'If a row moves to another team or a user loses a role, Lotaki removes it from their live screen on the very next frame.',
  },
  {
    name: 'Phone reconnects after tunnel',
    event: 'Live::Caught',
    tone: 'k',
    code: `Live::Caught {
    up_to: Position("lsn:48231"),
} // resumed from sealed token`,
    note: 'The client sends its sealed resume token (LSN, query hash, and access fingerprint) to catch up cleanly with zero duplicate rows.',
  },
];

export function StreamChapter() {
  const [picked, setPicked] = useState(1);
  const ev = EVENTS[picked];
  const picture: Picture = {
    view: { seed: 92, x: 0.44, rx: 0.4, y: 0.52, ry: 0.4 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i] }), 0.44),
      {
        id: 20,
        t: 0.62,
        c: ev.tone === 'n' ? RED[3] : SUN[1],
        outline: ev.tone === 'n',
        x: 0.24,
        y: 0.1,
        lift: 0.18,
      },
    ],
    caption: `${ev.event}: pushed straight from the write-ahead log with zero polling.`,
  };

  return (
    <Chapter
      id="stream"
      picture={picture}
      title={
        <>
          <span>Typed diff streams, not blind refetches.</span> Only matching subscribers wake up.
        </>
      }
    >
      <div className="two">
        <Options
          label="Live stream events"
          options={EVENTS.map((e) => ({ name: e.name, note: e.event, tone: e.tone }))}
          value={picked}
          onPick={setPicked}
        />
        <div className="flu">
          <Code label="Live event payload" lang="rust" text={ev.code} />
          <p className="nt" role="status">
            {ev.note}
          </p>
        </div>
      </div>
    </Chapter>
  );
}

/* ---------- how Lotaki scales live queries ---------- */

const STRATEGIES: { name: string; tag: string; tone: Tone; why: string }[] = [
  {
    name: 'Filters, sorts, limits & totals',
    tag: 'Incremental',
    tone: 'k',
    why: 'Updated directly from each WAL record in O(1) without re-running the query, even on tables taking thousands of writes per second.',
  },
  {
    name: 'Joins, search & graph walks',
    tag: 'Debounced diff',
    tone: 'k',
    why: 'Tracks exact key and index dependencies so a query re-runs only when something it depended on changes, spaced out to prevent update storms.',
  },
  {
    name: 'Shared fan-out across users',
    tag: 'One evaluation',
    tone: 'k',
    why: 'Identical queries from users with the same access fingerprint share one live evaluation in memory, fanning diffs out to thousands of screens.',
  },
  {
    name: 'Time-based queries (overdue today)',
    tag: 'On your interval',
    tone: 'a',
    why: 'Queries referencing the current clock refresh on a clean interval you choose, so dashboards stay accurate even when no row changes.',
  },
];

export function StrategiesChapter() {
  const [picked, setPicked] = useState(0);
  const item = STRATEGIES[picked];
  const picture: Picture = {
    view: { seed: 93 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i + 1] }), 0.46),
      ...STRATEGIES.map((_, i) => ({
        id: 30 + i,
        t: 0.56 + i * 0.08,
        c: SUN[i % SUN.length],
        outline: i !== picked,
      })),
    ],
    caption: `${item.name}: automatic read-set tracking keeps live updates fast and accurate.`,
  };

  return (
    <Chapter
      id="strategies"
      picture={picture}
      title={
        <>
          <span>Fast on busy tables.</span> Incremental where possible, debounced when complex.
        </>
      }
    >
      <div className="win">
        <Options
          label="Live update strategies"
          options={STRATEGIES.map((s) => ({ name: s.name, note: s.tag, tone: s.tone }))}
          value={picked}
          onPick={setPicked}
        />
        <p className="nt" role="status">
          {item.why}
        </p>
      </div>
    </Chapter>
  );
}

/* ---------- one API across React, Rust, Python, and Go ---------- */

const SDK_TABS = ['React', 'Rust', 'Python', 'Go'] as const;
const SDK_CODE: { lang: 'ts' | 'rust' | 'python'; code: string; note: string }[] = [
  {
    lang: 'ts',
    code: `const pumps = db.asset
  .filter({ status: "active" })
  .matching("leaking pump")
  .limit(20);

const live = useLive(pumps);
const retire = useWrite((tx, a) =>
  tx.asset.save(a, {
    status: "retired",
  }),
);`,
    note: 'useLive handles reconnects, optimistic UI updates, automatic rollback on conflict, and permission revocations with zero boilerplate.',
  },
  {
    lang: 'rust',
    code: `let mut live = acme.from::<Asset>()
    .filter(|a| a.open())
    .limit(20)
    .live()
    .await?;

while let Some(d) =
    live.next().await
{
    apply(d?);
}`,
    note: 'Works identically embedded in-process or connected to a remote server. Pass stream.position() to resume from any web proxy.',
  },
  {
    lang: 'python',
    code: `pumps = (db.asset
    .filter(status="active")
    .matching("leaking pump")
    .limit(20))

async for change in pumps.live():
    handle(change)`,
    note: 'Native async iteration in Python for FastAPI websockets, agent monitors, and live internal dashboards.',
  },
  {
    lang: 'ts',
    code: `// Go client (context aware)
q := db.Asset.
    Filter(asset.Open()).
    Matching("leaking pump").
    Limit(20)

for ev, err := range q.Live(ctx) {
    handle(ev)
}`,
    note: 'Idiomatic Go range-over-func iterator with context cancellation that stops the subscription cleanly on the server.',
  },
];

export function ClientsChapter() {
  const [tab, setTab] = useState(0);
  const sdk = SDK_CODE[tab];
  const picture: Picture = {
    view: { seed: 94 },
    sheets: [
      ...pile(4, (i) => ({ c: TEAL[i] }), 0.4),
      ...[0, 1, 2, 3].map((i) => ({
        id: 40 + i,
        t: 0.5 + i * 0.09,
        c: SUN[i],
        outline: i !== tab,
      })),
    ],
    caption: 'Same live query semantics across every client SDK.',
  };

  return (
    <Chapter
      id="clients"
      picture={picture}
      title={
        <>
          <span>One live API across your stack.</span> React, Rust, Python, and Go.
        </>
      }
    >
      <div className="win">
        <Segmented
          className="flat"
          label="Live query SDK"
          options={[...SDK_TABS]}
          value={tab}
          onPick={setTab}
        />
        <Code
          label="Live query client"
          lang={sdk.lang}
          text={sdk.code}
          style={{ padding: '20px 22px' }}
        />
        <p className="nt" role="status">
          {sdk.note}
        </p>
      </div>
      <Cells
        cells={[
          [
            'shield-check',
            'Access-checked on every frame',
            'A sealed resume token carries the user’s access fingerprint. Revoke a role and restricted rows disappear immediately.',
          ],
          [
            'radio',
            'No Redis or Pusher to wire up',
            'Live queries read straight from the write-ahead log, eliminating pub/sub brokers and manual cache invalidation.',
          ],
        ]}
      />
    </Chapter>
  );
}
