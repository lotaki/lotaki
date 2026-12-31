'use client';

import { useState } from 'react';
import { Icon } from '../icon';
import { RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { Cells, Code, Options, Segmented, type Tone } from '../ui';

/* ---------- multi-tenant isolation ---------- */

const ISOLATION: {
  name: string;
  result: string;
  tone: Tone;
  why: string;
  caption: string;
  blocked: boolean;
}[] = [
  {
    name: 'Query another customer by row ID',
    result: 'Blocked',
    tone: 'n',
    why: 'Every key in the storage engine carries a tenant prefix derived from the authenticated session. Cross-tenant reads cannot form a valid key range.',
    caption: 'The request stops at the tenant boundary.',
    blocked: true,
  },
  {
    name: 'Search text and vectors across tenants',
    result: 'Scoped',
    tone: 'k',
    why: 'Full-text indexes, vector recall, and graph walks partition by tenant before scoring, so another customer can never leak into relevance rankings.',
    caption: 'Only Acme sheets enter the search.',
    blocked: false,
  },
  {
    name: 'Noisy tenant spikes writes by 50x',
    result: 'Contained',
    tone: 'a',
    why: 'Per-tenant memory budgets, rate quotas, and separate write lanes keep one customer from starving everybody else on the box.',
    caption: 'Other tenants stay steady in their own lane.',
    blocked: false,
  },
  {
    name: 'Restore one tenant to Tuesday 09:00',
    result: 'Isolated',
    tone: 'k',
    why: 'Streamed backups track per-tenant encryption keys and log offsets, so you recover one customer without touching any other tenant.',
    caption: 'One tenant restores cleanly on its own.',
    blocked: false,
  },
];

export function IsolationChapter() {
  const [picked, setPicked] = useState(0);
  const item = ISOLATION[picked];
  const picture: Picture = {
    view: { seed: 62, x: 0.42, rx: 0.39, y: 0.53, ry: 0.38 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i] }), 0.44),
      {
        id: 20,
        t: 0.58,
        c: item.blocked ? RED[3] : SUN[1],
        outline: item.blocked,
        x: item.blocked ? 0.42 : 0.08,
        y: item.blocked ? 0.16 : 0.06,
      },
    ],
    caption: item.caption,
  };
  return (
    <Chapter
      id="isolation"
      picture={picture}
      title={
        <>
          <span>Isolated by key prefix,</span> never by a forgotten <code>WHERE</code> clause.
        </>
      }
    >
      <div className="two">
        <Options
          label="Isolation checks"
          options={ISOLATION.map((i) => ({ name: i.name, note: i.result, tone: i.tone }))}
          value={picked}
          onPick={setPicked}
        />
        <div className="flu">
          <Code
            label="Tenant-scoped handle in Rust"
            lang="rust"
            text={`let acme = db
    .tenant("acme")
    .as_person(session.user_id);

acme.from::<Invoice>().all().await?;`}
          />
          <p className="nt" role="status">
            {item.why}
          </p>
        </div>
      </div>
      <Cells
        cells={[
          [
            'key-round',
            'Per-tenant encryption keys',
            'Sealed columns encrypt under the tenant key, keeping backups and disk blocks cryptographically separated.',
          ],
          [
            'shield-check',
            'Verified at compile time',
            'Every query handle is bound to a tenant before it can execute, so unscoped queries do not compile.',
          ],
        ]}
      />
    </Chapter>
  );
}

/* ---------- row and column rules ---------- */

type Viewer = {
  name: string;
  note: string;
  rows: [ticket: string, team: string, email: string, visible: boolean][];
};

const VIEWERS: Viewer[] = [
  {
    name: 'Mika (Support)',
    note: 'Sees Support team tickets. Customer email stays visible to support staff.',
    rows: [
      ['1042', 'Support', 'alex@acme.io', true],
      ['1041', 'Support', 'sam@acme.io', true],
      ['1038', 'Finance', 'Hidden by rule', false],
    ],
  },
  {
    name: 'Triage agent',
    note: 'Inherits Mika’s team scope, while schema column rules hide customer emails from models.',
    rows: [
      ['1042', 'Support', 'Hidden', true],
      ['1041', 'Support', 'Hidden', true],
      ['1038', 'Finance', 'Hidden by rule', false],
    ],
  },
  {
    name: 'Billing admin',
    note: 'Sees Finance tickets and billing contacts. Support-only tickets remain filtered out.',
    rows: [
      ['1038', 'Finance', 'ap@acme.io', true],
      ['1035', 'Finance', 'pay@quiet.org', true],
    ],
  },
];

