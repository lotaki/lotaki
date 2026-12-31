import { cleaned, Refused, type Services } from '@lotaki/studio';
import {
  ALL_VERBS,
  dayName,
  mayOf,
  rolesIn,
  VERBS,
  type Answer,
  type Place,
  type Question,
  type Reach,
  type Role,
  type Who,
} from '@lotaki/studio/plugins/people/share';
import type { Host } from './index';
import { LIMIT, type Access } from './people-data';
import { TODAY } from './rows';
import { rulesOf } from './rules';

type Roles = Pick<Access, 'whos' | 'roles' | 'entries'>;

/** What somebody has, with what comes from their teams. */
export const heldBy = ({ whos, entries }: Roles, id: string): Who['held'] => {
  const { teams } = whos.find((w) => w.id === id)!;
  return [id, ...teams].flatMap((who) =>
    entries
      .filter((e) => e.who === who)
      .map(({ who: _, ...held }) => (who === id ? held : { ...held, through: who })),
  );
};

/** Who has which role, for whoever may see that. */
export function openAccess({ world, tenant, need }: Pick<Host, 'world' | 'tenant' | 'need'>) {
  need('access');
  const now = world.access;
  // you can take the role away from yourself
  if (!now.entries.some((e) => e.who === 'you' && e.role === 'administrator'))
    throw new Refused(`You aren't an administrator of ${tenant} any more, so you can't see who may do what.`);
  return now;
}

