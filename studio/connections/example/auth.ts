import { cleaned, Refused, type Services } from '@lotaki/studio';
import { ALL_WAYS, FACTORS, isAddress, MOST_DAYS, type Account, type Invitation, type OtherService, type Way, type WayKind } from '@lotaki/studio/plugins/auth/share';
import { dayAfter, dayName, rolesIn } from '@lotaki/studio/plugins/people/share';
import { OPERATOR } from '@lotaki/studio/plugins/settings/share';
import { accountsOf, FIRST_SERVICES, type Login } from './auth-data';
import type { Host } from './index';
import { heldBy, openAccess } from './people';
import type { enginePlugins } from './plugins';
import { TODAY } from './rows';

const FACTOR = 'factor';

/**
 * Who can sign in, in the example. Ways to sign in and other services count for the whole server, so every
 * tenant sees the same ones. Who needs a second factor is a setting of the engine's own auth plugin.
 */
export const auth = (engine: ReturnType<typeof enginePlugins>) => {
  let services: OtherService[] = FIRST_SERVICES;
  let off: WayKind[] = [];
  let next = 100;
  const isOn = (service?: string) => services.some((s) => s.on && (service === undefined || s.id === service));
  /** Whether somebody gets in with it. Another service has to be on itself as well. */
  const works = ({ kind, service }: Pick<Way, 'kind' | 'service'>) => !off.includes(kind) && (kind !== 'service' || isOn(service));
  /** Turns something off, unless nobody could get in any more. */
  const keepsOne = (change: () => void) => {
    const before = { services, off };
    change();
    if (ALL_WAYS.some((kind) => works({ kind }))) return;
    ({ services, off } = before);
    throw new Refused('One way to sign in has to stay on, or nobody gets in.');
  };
  /** How many have this, and how many of those have nothing else that works. */
  const countOf = (all: Account[], isIt: (way: Way) => boolean) => ({
    used: all.filter((a) => a.ways.some(isIt)).length,
    only: all.filter((a) => a.ways.some(isIt) && a.ways.every((w) => isIt(w) || !works(w))).length,
  });

  return ({ world, tenant, need, changed }: Host): Services['auth'] => {
    const access = () => openAccess({ world, tenant, need });
    const save = (parts: Partial<Login>) => {
      world.login = { ...world.login, ...parts };
      changed();
    };
    const factorNow = async () =>
      (await engine({ need: () => {}, changed }).list()).find((p) => p.id === 'auth')!.settings.find((s) => s.id === FACTOR)!.value;
    const accounts = async (): Promise<Account[]> => {
      const now = access();
      const factor = await factorNow();
      return accountsOf(tenant, now).map((a) => {
        // a role can come from a team as well
        const owes = !a.factor && (factor === 2 || (factor === 1 && heldBy(now, a.id).some((h) => h.role === 'administrator')));
        const ways = a.ways.map((w) => ({ ...w, name: services.find((s) => s.id === w.service)?.name ?? w.name }));
        return { ...a, ways, ...(owes && { owes }) };
      });
    };
    const oneOf = <T extends { id: string }>(all: T[], id: string, what: string) => {
      const one = all.find((x) => x.id === id);
      if (!one) throw new Refused(`There's no ${what} called ${id} in ${tenant}.`);
      return one;
    };
    /** What you may give to somebody. It's the same list as on People. */
    const mayGive = () => {
      const { roles } = access();
      const given = new Set(rolesIn(roles, 'administrator').flatMap((r) => r.gives ?? []));
      return roles.filter((r) => given.has(r.id) || r.from === 'custom').map((r) => r.id);
    };
    const setInvitation = (id: string, parts: object) =>
      save({ invitations: world.login.invitations.map((i) => (i.id === id ? { ...i, ...parts } : i)) });
    /** An invitation as it is now. Its role can be gone. */
    const asItIs = (one: Invitation): Invitation => {
      const isLost = ['waiting', 'confirm', 'joining'].includes(one.state) && !access().roles.some((r) => r.id === one.role);
      return isLost ? { ...one, state: 'lost' } : one;
    };
    const openOne = (id: string) => {
      access();
      const one = asItIs(oneOf(world.login.invitations, id, 'invitation'));
      if (!['waiting', 'confirm', 'lost'].includes(one.state)) throw new Refused(`The invitation for ${one.email} isn't open any more.`);
      return one;
    };

    return {
      accounts,
      async sessions() {
        access();
        return world.login.sessions;
      },
      async endSession(id) {
        access();
        const { sessions, helps } = world.login;
        const one = oneOf(sessions, id, 'session');
        if (one.yours) throw new Refused("That's the session you're in.");
        save({
          sessions: sessions.filter((s) => s !== one),
          helps: helps.map((h) => (h.id === one.visit ? { ...h, until: undefined } : h)),
        });
      },
      async endAll(who) {
        oneOf(await accounts(), who, 'account');
        const { sessions, helps } = world.login;
        save({
          sessions: sessions.filter((s) => s.who !== who || s.yours),
          helps: helps.map((h) => (h.who === who ? { ...h, until: undefined } : h)),
        });
      },

      async invitations() {
        return { roles: mayGive(), all: world.login.invitations.map(asItIs) };
      },
      async invite(typed, role, days) {
        const email = typed.trim().toLowerCase();
        if (!isAddress(email)) throw new Refused(`“${typed}” isn't an address.`);
        if (!mayGive().includes(role)) throw new Refused(`You can't give ${role} to anybody.`);
        if (!Number.isInteger(days) || days < 1 || days > MOST_DAYS) throw new Refused(`It counts for 1 to ${MOST_DAYS} days.`);
        if ((await accounts()).some((a) => a.email === email)) throw new Refused(`${email} is in ${tenant} already. You can give them a role on People.`);
        if (world.login.invitations.some((i) => i.email === email && ['waiting', 'confirm', 'joining'].includes(i.state)))
          throw new Refused(`There's an open invitation for ${email} already.`);
        const until = dayName(dayAfter(TODAY, days));
        const made = { id: `i-${next++}`, email, role, by: 'You', sent: 'Just now', until, state: 'waiting' as const };
        save({ invitations: [made, ...world.login.invitations] });
      },
      async withdraw(id) {
        setInvitation(openOne(id).id, { state: 'withdrawn' });
      },
      async confirm(id) {
        const one = openOne(id);
        if (one.state === 'waiting') throw new Refused(`${one.email} hasn't accepted yet.`);
        if (!mayGive().includes(one.role)) throw new Refused(`You can't give ${one.role} to anybody.`);
        setInvitation(id, { state: 'joining', by: 'You' });
      },

      async ways() {
        const all = await accounts();
        return {
          factor: await factorNow(),
          accounts: all.length,
          withFactor: all.filter((a) => a.factor).length,
          ways: ALL_WAYS.map((kind) => ({
            kind,
            on: !off.includes(kind),
            // whoever has only a service that's off gets nothing from this one
            ...countOf(all, (w) => w.kind === kind && (!w.service || isOn(w.service))),
          })),
        };
      },
      async setWay(kind, on) {
        need(OPERATOR);
        if (!ALL_WAYS.includes(kind)) throw new Refused(`Nobody can sign in with ${kind}.`);
        const others = off.filter((k) => k !== kind);
        if (on) off = others;
        else keepsOne(() => void (off = [...others, kind]));
        changed();
      },
      async setFactor(who) {
        if (!Number.isInteger(who) || !FACTORS[who]) throw new Refused("That's nobody the server knows.");
        await engine({ need, changed }).set('auth', FACTOR, who);
      },
      async services() {
        const all = await accounts();
        return services.map((s) => ({ ...s, ...countOf(all, (w) => w.service === s.id), ...(off.includes('service') && { only: 0 }) }));
      },
      async saveService({ id, secret, ...parts }) {
        need(OPERATOR);
        const url = URL.canParse(parts.address) && new URL(parts.address);
        if (!url || url.protocol !== 'https:') throw new Refused('The address of a service starts with https://.');
        // everybody who may look at the service can read its address
        if (url.username || url.password) throw new Refused('Leave the name and the password out of the address. The secret has a field of its own.');
        const made = cleaned(parts.name, 40, '-');
        if (!made || !parts.client.trim()) throw new Refused('A service needs a name and a client ID.');
        if (id) oneOf(services, id, 'service');
        else if (!secret) throw new Refused('A new service needs a secret.');
        if (made === 'new' || services.some((s) => s.id !== id && cleaned(s.name, 40, '-') === made))
          throw new Refused(`There's a service called ${parts.name} already, or Studio uses that word.`);
        if (id) services = services.map((s) => (s.id === id ? { ...s, ...parts } : s));
        // one with another name now can still have this id
        const free = id ?? (services.some((s) => s.id === made) ? `${made}-${next++}` : made);
        if (!id) services = [...services, { ...parts, id: free, on: true, used: 0, only: 0, facts: [] }];
        changed();
        return free;
      },
      async setService(id, on) {
        need(OPERATOR);
        oneOf(services, id, 'service');
        const set = () => void (services = services.map((s) => (s.id === id ? { ...s, on } : s)));
        if (on) set();
        else keepsOne(set);
        changed();
      },

      async attempts() {
        access();
        return world.login.attempts;
      },

      async helping() {
        access();
        return { allowed: world.login.allowed, all: world.login.helps };
      },
      async allowHelp(allowed) {
        access();
        const { sessions, helps } = world.login;
        save({
          allowed,
          ...(!allowed && { sessions: sessions.filter((s) => !s.helper), helps: helps.map((h) => ({ ...h, until: undefined })) }),
        });
      },
      async help(who, why) {
        need(OPERATOR);
        const { name } = oneOf(await accounts(), who, 'account');
        const { allowed, sessions, helps } = world.login;
        if (!allowed) throw new Refused(`${tenant} doesn't let anybody from outside sign in as its people.`);
        if (who === 'you') throw new Refused("That's you already.");
        if (!why.trim()) throw new Refused('You have to say why.');
        if (helps.some((h) => h.who === who && h.helper === 'You' && h.until)) throw new Refused(`You're signed in as ${name} already.`);
        const id = String(next++);
        const about = { helper: 'You', who, name };
        save({
          helps: [{ id: `h-${id}`, ...about, why: why.trim(), when: 'Just now', until: 'in an hour', did: ['Signed in'] }, ...helps],
          sessions: [
            ...sessions,
            { id: `s-${id}`, visit: `h-${id}`, ...about, device: 'A window of its own', from: '192.0.2.14', how: 'To help', sure: true, last: 'Now', until: 'In an hour' },
          ],
        });
      },
      async endHelp(id) {
        access();
        const { sessions, helps } = world.login;
        const one = oneOf(helps, id, 'visit');
        if (!one.until) throw new Refused(`That visit to ${one.name} is over already.`);
        save({
          helps: helps.map((h) => (h === one ? { ...h, until: undefined } : h)),
          sessions: sessions.filter((s) => s.visit !== id),
        });
      },
    };
  };
};
