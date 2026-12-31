import type { Section, Setting } from '../points';
import { KEEP } from './kinds';

/*
 * What the whole server runs with. You look at it in Studio and change it in lotaki.toml, so there's one
 * place that has it. The names and defaults are the ones in docs/scale.md. A minimum has no name in the docs
 * yet, so those are ours.
 */

/** The right for the server. The server decides who has it, and the name is ours for now. */
export const OPERATOR = 'server';

/** Where the calls of the agents can go. */
export type Provider = {
  id: string;
  name: string;
  /** Without one it can't be called. `none` is for one that needs none, such as on your own machine. */
  key: 'set' | 'missing' | 'none';
  /** When the key was set, in words. */
  since?: string;
  /** What a call costs in dollars, by your price list. */
  models: { name: string; price: number }[];
  /** What to know before you type a key. */
  hint?: string;
};

export const SERVER_SECTIONS: Section[] = [
  {
    id: 'minimums',
    title: "Tenants' minimums",
    group: 'server',
    about: 'What every tenant has at least in its access log. A tenant can ask for more and not for less.',
  },
  {
    id: 'providers',
    title: 'Model providers',
    group: 'server',
    about: 'Where the calls of all agents go, and what each one costs by your price list.',
    load: () => import('../providers'),
  },
  {
    id: 'performance',
    title: 'Performance',
    group: 'server',
    about: "What the server may use, and how safe a write is. It's all in lotaki.toml, and you can copy the line for each one.",
  },
  {
    id: 'about',
    title: 'About',
    group: 'server',
    about: 'What runs here, and what this Studio is connected to.',
    load: () => import('../about'),
  },
];

const PART = 'When this is on, no tenant can turn this part off.';
const least = { in: 'minimums', kind: { type: 'switch' }, about: PART } as const;

export const SERVER_SETTINGS: Setting[] = [
  { ...least, id: 'least.access.edits', title: 'Changes' },
  { ...least, id: 'least.access.reads', title: 'Reads' },
  { ...least, id: 'least.access.refused', title: 'Refusals' },
  {
    id: 'least.access.sure',
    in: 'minimums',
    title: 'How sure it has to be',
    about: 'With Wait, an answer in every tenant only goes out once its entry is on disk.',
    kind: {
      type: 'choice',
      options: [
        { value: 'soon', name: 'Soon' },
        { value: 'wait', name: 'Wait' },
      ],
    },
  },
  {
    id: 'least.access.keep',
    in: 'minimums',
    title: "How long it's kept",
    about: 'A tenant can keep its entries longer than this.',
    kind: { ...KEEP, none: 'No minimum' },
  },
  {
    id: 'least.access.max_size',
    in: 'minimums',
    title: 'Room for it',
    about: 'A tenant can give its log more room than this.',
    kind: { type: 'size', none: 'No minimum' },
  },

  {
    id: 'profile',
    in: 'performance',
    title: 'Profile',
    about: 'What this server mostly does. It picks the starting values for everything else.',
    kind: {
      type: 'choice',
      options: [
        { value: 'small', name: 'Small' },
        { value: 'balanced', name: 'Balanced' },
        { value: 'writes', name: 'Writes' },
        { value: 'reads', name: 'Reads' },
        { value: 'tenants', name: 'Tenants' },
        { value: 'agents', name: 'Agents' },
      ],
    },
  },
  {
    id: 'memory',
    in: 'performance',
    title: 'Memory',
    about: 'One number for everything. Lotaki shares it out.',
    kind: { type: 'size' },
  },
  {
    id: 'durability',
    in: 'performance',
    title: 'How safe a write is',
    about: 'Disk: you get an answer once it is flushed to disk. Soon: up to 50 ms earlier, and a power cut can lose that much. A single write can ask for something else.',
    kind: {
      type: 'choice',
      options: [
        { value: 'soon(50ms)', name: 'Soon' },
        { value: 'disk', name: 'Disk' },
      ],
    },
  },
  {
    id: 'query.time',
    in: 'performance',
    title: 'Time for one query',
    about: 'A query that goes over it stops, and says which limit it hit.',
    kind: { type: 'time' },
  },
  {
    id: 'query.memory',
    in: 'performance',
    title: 'Memory for one query',
    about: 'What one query may hold at the same moment.',
    kind: { type: 'size' },
  },
  {
    id: 'query.rows_read',
    in: 'performance',
    title: 'Rows one query may read',
    about: 'It counts the rows it looks at, and not only the ones you get.',
    kind: { type: 'number', after: 'rows' },
  },
  {
    id: 'jobs.threads',
    in: 'performance',
    title: 'Threads for jobs',
    about: 'How many jobs can work at the same moment.',
    kind: { type: 'number' },
  },
  {
    id: 'jobs.io_share',
    in: 'performance',
    title: "The jobs' share of the disk",
    about: 'The rest of its speed stays free for reads and writes.',
    kind: { type: 'number', after: 'percent' },
  },
];
