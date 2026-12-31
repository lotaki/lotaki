'use client';

import { useState, type ReactNode } from 'react';
import { Icon } from '../icon';
import { RAMP, RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { Cells, Code, Options, Segmented, type Tone } from '../ui';

/* ---------- four ways to ask ---------- */

const WAYS = [
  {
    name: 'Typed SDKs',
    where: 'Rust, TS, Python, Go',
    what: 'Schema-generated clients for Rust, TypeScript, Python, and Go catch wrong columns or mismatched IDs before your code runs, with native .live() streams.',
    color: SUN[0],
  },
  {
    name: 'DQL pipelines',
    where: 'Analytics, agents',
    what: 'A composable pipe language with 40+ streaming steps and DTL expressions for hybrid search, time series, graph walks, and safe bulk writes.',
    color: SUN[3],
  },
  {
    name: 'SQL & Postgres wire',
    where: 'BI tools (v1.2)',
    what: 'Standard SQL reads and writes plus Postgres wire protocol support so Metabase, Grafana, Tableau, and psql plug directly into Lotaki.',
    color: RED[1],
  },
  {
    name: 'JSON over HTTP',
    where: 'Any language',
    what: 'The exact same query plan as a JSON document for scripts, edge workers, and any language without a dedicated SDK.',
    color: '#33306b',
  },
];
const SQL = 2;

export function WaysChapter() {
  const [way, setWay] = useState(0);
  const picture: Picture = {
    view: { seed: 22 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i + 1] }), 0.4),
      ...WAYS.map((w, i) => ({
        id: 9 + i,
        t: 0.5 + i * 0.09,
        c: w.color,
        outline: i !== way || i === SQL,
      })).sort((a, b) => +b.outline - +a.outline),
    ],
    caption:
      way === SQL
        ? 'SQL and Postgres wire compatibility arrive in v1.2, compiling to the exact same plan.'
        : 'Whichever interface you choose, it compiles to the exact same checked query plan.',
  };
  return (
    <Chapter
      id="ways"
      picture={picture}
      title={
        <>
          <span>Four interfaces. One checked plan.</span> Apps, BI tools, and agents obey the same
          rules.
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
            {['Tenant isolation', 'Row & column rules', 'Row & time limits', 'Live subscriptions'].map(
              (name) => (
                <li key={name}>
                  <Icon name="check" />
                  {name}
                </li>
              ),
            )}
          </ul>
        </div>
      </div>
      <p className="mu">
        Every language lowers into one checked internal plan before touching storage, so no client
        or dialect can bypass a tenant boundary or permission rule.
      </p>
    </Chapter>
  );
}

/* ---------- what DQL pipelines do and their use cases ---------- */

const PIPELINES: {
  name: string;
  useCase: string;
  code: string;
  why: string;
}[] = [
  {
    name: 'Hybrid search & triage',
    useCase: 'Support & RAG',
    code: `<b>source</b> ticket
| <b>where</b> status == "open"
| <b>match</b> text for $q as text_score
| <b>near</b> embedding to $vec as vec_score
| <b>with</b> customer
| <b>sort</b> text_score desc
| <b>limit</b> 10`,
    why: 'Combines structured filters, full-text search, vector similarity, and customer joins in one streaming pass with zero external sync.',
  },
  {
    name: 'Time-series SLA rollups',
    useCase: 'Observability',
    code: `<b>source</b> events
| <b>where</b> level == "ERROR"
| <b>timeBucket</b> ts every "15m"
| <b>groupBy</b> host
| <b>aggregate</b> count(*) as errors,
    percentile(latency, 95) as p95
| <b>sort</b> p95 desc`,
    why: 'Buckets raw events and computes exact p95 latencies inside Lotaki using streaming aggregations that spill to disk on huge tables.',
  },
  {
    name: 'Point-in-time audits',
    useCase: 'Finance & ledger',
    code: `<b>source</b> invoice
| <b>asOf</b> $quarter_end
| <b>where</b> \`balance > 0\`
| <b>groupBy</b> region
| <b>aggregate</b> sum(balance) as owed`,
    why: 'Replays an entire analytical pipeline against an exact historical timestamp, with type-checked DTL expressions inside backticks.',
  },
  {
    name: 'Graph blast radius',
    useCase: 'Dependencies',
    code: `<b>walk</b> depends_on from service($id)
| <b>where</b> env == "prod"
| <b>with</b> owner
| <b>window</b> rank() over (
    partition by tier
    order by risk desc
  )`,
    why: 'Traverses bidirectional relationships, attaches owning teams, and ranks downstream impact in one composable pipeline.',
  },
];

