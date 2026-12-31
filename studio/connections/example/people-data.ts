import { ALL_VERBS, dayAfter, type Held, type Role, type Who } from '@lotaki/studio/plugins/people/share';
import { TODAY, type Made } from './rows';
import { rulesOf } from './rules';

/* The people, teams and services of the example, and what the roles in its schema may do. */

/** What somebody was given, by the id of who has it. */
export type Entry = Omit<Held, 'through'> & { who: string };
export type Access = { whos: Omit<Who, 'held'>[]; roles: Role[]; entries: Entry[]; next: number };

/** A limit in the schema that nobody gets past, whatever role they have. Only services don't have to meet it. */
export const LIMIT = {
  permissions: ['refund.insert', 'refund.update'],
  code: 'require login.second_factor within 15 minutes',
  words: 'They need to confirm their second factor, and then it works for 15 minutes.',
};

/** The words the rules use for who may do something, and the role that is. */
const ROLE_FOR: Record<string, string> = {
  'Everyone in support': 'support',
  'Anyone who writes in': 'support',
  'Only billing': 'billing',
  'An admin': 'administrator',
  'Only the app': 'app',
};

function rolesFor(tables: Made[]): Role[] {
  const may: Record<string, string[]> = { support: [], billing: [], administrator: [], app: [] };
  for (const { id } of tables)
    for (const [i, { who, code }] of rulesOf(id).entries())
      if (code) may[ROLE_FOR[who]].push(`${id}.${ALL_VERBS[i]}`);
  return [
    {
      id: 'administrator',
      about: 'Looks after the tenant, and decides who gets in.',
      from: 'schema',
      includes: ['support'],
      may: may.administrator,
      gives: ['administrator', 'billing', 'support_lead', 'support'],
    },
    { id: 'billing', about: 'Writes invoices and books payments.', from: 'schema', may: may.billing },
    {
      id: 'support_lead',
      about: "Answers what agents ask, and brings people into the team.",
      from: 'schema',
      includes: ['support'],
      may: [],
      gives: ['support'],
    },
    { id: 'support', about: 'Answers customers.', from: 'schema', may: may.support },
    { id: 'app', about: 'What the app itself writes down.', from: 'schema', may: may.app },
    {
      id: 'helpdesk',
      about: 'For whoever runs this server, to help you when you ask.',
      from: 'global',
      may: ['ticket.read', 'customer.read'],
    },
    {
      id: 'auditor',
      about: 'Looks at the books and changes nothing.',
      from: 'custom',
      may: ['invoice.read', 'payment.read', 'refund.read'],
    },
  ];
}

const YOU: Omit<Who, 'held'> = { id: 'you', name: 'You', kind: 'person', about: 'Signed in now', teams: [] };
const NORTHWIND = { table: 'customer', key: '14', name: 'Northwind' };

const FIRST = ['Ada', 'Ben', 'Chiara', 'Dov', 'Elif', 'Finn', 'Grace', 'Hugo', 'Ines', 'Jun', 'Kofi', 'Lena'];
const LAST = ['Adler', 'Bauer', 'Costa', 'Dubois', 'Eriksen', 'Ferri', 'Garcia', 'Hansen', 'Ito', 'Jansen'];
/** As many people as a bigger company has. */
const many = LAST.flatMap((last, i) =>
  FIRST.map((first, j) => ({ name: `${first} ${last}`, id: `${first}-${last}`.toLowerCase(), n: i * FIRST.length + j })),
);

export function firstAccess(tenant: string, tables: Made[]): Access {
  const roles = rolesFor(tables);
  const list = (entries: Omit<Entry, 'id'>[]) => entries.map((e, id) => ({ ...e, id }));
  const made = (whos: Access['whos'], entries: Omit<Entry, 'id'>[]) => ({ whos, roles, entries: list(entries), next: entries.length });
  const mine = { who: 'you', role: 'administrator', by: 'Whoever made this tenant' };
  if (tenant !== 'Acme' && tenant !== 'Umbra') return made([YOU], [mine]);
  if (tenant === 'Umbra')
    return made(
      [
        YOU,
        ...many.map(({ id, name, n }) => ({
          id,
          name,
          kind: 'person' as const,
          about: `Here since ${2019 + (n % 7)}`,
          teams: n % 3 ? ['support-team'] : [],
        })),
        { id: 'support-team', name: 'Support team', kind: 'team', about: 'Everyone who answers customers', teams: [] },
      ],
      [
        mine,
        { who: 'support-team', role: 'support', by: 'You' },
        ...many.filter(({ n }) => n % 3 === 0).map(({ id, n }) => ({ who: id, role: n % 2 ? 'auditor' : 'billing', by: 'You' })),
      ],
    );
  return made(
    [
      YOU,
      { id: 'mika', name: 'Mika', kind: 'person', about: 'Here since 2021', teams: ['support-team'] },
      { id: 'jo', name: 'Jo', kind: 'person', about: 'Here since 2022', teams: ['support-team'] },
      { id: 'sam', name: 'Sam', kind: 'person', about: 'Here since March', teams: ['support-team'] },
      { id: 'priya', name: 'Priya', kind: 'person', about: 'Helps out from another company', teams: [] },
      { id: 'noor', name: 'Noor', kind: 'person', about: 'Works for whoever runs this server', teams: [], outside: true },
      { id: 'support-team', name: 'Support team', kind: 'team', about: 'Everyone who answers customers', teams: [] },
      { id: 'web-app', name: 'web-app', kind: 'service', about: 'The app your customers use', teams: [] },
      { id: 'billing-run', name: 'billing-run', kind: 'service', about: 'Writes invoices at the end of the month', teams: [] },
    ],
    [
      mine,
      { who: 'mika', role: 'administrator', by: 'You' },
      { who: 'support-team', role: 'support', by: 'Mika' },
      { who: 'jo', role: 'billing', by: 'Mika' },
      { who: 'sam', role: 'support_lead', until: dayAfter(TODAY, 10), by: 'Mika' },
      { who: 'priya', role: 'support', at: NORTHWIND, until: dayAfter(TODAY, 3), by: 'Jo' },
      { who: 'priya', role: 'auditor', by: 'Mika' },
      { who: 'noor', role: 'helpdesk', by: 'Whoever runs this server' },
      { who: 'web-app', role: 'app', by: 'Mika' },
      { who: 'billing-run', role: 'billing', by: 'Mika' },
    ],
  );
}
