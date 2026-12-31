'use client';

import { useState } from 'react';
import { RAMP, RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { Cells, Code, Options, Segmented, type Tone } from '../ui';

/* ---------- mix RBAC, ReBAC, ABAC, MAC, quotas & approvals ---------- */

const MODELS: { name: string; tag: string; code: string; why: string }[] = [
  {
    name: 'Roles & inheritance',
    tag: 'RBAC',
    code: `role engineer {
  asset.read, asset.update
}
role manager includes engineer {
  asset.delete
  may give engineer
}`,
    why: 'Define schema roles, global support roles, and customer-created custom roles constrained by what administrators may give.',
  },
  {
    name: 'Relationships & shares',
    tag: 'ReBAC',
    code: `table asset {
  belongs to site
  share owner > editor > viewer
    with person, team
  viewer also from site
  allow read
    when can(read) or viewer
}`,
    why: 'Inherit access dynamically across folders, projects, and nested teams (up to 32 links deep with cycle refusal). Moving a folder updates access instantly.',
  },
  {
    name: 'Attributes & column rules',
    tag: 'ABAC',
    code: `table asset {
  allow update of tags when viewer
  require user.site == site
    except support
  require set price
    when can("asset.price")
}`,
    why: 'Combine row conditions with column-level write guards. require rules hold across every role and share, and closed tables leak nothing by default.',
  },
  {
    name: 'Clearance, consent & 2FA',
    tag: 'MAC / PBAC',
    code: `table patient_note {
  level secret
  label medical
  require purpose == "treatment"
  require login.second_factor
    within 15 minutes
}`,
    why: 'Enforce mandatory clearance levels, stated data-access purposes, patient consent rows, and fresh second-factor step-up checks in the database.',
  },
  {
    name: 'Quotas, walls & four-eyes',
    tag: 'Usage & quorum',
    code: `table payment {
  limit 200 different patient
    per person per day
  require set status "paid"
    approved by 2
    with "payment.approve"
    when amount > 10000
}`,
    why: 'Prevent bulk scraping with commit-path distinct-row quotas, enforce conflict-of-interest walls, and require multi-human approval above spend thresholds.',
  },
];

export function ModelsChapter() {
  const [picked, setPicked] = useState(0);
  const model = MODELS[picked];
  const picture: Picture = {
    view: { seed: 112, x: 0.44, rx: 0.4, y: 0.52, ry: 0.4 },
    sheets: [
      ...pile(4, (i) => ({ c: TEAL[i] }), 0.34),
      ...MODELS.map((_, i) => ({
        id: 20 + i,
        t: 0.46 + i * 0.09,
        c: i === picked ? SUN[1] : RAMP[(i + 1) % RAMP.length],
        ...(i === picked ? { x: 0.26, y: 0.08, lift: 0.16 } : { outline: true }),
      })),
    ],
    caption: `${model.name}: compiled straight into every query plan, search, and live stream.`,
  };

  return (
    <Chapter
      id="models"
      picture={picture}
      title={
        <>
          <span>Mix every access model in one file.</span> Zero separate policy engine to sync.
        </>
      }
    >
      <div className="two">
        <Options
          label="Access models"
          options={MODELS.map((m) => ({ name: m.name, note: m.tag, tone: 'mu' }))}
          value={picked}
          onPick={setPicked}
        />
        <div className="flu">
          <Code label="Access rules in .lotaki" lang="rules" text={model.code} />
          <p className="nt" role="status">
            {model.why}
          </p>
        </div>
      </div>
    </Chapter>
  );
}

/* ---------- explainability & three-valued logic ---------- */

const DIAGNOSTICS: { name: string; result: string; tone: Tone; code: string; note: string }[] = [
  {
    name: 'Ask why someone was denied',
    result: 'why()',
    tone: 'k',
    code: `as_mia.why(
    bob.id,
    Asset::CAN.update,
    &asset,
).await?;
// "No. Bob can read this asset;
//  editing needs asset.update."`,
    note: 'Returns a plain-English reason for any user or admin without leaking hidden rows to unauthorized callers.',
  },
  {
    name: 'Preview a role change first',
    result: 'try()',
    tone: 'a',
    code: `// Dry-run before removing a role
// Lists every person & team who
// gains or loses access cleanly`,
    note: 'Simulate adding or revoking a role, share, or require rule before saving so admins never accidentally lock out a team.',
  },
  {
    name: 'Three-valued safety (unknown)',
    result: 'Fail closed',
    tone: 'n',
    code: `// Missing fact or erased value
// => unknown
// not unknown => still unknown
// Unknown never opens access`,
    note: 'If a link chain exceeds 32 hops, a value is erased, or a fact is missing, Lotaki evaluates to unknown and fails closed even inside negations.',
  },
  {
    name: 'Scope a single task or key',
    result: 'only() + until()',
    tone: 'k',
    code: `let job = acme.as_person(ann.id)
    .only([Asset::CAN.read])
    .until(six_o_clock);`,
    note: 'Attenuate any user session, API key, share link, or agent run down to a strict subset of rights with an automatic expiry.',
  },
];

export function ExplainChapter() {
  const [picked, setPicked] = useState(0);
  const item = DIAGNOSTICS[picked];
  const picture: Picture = {
    view: { seed: 113 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i + 1] }), 0.46),
      {
        id: 30,
        t: 0.62,
        c: item.tone === 'n' ? RED[3] : SUN[1],
        outline: item.tone === 'n',
      },
    ],
    caption: `${item.name}: inspectable, fail-closed authorization built into the API.`,
  };

  return (
    <Chapter
      id="explain"
      picture={picture}
      title={
        <>
          <span>Debug access in one call.</span> Fail closed when facts are missing.
        </>
      }
    >
      <div className="two">
        <Options
          label="Permission diagnostics"
          options={DIAGNOSTICS.map((d) => ({ name: d.name, note: d.result, tone: d.tone }))}
          value={picked}
          onPick={setPicked}
        />
        <div className="flu">
          <Code label="Permission check in Rust" lang="rust" text={item.code} />
          <p className="nt" role="status">
            {item.note}
          </p>
        </div>
      </div>
    </Chapter>
  );
}