export function PipelinesChapter() {
  const [picked, setPicked] = useState(0);
  const pipe = PIPELINES[picked];
  const picture: Picture = {
    view: { seed: 26, x: 0.44, rx: 0.4, y: 0.52, ry: 0.4 },
    sheets: [
      ...pile(4, (i) => ({ c: TEAL[i + 1] }), 0.36),
      ...PIPELINES.map((_, i) => ({
        id: 20 + i,
        t: 0.48 + i * 0.1,
        c: i === picked ? SUN[1] : RAMP[(i + 4) % RAMP.length],
        ...(i === picked ? { x: 0.28, y: 0.08, lift: 0.18 } : { outline: true }),
      })),
    ],
    caption: `${pipe.name}: steps execute strictly in order, streaming with no row cap.`,
  };

  return (
    <Chapter
      id="pipelines"
      picture={picture}
      title={
        <>
          <span>Pipelines turn queries into data workflows.</span> 40+ streaming steps with DTL built
          in.
        </>
      }
    >
      <div className="two">
        <Options
          label="Pipeline use cases"
          options={PIPELINES.map((p) => ({ name: p.name, note: p.useCase, tone: 'mu' }))}
          value={picked}
          onPick={setPicked}
        />
        <div className="flu">
          <Code label="A DQL pipeline" text={pipe.code} />
          <p className="nt" role="status">
            {pipe.why}
          </p>
        </div>
      </div>
      <Cells
        cells={[
          [
            'columns-3',
            'Streaming, no 100k row cap',
            'Steps stream row by row and spill large sorts or groups to disk, so analytical pipelines run cleanly over millions of rows.',
          ],
          [
            'braces',
            '224+ DTL functions, type-checked',
            'Write backtick expressions for math, exact decimals, regex, JSON, and stats. Lotaki validates column types before running.',
          ],
        ]}
      />
    </Chapter>
  );
}

/* ---------- server functions in TypeScript & Python ---------- */

const FN_LANGS = ['TypeScript', 'Python'] as const;
const FN_KINDS = ['action (ACID tx)', 'procedure (External APIs)'] as const;

const FN_CODE: Record<string, { code: string; note: string }> = {
  '0-0': {
    code: `import { <b>action</b> } from "@lotaki/server";

export const finish = <b>action</b>({
  writes: { task: ["status"] },
  run: async (tx, { id }) => {
    const t = await tx.task.load(id);
    if (t.status === "done") return false;
    await tx.task.save(t, { status: "done" });
    return true;
  },
});`,
    note: 'An action runs inside one ACID transaction, retries cleanly on conflict, declares exact written columns in your schema, and supports dry-run previews.',
  },
  '1-0': {
    code: `from lotaki import Id, <b>action</b>
from lotaki_app import Task

@<b>action</b>(writes={Task: ["status"]})
async def finish(tx, id: Id[Task]) -> bool:
    t = await tx.task.load(id)
    if t.status == "done":
        return False
    await tx.task.save(t, status="done")
    return True`,
    note: 'Write tables and transactional actions in pure Python with pip install lotaki. No Rust compiler and no Docker required.',
  },
  '0-1': {
    code: `import { <b>procedure</b> } from "@lotaki/server";

export const refund = <b>procedure</b>({
  writes: { invoice: ["status"] },
  run: async (ctx, { id }) => {
    await stripe.refunds.create({ invoice: id });
    await ctx.write((tx) =>
      tx.invoice.overwrite(id, {
        status: "refunded",
      }),
    );
  },
});`,
    note: 'A procedure runs outside calls like Stripe, email, or LLMs once without retrying side effects, commits via idempotent write keys, and asks approval for agents in propose mode.',
  },
  '1-1': {
    code: `from lotaki import Id, <b>procedure</b>
from lotaki_app import Invoice

@<b>procedure</b>(writes={Invoice: ["status"]})
async def refund(ctx, id: Id[Invoice]):
    await stripe.refund(invoice=id)
    await ctx.write(
        lambda tx: tx.invoice.overwrite(
            id, status="refunded"
        )
    )`,
    note: 'Keep existing Python ML, billing, and async libraries right next to Lotaki. Every call inherits the caller’s permissions and never writes undeclared tables.',
  },
};

