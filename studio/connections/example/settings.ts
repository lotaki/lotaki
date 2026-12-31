import { Refused, type Services } from '@lotaki/studio';
import { NONE, OPERATOR, problem, rank, SECTIONS, SETTINGS, type Provider, type Value } from '@lotaki/studio/plugins/settings/share';
import { MODELS } from './agent-data';
import type { Host } from './index';
import type { World } from './world';

/** What Lotaki starts with, and what this server decided for all tenants. */
const SERVER: Record<string, Pick<Value, 'default' | 'least' | 'most' | 'locked'>> = {
  'tenant.name': {
    default: '',
    locked: "It's a part of every address, so it can't be changed in here yet.",
  },
  'tenant.zone': { default: 'UTC' },
  'access.edits': { default: 'on', least: 'on' },
  'access.reads': { default: 'on' },
  'access.refused': { default: 'on' },
  'access.sure': { default: 'soon' },
  'access.keep': { default: '1 year', least: '90 days' },
  'access.max_size': { default: 'none' },
  'agents.budget': { default: 'none' },
  'agents.customers': { default: 'none' },
  'agents.paused': { default: 'off' },
  max_storage: { default: '100 GB', most: '100 GB' },
  max_writes: { default: 'none', locked: 'Set in lotaki.toml.' },
  max_live: { default: 'none' },
};

type Changed = Pick<Value, 'is' | 'by' | 'when'>;
const FIRST: Record<string, Record<string, Changed>> = {
  Acme: {
    'tenant.zone': { is: 'Europe/Berlin', by: 'Mika', when: 'on 12 December' },
    'access.keep': { is: '2 years', by: 'Jo', when: 'on 3 November' },
    'agents.budget': { is: '40', by: 'Mika', when: 'on 12 December' },
    max_storage: { is: '50 GB', by: 'Jo', when: 'on 3 November' },
    max_writes: { is: '500' },
  },
};
const USED: Record<string, Record<string, string>> = {
  Acme: {
    'access.max_size': '6 GB',
    'agents.budget': '11',
    'agents.customers': '2',
    max_storage: '18 GB',
    max_writes: '12',
    max_live: '9',
  },
};
const FILE = 'lotaki.toml';
/** What a tenant has at least, for a part of the access log. It's the same `least` that its own page goes by. */
const minimum = (id: string, none: string): Value => {
  const { least } = SERVER[id];
  return {
    is: least ?? none,
    default: none,
    ...(least ? { by: FILE, locked: `Set in ${FILE}.` } : { locked: 'This is the default.' }),
  };
};
/** One from the file, or one that nobody set. `is` is only there when it's in the file. */
const inFile = (line: string, standard: string, is?: string): Value => ({
  is: is ?? standard,
  default: standard,
  line,
  ...(is ? { by: FILE, locked: `Set in ${FILE}.` } : { locked: 'This is the default.' }),
});
const RUNS_WITH: Record<string, Value> = {
  'least.access.edits': minimum('access.edits', 'off'),
  'least.access.reads': minimum('access.reads', 'off'),
  'least.access.refused': minimum('access.refused', 'off'),
  'least.access.sure': minimum('access.sure', 'soon'),
  'least.access.keep': minimum('access.keep', NONE),
  'least.access.max_size': minimum('access.max_size', NONE),
  profile: inFile('profile = "balanced"', 'balanced'),
  memory: inFile('memory = "4GB"', "a quarter of what's available", '4 GB'),
  durability: inFile('durability = "disk"', 'disk'),
  'query.time': inFile('query.time = "30s"', '30 seconds'),
  'query.memory': inFile('query.memory = "256MB"', '256 MB'),
  'query.rows_read': inFile('query.rows_read = 10000000', '10000000'),
  'jobs.threads': inFile('jobs.threads = 4', '2', '4'),
  'jobs.io_share': inFile('jobs.io_share = "25%"', '25'),
};
const HINT = "This is example data, so don't type a real key. Nothing in here can use one, and it isn't kept.";
/** The models are the ones the example's agents have, with the same prices. */
const from = (runsOn: string) =>
  Object.entries(MODELS)
    .filter(([, m]) => m.runsOn === runsOn)
    .map(([name, m]) => ({ name, price: m.cost }));
const PROVIDERS: Provider[] = [
  { id: 'openai-style', name: 'An OpenAI-style API', key: 'set', since: 'on 3 November', models: from('An OpenAI-style API'), hint: HINT },
  { id: 'anthropic', name: 'Anthropic', key: 'missing', models: [], hint: HINT },
  { id: 'ollama', name: 'Ollama', key: 'none', models: from('Ollama') },
];
const ofServer = (id: string) => {
  const setting = SETTINGS.find((s) => s.id === id);
  return SECTIONS.some((s) => s.id === setting?.in && s.group === 'server');
};

/** What was changed since you opened Studio, for each tenant. */
const changes = new WeakMap<World, Record<string, Changed>>();

export const settings = ({ tenant, need, changed, world, keys }: Host): Services['settings'] => {
  const now = () => changes.get(world) ?? FIRST[tenant] ?? {};
  return {
    list: async () =>
      Object.fromEntries(
        Object.entries(SERVER).map(([id, server]) => {
          const first = { is: id === 'tenant.name' ? tenant : server.default };
          return [id, { ...server, ...(now()[id] ?? first), used: USED[tenant]?.[id] }];
        }),
      ),
    async server() {
      need(OPERATOR);
      return {
        values: RUNS_WITH,
        providers: PROVIDERS.map((p) => (keys.has(p.id) ? { ...p, key: 'set', since: 'just now' } : p)),
        version: 'None yet. Lotaki is still in design.',
      };
    },
    async setKey(id, key) {
      need(OPERATOR);
      const provider = PROVIDERS.find((p) => p.id === id);
      if (!provider) throw new Refused(`There's no provider called ${id}.`);
      if (provider.key === 'none') throw new Refused(`${provider.name} needs no key.`);
      if (!/^\S+$/.test(key.trim())) throw new Refused(key.trim() ? 'A key has no spaces in it.' : 'Type the key first.');
      // that it's there, and never the key
      keys.add(id);
      changed();
    },
    async set(id, to) {
      if (ofServer(id)) {
        need(OPERATOR);
        throw new Refused(`That's for the whole server, and it's set in ${FILE}.`);
      }
      const setting = SETTINGS.find((s) => s.id === id && s.id in SERVER);
      if (!setting) throw new Refused(`There's no setting called ${id}.`);
      need(setting.right!);
      const server = SERVER[id];
      if (server.locked) throw new Refused(server.locked);
      const wrong = problem(setting.kind, to ?? server.default, server);
      if (wrong) throw new Refused(wrong);
      // nothing but the server knows this one, so Studio finds out by asking
      const [all, part] = ['agents.budget', 'agents.customers'].map((other) =>
        rank(setting.kind, (id === other ? to : now()[other]?.is) ?? SERVER[other].default),
      );
      if (id.startsWith('agents.') && part !== Infinity && part > all)
        throw new Refused("The agents your customers made can't have more than all agents together.");
      const { [id]: _, ...rest } = now();
      changes.set(world, to === null ? rest : { ...rest, [id]: { is: to, by: 'You', when: 'just now' } });
      changed();
    },
  };
};
