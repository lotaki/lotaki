import { Refused, type Connection, type Services, type Session } from '@lotaki/studio';
import { OPERATOR } from '@lotaki/studio/plugins/settings/share';
import { agents } from './agents';
import { approvals } from './approvals';
import { auth } from './auth';
import { backups } from './backups';
import { branches } from './branches';
import { functions } from './functions';
import { jobs } from './jobs';
import { keys } from './keys';
import { people } from './people';
import { enginePlugins } from './plugins';
import { queries } from './queries';
import { runs } from './runs';
import { schema } from './schema';
import { settings } from './settings';
import { tables } from './tables';
import { Place, worldOf, type World } from './world';

/*
 * Plays the part of the server until there is one. Nothing in here is real, and it forgets what you
 * changed when you reload. It refuses what a tenant's rights don't cover, whatever the screen shows.
 */

const TENANTS: Session['tenants'] = [
  { name: 'Acme', rights: ['keys', 'settings', 'access'] },
  { name: 'Globex', rights: [] },
  { name: 'Initech', rights: ['keys', 'settings'] },
  { name: 'Umbra', rights: ['access'] },
  // new, so you're alone in it and there's no table yet
  { name: 'Hooli', rights: ['access'] },
];

/** What a service is made with. */
export type Host = {
  tenant: string;
  /** Throws if you don't have a right. */
  need: (right: string) => void;
  /** Tells every screen to ask again. */
  changed: () => void;
  /** The providers of models that were given another key since you opened Studio. */
  keys: Set<string>;
  /** The example's own data for the tenant, for what's the same in every branch. */
  world: World;
  /** The same in the branch you're in. It throws when there's no such branch. */
  readonly place: Place;
};
export type Makers = { [K in keyof Services]?: (host: Host) => Services[K] };

/**
 * The example data. An edition with services of its own hands over how to make them. You look after the
 * server as well, unless it says that you don't.
 */
export function exampleConnection(more: Makers = {}, { operator = true } = {}): Connection {
  const session: Session = { tenants: TENANTS, rights: operator ? [OPERATOR] : [] };
  const engine = enginePlugins();
  const makers: Makers = {
    agents,
    approvals,
    runs,
    tables,
    queries,
    functions,
    schema,
    branches,
    jobs,
    backups,
    keys,
    people,
    auth: auth(engine),
    plugins: engine,
    settings,
    ...more,
  };
  const given = new Set<string>();
  const worlds = new Map(TENANTS.map(({ name }) => [name, worldOf(name)]));
  const listeners = new Set<() => void>();
  const changed = () => listeners.forEach((l) => l());
  return {
    about: 'This runs on example data. Lotaki is still in design, and there is no database behind it yet.',
    session: async () => session,
    open(service, name, branch) {
      const tenant = TENANTS.find((t) => t.name === name);
      const make = makers[service];
      if (!tenant) throw new Refused(`You have no access to ${name}.`);
      if (!make) throw new Error(`The example data has nothing for "${service}".`);
      const need = (right: string) => {
        if (right === OPERATOR ? !operator : !tenant.rights.includes(right))
          throw new Refused(`You don't have the right "${right}" ${right === OPERATOR ? 'on this server' : `in ${name}`}.`);
      };
      const world = worlds.get(name)!;
      return make({
        tenant: name,
        need,
        changed,
        keys: given,
        world,
        get place() {
          return new Place(world, branch);
        },
      });
    },
    onChange(run) {
      listeners.add(run);
      return () => void listeners.delete(run);
    },
  };
}

export default exampleConnection();
