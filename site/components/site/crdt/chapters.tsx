'use client';

import { useState } from 'react';
import { RAMP, RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { Cells, Code, Options, Segmented, type Tone } from '../ui';

/* ---------- six mergeable column kinds ---------- */

const KINDS: { name: string; tag: string; how: string; code: string }[] = [
  {
    name: 'Value (LWW)',
    tag: 'Newest wins',
    how: 'The latest edit wins for that single column, resolved by causal timestamp so you never lose to a value you were already looking at.',
    code: `#[derive(Table, Clone)]
struct Page {
    #[key]
    id: Id<Page>,
    #[merge]
    title: String, // LWW merge
}`,
  },
  {
    name: 'Counter',
    tag: 'Additive sum',
    how: 'Every increment and decrement combines cleanly across online and offline clients without row-version conflicts.',
    code: `#[merge(count)]
likes: i64,

// Safe across concurrent devices:
page.likes += 1;
tx.save(&page).await?;`,
  },
  {
    name: 'Set',
    tag: 'Observed-remove',
    how: 'Concurrent additions both stay. Removing an item deletes only what you had observed, so a teammate adding a tag at the same moment never loses it.',
    code: `#[merge]
tags: Set<String>,

// Ann adds "bug", Bob adds "vip"
// Result keeps both tags cleanly`,
  },
  {
    name: 'List',
    tag: 'Stable order',
    how: 'Items keep their identity through inserts, edits, and moves. If two people reorder the same card, the newest move wins and it never duplicates.',
    code: `#[merge]
blocks: List<Block>,

// Item diffs with stable IDs
// Zero duplicates on moves`,
  },
  {
    name: 'Map',
    tag: 'Per-key merge',
    how: 'Every nested key merges independently at any depth. Schema-typed map entries stay whole when one person ticks a box while another deletes.',
    code: `#[merge]
prefs: Map<String, Value>,

// Ann sets prefs["theme"] = "dark"
// Bob sets prefs["tz"] = "UTC"`,
  },
  {
    name: 'RichText',
    tag: 'Shared docs',
    how: 'Character-by-character collaborative text with formatting inside a normal table column, queried and permission-checked alongside every other column.',
    code: `#[merge]
body: RichText,

// Live shared text + presence
// Stored in the same row & WAL`,
  },
];

export function MergeTypesChapter() {
  const [picked, setPicked] = useState(0);
  const kind = KINDS[picked];
  const picture: Picture = {
    view: { seed: 82, x: 0.44, rx: 0.4, y: 0.52, ry: 0.4 },
    sheets: [
      ...pile(4, (i) => ({ c: TEAL[i] }), 0.34),
      ...KINDS.map((_, i) => ({
        id: 20 + i,
        t: 0.44 + i * 0.08,
        c: i === picked ? SUN[1] : RAMP[(i + 2) % RAMP.length],
        ...(i === picked ? { x: 0.26, y: 0.08, lift: 0.16 } : { outline: true }),
      })),
    ],
    caption: `${kind.name}: converged on the server so every device sees the exact same result.`,
  };

  return (
    <Chapter
      id="types"
      picture={picture}
      title={
        <>
          <span>Six mergeable column types.</span> Mix them right next to strict ACID columns.
        </>
      }
    >
      <div className="two">
        <Options
          label="Mergeable column kinds"
          options={KINDS.map((k) => ({ name: k.name, note: k.tag, tone: 'mu' }))}
          value={picked}
          onPick={setPicked}
        />
        <div className="flu">
          <Code label="Mergeable column in Rust" lang="rust" text={kind.code} />
          <p className="nt" role="status">
            {kind.how}
          </p>
        </div>
      </div>
      <Cells
        cells={[
          [
            'table-2',
            'Still an ordinary table',
            'Merged values sit in the row immediately for queries, indexes, links, live subscriptions, totals, and access rules.',
          ],
          [
            'rotate-ccw',
            'Enable live with zero rewrite',
            'Switch an existing column to #[merge] while running. Current values become the baseline edit automatically.',
          ],
        ]}
      />
    </Chapter>
  );
}

/* ---------- mixing strict and merging columns ---------- */

const MIX_MODES = ['Ann edits title + Bob edits owner', 'Ann offline + Bob edits same page'] as const;
const MIX_ROWS: Record<number, [col: string, kind: string, outcome: string, tone: 'k' | 'mu'][]> = {
  0: [
    ['title', '#[merge]', 'Merged cleanly (no clash)', 'k'],
    ['likes', '#[merge(count)]', 'Both +1 edits combined', 'k'],
    ['owner', 'Strict column', 'Row version untouched by merge', 'k'],
    ['status', 'Strict column', 'Standard optimistic check kept', 'mu'],
  ],
  1: [
    ['body', '#[merge] RichText', 'Character edits merged in order', 'k'],
    ['tags', '#[merge] Set', 'Both added tags kept', 'k'],
    ['price', 'Strict Decimal<2>', 'Refused if stale (protects ledger)', 'mu'],
    ['audit log', 'Core WAL', 'Both winning & losing edits kept', 'k'],
  ],
};

export function MixChapter() {
  const [mode, setMode] = useState(0);
  const picture: Picture = {
    view: { seed: 83 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i + 1] }), 0.48),
      { id: 30, t: 0.6, c: SUN[mode] },
      { id: 31, t: 0.72, c: TEAL[5] },
    ],
    caption: 'Strict financial columns keep full conflict checks right next to collaborative fields.',
  };

  return (
    <Chapter
      id="mix"
      picture={picture}
      title={
        <>
          <span>One row holds both worlds.</span> Collaborative text next to strict ledger columns.
        </>
      }
    >
      <div className="win fg">
        <Segmented
          className="flat"
          label="Mixed column scenario"
          options={[...MIX_MODES]}
          value={mode}
          onPick={setMode}
        />
        <table>
          <thead>
            <tr>
              <th>Column</th>
              <th>Mode</th>
              <th>Result</th>
            </tr>
          </thead>
          <tbody>
            {MIX_ROWS[mode].map(([col, kind, outcome, tone]) => (
              <tr key={col}>
                <td className="pl">
                  <code>{col}</code>
                </td>
                <td className="mu">{kind}</td>
                <td className={tone}>{outcome}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </Chapter>
  );
}

/* ---------- offline-proof edge cases ---------- */

const OFFLINE_CASES: { name: string; tag: string; tone: Tone; why: string }[] = [
  {
    name: 'Restored phone or copied browser profile',
    tag: 'Idempotent',
    tone: 'k',
    why: 'Every offline transaction carries a permanent random identity. Resending after a backup restore or crash never counts a counter edit twice.',
  },
  {
    name: 'Device clock set 3 hours ahead',
    tag: 'Clamped',
    tone: 'a',
    why: 'Clients track elapsed time with a monotonic clock and the server rejects future timestamps, so a misconfigured phone never steals last-write-wins for hours.',
  },
  {
    name: 'Offline edit breaks a check or access rule',
    tag: 'Verified on arrival',
    tone: 'n',
    why: 'Every arriving edit passes its author’s column rules, bounds, and link checks whether it wins or loses, so no unauthorized edit can hide until an undo.',
  },
  {
    name: '50 people editing one hot page at once',
    tag: 'Per-row queue',
    tone: 'k',
    why: 'Hot merging rows prepare edits in an ordered per-row line on caller threads so nobody is rejected for contention and the commit thread stays unblocked.',
  },
];

export function OfflineChapter() {
  const [picked, setPicked] = useState(0);
  const item = OFFLINE_CASES[picked];
  const picture: Picture = {
    view: { seed: 84 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i] }), 0.46),
      ...OFFLINE_CASES.map((_, i) => ({
        id: 40 + i,
        t: 0.56 + i * 0.08,
        c: i === 2 ? RED[3] : SUN[i % SUN.length],
        outline: i !== picked,
      })),
    ],
    caption: 'Server-side convergence keeps every client on one consistent state.',
  };

  return (
    <Chapter
      id="offline"
      picture={picture}
      title={
        <>
          <span>Built for real offline devices.</span> Bad clocks, retries, and rules handled
          cleanly.
        </>
      }
    >
      <div className="win">
        <Options
          label="Offline scenarios"
          options={OFFLINE_CASES.map((c) => ({ name: c.name, note: c.tag, tone: c.tone }))}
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

/* ---------- safe agents and undo on CRDT rows ---------- */

export function AgentMergeChapter() {
  const picture: Picture = {
    view: { seed: 85 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i + 1] }), 0.48),
      { id: 50, t: 0.6, c: RED[2], outline: true, x: 0.24, y: 0.1 },
      { id: 51, t: 0.72, c: SUN[1] },
    ],
    caption: 'Undo removes the agent’s edit and restores the winning human value beneath it.',
  };

  return (
    <Chapter
      id="agents"
      picture={picture}
      title={
        <>
          <span>AI agents play nicely with humans</span> on collaborative rows too.
        </>
      }
    >
      <Cells
        cells={[
          [
            'pencil-line',
            'Additive by default, strict on deletes',
            'Agents may append to sets, lists, counters, and text freely. Removing or replacing an item fails if a human edited that item or paragraph since.',
          ],
          [
            'undo-2',
            'Selective undo restores losing human edits',
            'Because losing edits stay recorded in the log, undoing an agent run automatically surfaces the newest human edit underneath it.',
          ],
        ]}
      />
    </Chapter>
  );
}