export function RulesChapter() {
  const [viewerIndex, setViewerIndex] = useState(1);
  const viewer = VIEWERS[viewerIndex];
  const picture: Picture = {
    view: { seed: 63 },
    sheets: pile(
      6,
      (i) => ({
        c: i < 4 ? TEAL[i + 1] : SUN[i - 4],
        outline: viewerIndex === 1 && i >= 4,
      }),
      0.66,
    ),
    caption:
      viewerIndex === 1
        ? 'Outlines mark columns hidden before the row leaves the engine.'
        : 'Every row passes schema access rules before reaching the caller.',
  };
  return (
    <Chapter
      id="rules"
      picture={picture}
      title={
        <>
          <span>Row and column rules in the schema.</span> Enforced across queries, search, and live
          streams.
        </>
      }
    >
      <div className="win fg">
        <Segmented
          className="flat tri"
          label="Who is asking"
          options={VIEWERS.map((v) => v.name)}
          value={viewerIndex}
          onPick={setViewerIndex}
        />
        <table>
          <thead>
            <tr>
              <th>Ticket</th>
              <th>Team</th>
              <th>Customer email</th>
            </tr>
          </thead>
          <tbody>
            {viewer.rows.map(([ticket, team, email, visible]) => (
              <tr key={ticket}>
                <td>{ticket}</td>
                <td>{team}</td>
                <td className={visible ? 'c' : 'mu'}>{email}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <p className="nt" role="status">
          {viewer.note}
        </p>
      </div>
      <Cells
        cells={[
          [
            'lock',
            'No self-escalation',
            'Role grants enforce separation-of-duty walls and block self-granting at the commit layer.',
          ],
          [
            'eye',
            'Time travel respects today',
            'Hiding a row or revoking a role immediately blocks access to historical versions too.',
          ],
        ]}
      />
    </Chapter>
  );
}

/* ---------- cryptographic erasure ---------- */

const PERSONAL_FIELDS = [
  ['Name', 'Alex Rivera'],
  ['Email', 'alex@acme.io'],
  ['Phone', '415-555-0142'],
  ['Ticket 1042', 'Paid twice'],
];

export function ErasureChapter() {
  const [erased, setErased] = useState(false);
  const picture: Picture = {
    view: { seed: 64 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i] }), 0.48),
      ...[0, 1, 2].map((i) => ({
        id: 20 + i,
        t: 0.56 + i * 0.08,
        c: erased ? RED[3] : SUN[i],
        outline: erased,
      })),
    ],
    caption: erased
      ? 'The person key is destroyed, so every personal value turns into unreadable ciphertext.'
      : 'Personal columns are sealed under Alex Rivera’s dedicated encryption key.',
  };
  return (
    <Chapter
      id="erasure"
      picture={picture}
      title={
        <>
          <span>Cryptographic GDPR erasure.</span> Destroy one key to wipe live rows and old
          backups.
        </>
      }
    >
      <div className="win fg">
        <p className="ln">
          <span className="mu">Subject:</span> Alex Rivera <span className="mu">(person_881)</span>
        </p>
        <table>
          <thead>
            <tr>
              <th>Field</th>
              <th>Live store</th>
              <th>Old backups</th>
            </tr>
          </thead>
          <tbody>
            {PERSONAL_FIELDS.map(([field, value], i) => {
              const personal = i < 3;
              return (
                <tr key={field}>
                  <td className="pl">{field}</td>
                  <td className={erased && personal ? 'mu' : undefined}>
                    {erased && personal ? 'Erased' : value}
                  </td>
                  <td className={erased && personal ? 'k' : 'mu'}>
                    {erased && personal ? 'Unreadable' : personal ? 'Key sealed' : 'Kept'}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
        <div className="ft">
          <p role="status">
            {erased
              ? 'Receipt #ER-4092 issued. Person key destroyed; last key backup expires 12 January.'
              : 'All three #[personal] columns use Alex’s key. Business ledger rows stay intact.'}
          </p>
          <button className="btn" type="button" onClick={() => setErased(!erased)}>
            <Icon name={erased ? 'rotate-ccw' : 'trash-2'} />
            {erased ? 'Restore sample' : 'Erase person'}
          </button>
        </div>
      </div>
      <p className="mu">
        You mark personal fields once with <code>#[personal]</code>. Lotaki handles key wrapping,
        index scrubbing, and erasure receipts automatically.
      </p>
    </Chapter>
  );
}

/* ---------- immutable access log ---------- */

const EVENTS: {
  time: string;
  actor: string;
  action: string;
  outcome: 'Allowed' | 'Denied';
}[] = [
  { time: '14:12:04', actor: 'Mika', action: 'read ticket 1042', outcome: 'Allowed' },
  { time: '14:12:09', actor: 'triage (for Mika)', action: 'read customer.email', outcome: 'Denied' },
  { time: '14:12:18', actor: 'closer (for Jo)', action: 'propose 3 refunds', outcome: 'Allowed' },
  { time: '14:13:02', actor: 'closer (for Jo)', action: 'update 5,000 invoices', outcome: 'Denied' },
];

export function AuditChapter() {
  const [onlyDenied, setOnlyDenied] = useState(0);
  const shown = onlyDenied ? EVENTS.filter((e) => e.outcome === 'Denied') : EVENTS;
  const picture: Picture = {
    view: { seed: 65 },
    sheets: EVENTS.map((e, i) => ({
      id: i,
      t: 0.14 + i * 0.16,
      c: e.outcome === 'Denied' ? RED[3] : TEAL[i + 2],
      outline: Boolean(onlyDenied) && e.outcome !== 'Denied',
    })),
    caption: onlyDenied
      ? 'Only blocked requests stay highlighted in the log.'
      : 'Every allowed and blocked access check lands in the same tamper-evident trail.',
  };
  return (
    <Chapter
      id="audit"
      picture={picture}
      title={
        <>
          <span>One audit log for humans and agents.</span> Every allowed and blocked check on
          record.
        </>
      }
    >
      <div className="win fg">
        <Segmented
          className="flat"
          label="Audit filter"
          options={['All events', 'Denied only']}
          value={onlyDenied}
          onPick={setOnlyDenied}
        />
        <table>
          <thead>
            <tr>
              <th>Actor</th>
              <th>Action</th>
              <th>Result</th>
            </tr>
          </thead>
          <tbody>
            {shown.map((e) => (
              <tr key={`${e.time}-${e.action}`}>
                <td className="pl">{e.actor}</td>
                <td>{e.action}</td>
                <td className={e.outcome === 'Denied' ? 'r' : 'k'}>{e.outcome}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="mu">
        Inspect why any request succeeded or failed with <code>why</code>, <code>who_can</code>, and{' '}
        <code>try</code> right from your code or Lotaki Studio.
      </p>
    </Chapter>
  );
}
