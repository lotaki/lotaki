import type { Account, Attempt, Help, Invitation, OtherService, Session, WayKind } from '@lotaki/studio/plugins/auth/share';
import type { Access } from './people-data';

/* Who has an account in the example, what they sign in with, and what happened there lately. */

/** What the example keeps about signing in, for one tenant. */
export type Login = {
  sessions: Session[];
  invitations: Invitation[];
  attempts: Attempt[];
  allowed: boolean;
  helps: Help[];
};

/** Three places nobody has, from the addresses that are kept for examples. */
const [OFFICE, HOME, FAR] = ['192.0.2.14', '198.51.100.23', '203.0.113.42'];

type Known = { with: [WayKind, string][]; factor?: string; at?: string };
const KNOWN: Record<string, Known> = {
  you: { with: [['passkey', 'This computer'], ['passkey', 'Your phone'], ['email', 'A link to your address']], factor: 'A security key' },
  mika: { with: [['passkey', 'MacBook'], ['password', 'A password']], factor: 'An app with codes' },
  jo: { with: [['password', 'A password'], ['email', "A link to Jo's address"]] },
  sam: { with: [['service', 'Google']] },
  priya: { with: [['service', 'Google']], at: 'partner.example' },
  noor: { with: [['passkey', 'Security key']], factor: 'A security key', at: 'hosting.example' },
};
/** The same mix over and over, for a tenant with many people. */
const MIX: Known[] = [
  { with: [['passkey', 'Laptop'], ['email', 'A link by email']], factor: 'An app with codes' },
  { with: [['service', 'Google']] },
  { with: [['password', 'A password']] },
];

/** The person who has an account, in the order they're on People. */
export function accountsOf(tenant: string, { whos, entries }: Access): Omit<Account, 'owes'>[] {
  return whos
    .filter((w) => w.kind === 'person')
    .map(({ id, name }, n) => {
      const known = KNOWN[id] ?? MIX[n % MIX.length];
      const [kind, what] = known.with[0];
      const joined = entries.find((e) => e.who === id)?.by;
      return {
        id,
        name,
        email: `${id}@${known.at ?? `${tenant.toLowerCase()}.example`}`,
        since: joined && KNOWN[id] ? `2023, invited by ${joined}` : '2024',
        ways: known.with.map(([kind, name], i) => ({
          id: `${id}-${i}`,
          kind,
          name,
          ...(kind === 'service' && { service: 'google' }),
          added: i ? 'March 2025' : 'When they joined',
          last: i ? '3 weeks ago' : id === 'you' ? 'Today' : 'Yesterday',
        })),
        ...(known.factor && { factor: known.factor }),
        signIns: [
          { id: 'last', when: 'Today', what: `Signed in with ${kind === 'service' ? what : kind === 'passkey' ? 'a passkey' : 'a password'}`, from: OFFICE, ok: true },
          ...(id === 'jo'
            ? [{ id: 'wrong', when: 'Yesterday', what: '12 wrong passwords', from: FAR, ok: false }]
            : []),
          { id: 'before', when: '4 days ago', what: 'Signed in on a new device', from: HOME, ok: true },
        ],
      };
    });
}

const session = (id: string, who: string, name: string, rest: Partial<Session> = {}): Session => ({
  id,
  who,
  name,
  device: 'Chrome on Windows',
  from: OFFICE,
  how: 'Passkey',
  sure: false,
  last: 'An hour ago',
  until: 'In 30 days',
  ...rest,
});