/* ---------- masking, aggregates-only & no self-escalation ---------- */

const GUARD_TABS = ['Column masking', 'Totals-only analytics', 'No self-escalation'] as const;
const GUARD_ITEMS: { code: string; lang: 'rules' | 'rust'; note: string }[] = [
  {
    lang: 'rules',
    code: `table customer {
  show card_number as last(4)
    unless can("customer.card")
}`,
    note: 'Masked values return a distinct masked type (such as **** 4321) so application forms can never accidentally overwrite the real card number.',
  },
  {
    lang: 'rules',
    code: `// Privacy-preserving aggregates
// Requires >= 10 distinct people
// Refuses min/max & single-person
// dominance automatically`,
    note: 'Let analysts query department averages without exposing individual salaries or allowing single-person re-identification.',
  },
  {
    lang: 'rust',
    code: `// Using and giving are separate
// Nobody can grant their own role,
// join a team to inherit it, or
// approve their own payment`,
    note: 'Separation-of-duty rules execute in the commit layer, blocking self-grants and tracking real humans across delegated or support sessions.',
  },
];

export function MaskingChapter() {
  const [tab, setTab] = useState(0);
  const item = GUARD_ITEMS[tab];
  const picture: Picture = {
    view: { seed: 114 },
    sheets: [
      ...pile(4, (i) => ({ c: TEAL[i] }), 0.4),
      ...[0, 1, 2].map((i) => ({
        id: 40 + i,
        t: 0.52 + i * 0.1,
        c: SUN[i],
        outline: i !== tab,
      })),
    ],
    caption: 'Dynamic rules update live without deploying new application code.',
  };

  return (
    <Chapter
      id="masking"
      picture={picture}
      title={
        <>
          <span>Masking, totals-only, and anti-escalation</span> enforced at commit time.
        </>
      }
    >
      <div className="win">
        <Segmented
          className="flat tri"
          label="Advanced permission guard"
          options={[...GUARD_TABS]}
          value={tab}
          onPick={setTab}
        />
        <Code
          label="Advanced permission rule"
          lang={item.lang}
          text={item.code}
          style={{ padding: '20px 22px' }}
        />
        <p className="nt" role="status">
          {item.note}
        </p>
      </div>
      <Cells
        cells={[
          [
            'users',
            'Custom roles per customer',
            'Let enterprise tenants create their own roles and narrow require rules at runtime without ever widening your schema bounds.',
          ],
          [
            'clock',
            'Just-in-time & delegation',
            'Grant time-bounded access requests or cover for a teammate on leave while keeping both humans’ walls and quotas enforced.',
          ],
        ]}
      />
    </Chapter>
  );
}