export function FunctionsChapter() {
  const [lang, setLang] = useState(0);
  const [kind, setKind] = useState(0);
  const entry = FN_CODE[`${lang}-${kind}`];
  const picture: Picture = {
    view: { seed: 27 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i] }), 0.44),
      { id: 30, t: 0.56, c: lang ? SUN[1] : SUN[0] },
      { id: 31, t: 0.68, c: kind ? RED[2] : TEAL[5], ...(kind ? { x: 0.2, y: 0.1 } : {}) },
    ],
    caption: kind
      ? 'Procedures isolate external API calls from retriable database transactions.'
      : 'Actions run inside one atomic transaction with caller-scoped access.',
  };

  return (
    <Chapter
      id="functions"
      picture={picture}
      title={
        <>
          <span>Server functions in TypeScript and Python.</span> No Rust or Docker needed.
        </>
      }
    >
      <div className="win">
        <Segmented
          className="flat"
          label="Function language"
          options={[...FN_LANGS]}
          value={lang}
          onPick={setLang}
        />
        <Segmented
          className="flat"
          label="Function type"
          options={[...FN_KINDS]}
          value={kind}
          onPick={setKind}
        />
        <Code label="Server function" text={entry.code} style={{ padding: '20px 22px' }} />
        <p className="nt" role="status">
          {entry.note}
        </p>
      </div>
      <Cells
        cells={[
          [
            'shield-check',
            'Declared writes & caller rights',
            'Functions run with the caller’s permissions and fail with NotDeclared if code attempts to touch an undeclared column.',
          ],
          [
            'modelcontextprotocol',
            'Callable from apps, jobs & agents',
            'Web clients, background reactors, and MCP agents call the exact same typed actions and procedures by name.',
          ],
        ]}
      />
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
          <span>Unsafe writes stop at the parser.</span> An update without a filter never touches
          production.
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
            'Saved queries default to read-only',
            'A saved query declares whether it may write, so sharing a report or exposing it to an agent never permits accidental mutations.',
          ],
          [
            'shield-check',
            'Compiled query allowlist',
            'In production, restrict the server to accept only the exact queries compiled into your application build.',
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
          <span>Errors that fix themselves.</span> Actionable hints for devs, structured JSON for
          agents.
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
        Every error returns a code, exact span, reason, and fix suggestion. Agents receive the same
        four fields as structured JSON so they can correct a bad query without stopping to ask you.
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
            Add <code>.live()</code> to any query.
          </span>{' '}
          Every screen stays current automatically.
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
          <h3 className="hd">React &amp; Python</h3>
          <Code
            label="A live list in React and Python"
            text={
              '<i>// React</i>\nconst { rows } = <b>useLive</b>(tickets);\n\n<i># Python</i>\nasync for diff in tickets.<b>live</b>(): ...'
            }
          />
        </div>
        <div className="flu">
          <h3 className="hd">After a dropped connection</h3>
          <p className="pd">
            The client sends back a sealed resume token carrying its log position, query hash, and
            access fingerprint. Simple queries catch up cleanly from there, while complex ones send
            a fresh snapshot.
          </p>
        </div>
      </div>
    </Chapter>
  );
}