export function firstLogin(tenant: string, access: Access): Login {
  const yours = session('s-1', 'you', 'You', { device: 'This browser', sure: true, last: 'Now', yours: true });
  const none = { invitations: [], attempts: [], allowed: true, helps: [] };
  if (tenant === 'Umbra')
    return {
      ...none,
      sessions: [
        yours,
        ...access.whos.flatMap((w, n) =>
          w.kind === 'person' && w.id !== 'you' ? [session(`s-${n + 2}`, w.id, w.name, { how: ['Passkey', 'Google', 'Password'][n % 3] })] : [],
        ),
      ],
    };
  if (tenant !== 'Acme') return { ...none, sessions: [yours] };
  return {
    sessions: [
      yours,
      session('s-2', 'you', 'You', { device: 'Safari on your phone', from: HOME, last: 'Yesterday' }),
      session('s-3', 'mika', 'Mika', { device: 'Safari on a Mac', sure: true, last: '4 minutes ago' }),
      session('s-4', 'jo', 'Jo', { device: 'Firefox on Linux', how: 'Password' }),
      session('s-5', 'jo', 'Jo', { device: 'Chrome on Android', from: HOME, how: 'Password', last: '2 days ago' }),
      session('s-6', 'sam', 'Sam', { device: 'Chrome on Windows', how: 'Google', last: '20 minutes ago' }),
      session('s-7', 'sam', 'Sam', { device: 'Firefox on a Mac', from: FAR, how: 'To help', sure: true, last: '2 minutes ago', until: 'In 40 minutes', helper: 'Noor', visit: 'h-1' }),
    ],
    invitations: [
      { id: 'i-1', email: 'lea@acme.example', role: 'support', by: 'Mika', sent: '2 days ago', until: '4 January', state: 'waiting' },
      { id: 'i-2', email: 'tom@acme.example', role: 'auditor', by: 'Robin', sent: '5 days ago', until: '31 December', state: 'confirm' },
      { id: 'i-3', email: 'ines@partner.example', role: 'billing', by: 'Jo', sent: 'Today', until: '5 January', state: 'joining' },
      { id: 'i-4', email: 'sven@acme.example', role: 'support', by: 'You', sent: '3 weeks ago', until: '15 December', state: 'ended' },
      { id: 'i-5', email: 'sam@acme.example', role: 'support_lead', by: 'Mika', sent: 'In March', until: '12 March', state: 'joined' },
    ],
    attempts: [
      { id: 't-1', on: 'Sam', who: 'sam', tries: 6, when: 'Now', state: 'slowed', what: 'The next try from there waits 30 seconds. Sam can carry on.' },
      { id: 't-2', on: FAR, tries: 340, when: 'Today', state: 'stopped', what: 'It tried many addresses, so nothing from there is answered for an hour.' },
      { id: 't-3', on: 'Jo', who: 'jo', tries: 12, when: 'Yesterday', state: 'over', what: "Jo's own two devices still got in, and the account works everywhere again." },
    ],
    allowed: true,
    helps: [
      { id: 'h-1', helper: 'Noor', who: 'sam', name: 'Sam', why: "Sam's list of tickets stays empty.", when: '20 minutes ago', until: 'in 40 minutes', did: ['Read the list of tickets, twice', 'Read the customer Northwind'] },
      { id: 'h-2', helper: 'Noor', who: 'jo', name: 'Jo', why: 'An invoice looked wrong to Jo and right to everybody else.', when: '9 days ago', did: ['Read INV-2264 and its payments', 'Ended it after 6 minutes'] },
    ],
  };
}

const GOOGLE: OtherService = {
  id: 'google',
  name: 'Google',
  address: 'https://accounts.google.com',
  client: 'acme-studio.apps.example',
  on: true,
  used: 0,
  only: 0,
  facts: [
    { name: 'email', about: 'The address, once Google has checked it', trusted: true },
    { name: 'domain', about: 'The company the address belongs to', trusted: false },
  ],
};
const COMPANY: OtherService = {
  id: 'company-login',
  name: 'Company login',
  address: 'https://login.acme.example',
  client: 'lotaki',
  on: true,
  used: 0,
  only: 0,
  facts: [
    { name: 'department', about: 'Where somebody works', trusted: true },
    { name: 'groups', about: 'The groups they are in over there', trusted: false },
  ],
};
/** They count for the whole server, so there's one list of them. */
export const FIRST_SERVICES = [GOOGLE, COMPANY];