/** Who may do what in the example. It goes through the roles for every question, the slow and simple way. */
export const people = ({ world, tenant, need, changed }: Host): Services['people'] => {
  const { tables } = world.space.base;
  const access = () => openAccess({ world, tenant, need });
  const save = (next: Partial<Access>) => {
    world.access = { ...world.access, ...next };
    changed();
  };
  const whoIs = (now: Access, id: string) => {
    const who = now.whos.find((w) => w.id === id);
    if (!who) throw new Refused(`There's nobody called ${id} in ${tenant}.`);
    return who;
  };
  const tableOf = (id: string) => {
    const table = tables.find((t) => t.id === id);
    if (!table) throw new Refused(`There's no table called ${id} in ${tenant}.`);
    return table;
  };
  const rowsIn = (table: string) => world.space.base.rows(tableOf(table).id);
  const placeOf = (table: string, key: string): Place => {
    const row = rowsIn(table).find((r) => r.key === key);
    if (!row) throw new Refused(`There's no ${key} in ${tableOf(table).name}.`);
    return { table, key, name: String(row[tableOf(table).title ?? 'key']) };
  };
  /** What an administrator here can put into a role: what they may themselves, and what they may give. */
  const offered = (roles: Role[]) =>
    new Set(rolesIn(roles, 'administrator').flatMap(({ id, gives = [] }) => [id, ...gives].flatMap((r) => [...mayOf(roles, r)])));

  /** Whether what belongs to a place covers every row you ask about, some of them, or none. */
  const covers = (at: Place | undefined, table: string, key?: string): 'all' | 'some' | undefined => {
    if (!at) return 'all';
    const link = table === at.table ? 'key' : tableOf(table).columns.find((c) => c.to === at.table)?.id;
    if (!link) return undefined;
    if (key === undefined) return 'some';
    return String(rowsIn(table).find((r) => r.key === key)![link]) === at.key ? 'all' : undefined;
  };
  /** What somebody has that opens this, the one that opens most first. */
  const opening = (now: Roles, who: string, { verb, table, key }: Omit<Question, 'who'>) =>
    heldBy(now, who)
      .filter((h) => mayOf(now.roles, h.role).has(`${table}.${verb}`))
      .map((h) => ({ ...h, covers: covers(h.at, table, key) }))
      .toSorted((a, b) => Number(!!a.at) - Number(!!b.at));
  const reachOf = (now: Roles, who: string): Reach[] =>
    tables.flatMap(({ id: table, name }) => {
      const verbs: Reach['verbs'] = {};
      for (const verb of ALL_VERBS) {
        const best = opening(now, who, { verb, table }).find((h) => h.covers)?.covers;
        if (best) verbs[verb] = best;
      }
      return Object.keys(verbs).length ? [{ table, name, verbs }] : [];
    });

  /** A role from here, checked. */
  const checked = (roles: Role[], { id, may }: Pick<Role, 'id' | 'may'>): Role => {
    const role = roles.find((r) => r.id === id);
    if (role && role.from !== 'custom') throw new Refused(`${id} isn't one of yours, so you can't change it here.`);
    const can = offered(roles);
    const not = may.find((m) => !can.has(m));
    if (not) throw new Refused(`You can't give ${not} to anybody, so it can't be in a role of yours.`);
    return { about: 'Made here.', from: 'custom', ...role, id, may };
  };
  const withRole = (roles: Role[], role: Role) =>
    roles.some((r) => r.id === role.id) ? roles.map((r) => (r.id === role.id ? role : r)) : [...roles, role];

  return {
    async list() {
      const now = access();
      const can = offered(now.roles);
      return {
        today: TODAY,
        whos: now.whos.map((w) => ({ ...w, held: heldBy(now, w.id) })),
        roles: now.roles,
        tables: tables.map(({ id, name }) => ({ id, name, verbs: ALL_VERBS.filter((v) => can.has(`${id}.${v}`)) })),
      };
    },
    async rows(table) {
      access();
      const { title } = tableOf(table);
      return rowsIn(table).map((r) => ({ key: r.key, name: String(r[title ?? 'key']) }));
    },
    async why({ who: id, verb, table, key }): Promise<Answer> {
      const now = access();
      const who = whoIs(now, id);
      const { name } = tableOf(table);
      const one = key === undefined ? undefined : placeOf(table, key);
      const permission = `${table}.${verb}`;
      const what = one ? one.name : name;
      const others = now.whos
        .filter((w) => w.id !== id && w.kind !== 'team')
        .filter((w) => opening(now, w.id, { verb, table, key }).some((h) => h.covers))
        .map((w) => ({ id: w.id, name: w.name }));
      if (!rulesOf(table)[ALL_VERBS.indexOf(verb)].code)
        return {
          is: 'no',
          words: `Nobody may ${VERBS[verb]} ${name}.`,
          because: [{ ok: false, words: "Your schema has no rule that opens this, so no role can." }],
          others: [],
        };
      const all = opening(now, id, { verb, table, key });
      const best = all.find((h) => h.covers);
      const by = best ?? all[0];
      const me = id === 'you';
      if (!by)
        return {
          is: 'no',
          words: `${who.name} can't ${VERBS[verb]} ${what}.`,
          because: [{ ok: false, words: `None of ${me ? 'your' : 'their'} roles has this permission.`, code: permission }],
          others,
        };
      const team = by.through && now.whos.find((w) => w.id === by.through)!.name;
      const because: Answer['because'] = [
        { ok: true, words: `The role ${by.role} has this permission.`, code: permission },
        {
          ok: true,
          words: `${me ? 'You have' : 'They have'} that role ${team ? `through ${team}` : `from ${by.by}`}${by.until ? `, until ${dayName(by.until)}` : ''}.`,
        },
      ];
      if (by.at)
        because.push({
          ok: !!best,
          words:
            best?.covers === 'some'
              ? `It only counts for what belongs to ${by.at.name}.`
              : `It only counts for what belongs to ${by.at.name}, and this ${best ? 'does' : "doesn't"}.`,
        });
      if (!best) return { is: 'no', words: `${who.name} can't ${VERBS[verb]} ${what}.`, because, others };
      if (LIMIT.permissions.includes(permission) && who.kind !== 'service')
        return {
          is: 'depends',
          words: `${who.name} can, with a second factor.`,
          because: [...because, { ok: false, words: LIMIT.words, code: LIMIT.code }],
          others,
        };
      return best.covers === 'some'
        ? { is: 'some', words: `${who.name} can ${VERBS[verb]} some of ${name}.`, because, others }
        : { is: 'yes', words: `${who.name} can ${VERBS[verb]} ${what}.`, because, others };
    },
    async reach(who) {
      const now = access();
      return reachOf(now, whoIs(now, who).id);
    },
    async give(who, role, { at, until }) {
      const now = access();
      const { name } = whoIs(now, who);
      const mayGive = new Set(rolesIn(now.roles, 'administrator').flatMap((r) => r.gives ?? []));
      const from = now.roles.find((r) => r.id === role)?.from;
      if (from !== 'custom' && !mayGive.has(role)) throw new Refused(`You can't give ${role} to anybody.`);
      const place = at && placeOf(at.table, at.key);
      const same = now.entries.some((e) => e.who === who && e.role === role && e.at?.key === at?.key && e.at?.table === at?.table);
      if (same) throw new Refused(`${name} ${who === 'you' ? 'have' : 'has'} ${role} there already.`);
      const entry = { id: now.next, who, role, by: 'You', ...(place && { at: place }), ...(until && { until }) };
      save({ entries: [...now.entries, entry], next: now.next + 1 });
    },
    async take(held) {
      const now = access();
      const entries = now.entries.filter((e) => e.id !== held);
      if (entries.length === now.entries.length) throw new Refused("They don't have that role any more.");
      // one with an end, or one through a team, could leave nobody
      const stays = entries.some(
        (e) => e.role === 'administrator' && !e.until && !e.at && now.whos.find((w) => w.id === e.who)!.kind === 'person',
      );
      if (!stays) throw new Refused(`${tenant} always needs an administrator, and nobody else is one without an end.`);
      save({ entries });
    },
    async tryRole(role) {
      const now = access();
      const next = { ...now, roles: withRole(now.roles, checked(now.roles, role)) };
      // every row counts for more than some of them
      const flat = (all: Reach[]) =>
        all.flatMap(({ table, verbs }) =>
          Object.entries(verbs).flatMap(([verb, how]) => [`${table}.${verb}`, ...(how === 'all' ? [`${table}.${verb} in every row`] : [])]),
        );
      return now.whos
        .filter((w) => w.kind !== 'team')
        .flatMap(({ id, name }) => {
          const [was, will] = [now, next].map((roles) => new Set(flat(reachOf(roles, id))));
          const gains = [...will].filter((m) => !was.has(m));
          const loses = [...was].filter((m) => !will.has(m));
          return gains.length + loses.length ? [{ who: id, name, gains, loses }] : [];
        });
    },
    async saveRole(role, isNew) {
      const { roles } = access();
      if (!role.id || cleaned(role.id, 40) !== role.id) throw new Refused('A role needs a name like night_shift.');
      const there = roles.some((r) => r.id === role.id);
      if (isNew && there) throw new Refused(`There's a role called ${role.id} already.`);
      if (!isNew && !there) throw new Refused(`There's no role called ${role.id} any more.`);
      save({ roles: withRole(roles, checked(roles, role)) });
    },
    async removeRole(id) {
      const { roles, entries } = access();
      checked(roles, { id, may: [] });
      if (entries.some((e) => e.role === id)) throw new Refused(`Somebody still has ${id}. Take it away from them first.`);
      save({ roles: roles.filter((r) => r.id !== id) });
    },
  };
};
