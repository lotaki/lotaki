'use client';

import { useState } from 'react';
import { RAMP, RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { Cells, Code, Options, Segmented, type Tone } from '../ui';

/* ---------- sign-in methods ---------- */

const METHODS: { name: string; tag: string; tone: Tone; code: string; why: string }[] = [
  {
    name: 'Passkeys & 2FA',
    tag: 'Core auth',
    tone: 'k',
    code: `let db = App::open("./data")
    .plugin(Auth::default())
    .await?;

// Passkeys, TOTP 2FA, magic links
// & step-up prompts built in`,
    why: 'Built on servekit-auth with WebAuthn passkeys, passwords, email links, and second-factor step-up checks that enforce sensitive reads.',
  },
  {
    name: 'OIDC & social sign-in',
    tag: 'OAuth / OIDC',
    tone: 'k',
    code: `// Sessions bind to the person
let acme = db
    .tenant("acme")
    .as_person(session.person_id);`,
    why: 'Connect external identity providers while keeping every session, device list, and tenant membership inside Lotaki with zero webhook sync.',
  },
  {
    name: 'Enterprise SAML & SCIM',
    tag: 'v1.2',
    tone: 'mu',
    code: `// Company SSO & directory sync
// Roles stay in Lotaki core so
// swapping IdPs never drops access`,
    why: 'Enterprise SAML logins and automated directory provisioning land in v1.2 on the exact same sign-in plugin boundary.',
  },
  {
    name: 'Zero-config local dev sign-in',
    tag: 'lotaki dev',
    tone: 'k',
    code: `lotaki dev
# Local HttpOnly session cookie
# Switch any person row locally`,
    why: 'Before you wire an external IdP, lotaki dev serves a local sign-in route so you can test multi-tenant roles and permissions in seconds.',
  },
];

export function MethodsChapter() {
  const [picked, setPicked] = useState(0);
  const item = METHODS[picked];
  const picture: Picture = {
    view: { seed: 102, x: 0.44, rx: 0.4, y: 0.52, ry: 0.4 },
    sheets: [
      ...pile(4, (i) => ({ c: TEAL[i] }), 0.36),
      ...METHODS.map((_, i) => ({
        id: 20 + i,
        t: 0.48 + i * 0.1,
        c: i === picked ? SUN[1] : RAMP[(i + 3) % RAMP.length],
        ...(i === picked ? { x: 0.24, y: 0.08, lift: 0.16 } : { outline: true }),
      })),
    ],
    caption: `${item.name}: accounts, sessions, and tenant memberships stay atomic.`,
  };

  return (
    <Chapter
      id="methods"
      picture={picture}
      title={
        <>
          <span>Accounts, passkeys, and sessions.</span> Stored right beside your tables.
        </>
      }
    >
      <div className="two">
        <Options
          label="Sign-in methods"
          options={METHODS.map((m) => ({ name: m.name, note: m.tag, tone: m.tone }))}
          value={picked}
          onPick={setPicked}
        />
        <div className="flu">
          <Code
            label="Auth configuration"
            lang={picked === 3 ? 'toml' : 'rust'}
            text={item.code}
          />
          <p className="nt" role="status">
            {item.why}
          </p>
        </div>
      </div>
    </Chapter>
  );
}

/* ---------- identity vs authorization split ---------- */

const BOUNDARY_ROWS: [area: string, plugin: string, core: string][] = [
  ['Sign-in & 2FA', 'Verifies person', 'Limits login attempts'],
  ['Session facts', 'Supplies claims', 'Declares trusted claims'],
  ['Tenant roles', 'No access', 'Owns roles & shares'],
  ['Invitations', 'Sends & accepts', 'Checks granter rights'],
  ['Audit log', 'Cannot disable', 'Records every session'],
];

export function BoundaryChapter() {
  const picture: Picture = {
    view: { seed: 103 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i + 1] }), 0.48),
      { id: 30, t: 0.62, c: SUN[1] },
      { id: 31, t: 0.72, c: RED[2], outline: true },
    ],
    caption: 'A login plugin proves who you are. Lotaki core decides what you may touch.',
  };

  return (
    <Chapter
      id="boundary"
      picture={picture}
      title={
        <>
          <span>Identity is pluggable.</span> Authorization stays locked in the core.
        </>
      }
    >
      <div className="win fg">
        <table>
          <thead>
            <tr>
              <th>Responsibility</th>
              <th>lotaki-auth</th>
              <th>Lotaki core</th>
            </tr>
          </thead>
          <tbody>
            {BOUNDARY_ROWS.map(([area, plugin, core]) => (
              <tr key={area}>
                <td className="pl">{area}</td>
                <td className="mu">{plugin}</td>
                <td className="c">{core}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="mu">
        Swap login providers at any time and every user keeps their roles, shares, and audit history
        intact. Sign-in pages always serve directly from the core server, never from third-party
        Studio plugins.
      </p>
    </Chapter>
  );
}

/* ---------- organizations, invitations & support impersonation ---------- */

const ORG_TABS = ['Multi-org & invites', 'Support impersonation', 'Device safety'] as const;
const ORG_DETAILS: { note: string; cells: [title: string, body: string][] }[] = [
  {
    note: 'One installation-wide account can belong to multiple customer tenants without duplicating passwords or passkeys.',
    cells: [
      [
        'Scoped erasure',
        'If one tenant erases Ann, her membership and personal data in that tenant vanish while her other tenant accounts remain intact.',
      ],
      [
        'Re-checked invitations',
        'An invitation waits with its granter’s authority and re-verifies their rights when accepted. If the inviter left, an admin must confirm.',
      ],
    ],
  },
  {
    note: 'Help customers safely without sharing passwords or granting hidden backdoor superuser access.',
    cells: [
      [
        'Both humans logged',
        'Support sign-in records both the support engineer and the customer on every read and write in the customer’s own audit log.',
      ],
      [
        'Strict guardrails',
        'Customers can opt out of support access, and an impersonated session can never grant roles, approve actions, or change sign-in settings.',
      ],
    ],
  },
  {
    note: 'Session lists and login rate limits protect real users without causing denial-of-service lockouts.',
    cells: [
      [
        'Trusted devices stay open',
        'Failed login limits count by source IP and account so remote brute-force attempts never lock out a device that already signed in.',
      ],
      [
        'Built-in Studio views',
        'Optional Studio pages inspect active people, devices, sessions, and pending invitations right inside the single server binary.',
      ],
    ],
  },
];

export function OrgsChapter() {
  const [tab, setTab] = useState(0);
  const detail = ORG_DETAILS[tab];
  const picture: Picture = {
    view: { seed: 104 },
    sheets: [
      ...pile(4, (i) => ({ c: TEAL[i] }), 0.4),
      ...[0, 1, 2].map((i) => ({
        id: 40 + i,
        t: 0.52 + i * 0.1,
        c: SUN[i],
        outline: i !== tab,
      })),
    ],
    caption: 'B2B multi-tenant auth primitives built into the engine from day one.',
  };

  return (
    <Chapter
      id="orgs"
      picture={picture}
      title={
        <>
          <span>B2B orgs, invitations, and support access</span> without bolted-on auth glue.
        </>
      }
    >
      <div className="win">
        <Segmented
          className="flat tri"
          label="Org auth capabilities"
          options={[...ORG_TABS]}
          value={tab}
          onPick={setTab}
        />
        <p className="nt" role="status">
          {detail.note}
        </p>
      </div>
      <Cells
        cells={[
          ['users', detail.cells[0][0], detail.cells[0][1]],
          ['shield-check', detail.cells[1][0], detail.cells[1][1]],
        ]}
      />
    </Chapter>
  );
}
