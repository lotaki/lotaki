import type { Section, Setting } from '../points';
import { KEEP, phrase, rank } from './kinds';
import { SERVER_SECTIONS, SERVER_SETTINGS } from './server';

/*
 * The settings that come with Studio. The names and defaults are the ones in docs/scale.md and
 * docs/permissions.md. The ones for money have no name there yet, so those are ours.
 */
export const SECTIONS: Section[] = [
  {
    id: 'appearance',
    title: 'Appearance',
    group: 'you',
    about: 'How Studio looks in this browser. Nobody else sees a difference.',
  },
  {
    id: 'plugins',
    title: 'Pages',
    group: 'you',
    about: 'The pages of this Studio, each one on or off. Turn off what you never use.',
    load: () => import('../plugins'),
  },
  {
    id: 'browser',
    title: 'This browser',
    group: 'you',
    about: 'What Studio remembers here for your next visit. None of it goes to the server.',
    load: () => import('../browser'),
  },
  {
    id: 'general',
    title: 'General',
    group: 'tenant',
    about: 'What this tenant is called, and which day it is there.',
  },
  {
    id: 'access-log',
    title: 'Access log',
    group: 'tenant',
    about: 'What is written down about who saw, changed or tried something. Changes to who may do what are always written down.',
  },
  {
    id: 'agents',
    title: 'Agents and money',
    group: 'tenant',
    about: "What all agents together may spend. One agent's own limits are in its builder.",
  },
  {
    id: 'limits',
    title: 'Limits',
    group: 'tenant',
    about: 'The most this tenant may take of the server, and what it takes now.',
  },

  ...SERVER_SECTIONS,
];

const zones = [...new Set(['UTC', ...Intl.supportedValuesOf('timeZone')])];
const PER_DAY = { type: 'number', before: '$', after: 'a day', least: '1', none: 'No limit' } as const;

/** Turning a part of the access log off asks first. */
const off = (why: string) => (_: string, to: string) =>
  to === 'off' && { why: `${why} Turning it off is written down as well.`, yes: 'Turn it off' };

export const SETTINGS: Setting[] = [
  {
    id: 'theme',
    in: 'appearance',
    title: 'Theme',
    about: 'Light or dark, or whatever your device has right now.',
    kind: {
      type: 'choice',
      options: [
        { value: '', name: 'My device' },
        { value: 'light', name: 'Light' },
        { value: 'dark', name: 'Dark' },
      ],
    },
    keeps: 'lotaki-studio-theme',
  },
  {
    id: 'movement',
    in: 'appearance',
    title: 'Movement',
    about: 'If your device asks for less movement, Studio keeps still whatever you pick here.',
    kind: {
      type: 'choice',
      options: [
        { value: '', name: 'Moving' },
        { value: 'still', name: 'Still' },
      ],
    },
    keeps: 'lotaki-studio-motion',
  },
  {
    id: 'menu',
    in: 'appearance',
    title: 'Menu',
    about: 'Only its icons leaves more room for the page. On a small screen Studio decides.',
    kind: {
      type: 'choice',
      options: [
        { value: '', name: 'With names' },
        { value: 'slim', name: 'Only icons' },
      ],
    },
    keeps: 'lotaki-studio-slim',
  },

  {
    id: 'tenant.name',
    in: 'general',
    title: 'Name',
    about: 'What you see in the menu and in every address.',
    kind: { type: 'words', letters: 60 },
    right: 'settings',
  },
  {
    id: 'tenant.zone',
    in: 'general',
    title: 'Time zone',
    about: 'A limit for each day starts again at midnight here.',
    kind: {
      type: 'choice',
      options: zones.map((value) => ({ value, name: value.replaceAll('_', ' ') })),
    },
    right: 'settings',
  },

  {
    id: 'access.edits',
    in: 'access-log',
    title: 'Changes',
    about: 'Every change with the old and the new value, who made it, and which permission allowed it.',
    kind: { type: 'switch' },
    asks: off('The change log goes on, but it only goes back a week. After that nobody can look up who changed what.'),
    right: 'access',
  },
  {
    id: 'access.reads',
    in: 'access-log',
    title: 'Reads',
    about: 'Who saw which rows and columns, and when. It holds the keys of the rows and none of their values.',
    kind: { type: 'switch' },
    asks: off('From then on nobody can look up who saw a row.'),
    right: 'access',
  },
  {
    id: 'access.refused',
    in: 'access-log',
    title: 'Refusals',
    about: "What somebody tried and wasn't allowed to do.",
    kind: { type: 'switch' },
    asks: off("From then on you can't see who is trying doors."),
    right: 'access',
  },
  {
    id: 'access.sure',
    in: 'access-log',
    title: 'How sure it has to be',
    about: 'Soon: the answer goes out at once and the entry follows within a second, which a power cut can lose. Wait: the answer goes out once the entry is on disk.',
    kind: {
      type: 'choice',
      options: [
        { value: 'soon', name: 'Soon' },
        { value: 'wait', name: 'Wait' },
      ],
    },
    right: 'access',
  },
  {
    id: 'access.keep',
    in: 'access-log',
    title: "How long it's kept",
    about: 'A shorter time only counts for new entries, so nobody can make yesterday go away.',
    kind: KEEP,
    asks: (from, to) =>
      rank(KEEP, to) < rank(KEEP, from) && {
        why: `New entries go after ${phrase(KEEP, to)}. The ones that are there stay as long as they had.`,
        yes: 'Keep them shorter',
      },
    right: 'access',
  },
  {
    id: 'access.max_size',
    in: 'access-log',
    title: 'Room for it',
    about: 'Empty is an equal share of the room the server has for all of them.',
    kind: { type: 'size', least: '100 MB', none: 'An equal share' },
    right: 'access',
  },

  {
    id: 'agents.budget',
    in: 'agents',
    title: 'Budget for all agents',
    about: 'It stands above the budget of every run. When it runs out, the agents of this tenant pause.',
    kind: PER_DAY,
    right: 'settings',
  },
  {
    id: 'agents.customers',
    in: 'agents',
    title: 'Budget for agents your customers made',
    about: "It's a part of the budget above, so they can't use up what the agents in your schema need.",
    kind: PER_DAY,
    right: 'settings',
  },
  {
    id: 'agents.paused',
    in: 'agents',
    title: 'Pause all agents',
    about: 'Each agent keeps its place, and carries on from there when you turn this off.',
    kind: { type: 'switch' },
    asks: (_, to) =>
      to === 'on' && {
        why: "Every agent in this tenant stops before its next step. A call that's already on its way to a model can't be taken back.",
        yes: 'Pause them all',
      },
    right: 'settings',
  },

  {
    id: 'max_storage',
    in: 'limits',
    title: 'Storage',
    about: 'How much it may keep on disk.',
    kind: { type: 'size', least: '100 MB', none: 'No limit' },
    right: 'settings',
  },
  {
    id: 'max_writes',
    in: 'limits',
    title: 'Writes',
    about: 'How many changes it may save.',
    kind: { type: 'number', after: 'a second', least: '1', none: 'No limit' },
    right: 'settings',
  },
  {
    id: 'max_live',
    in: 'limits',
    title: 'Live queries',
    about: 'The ones that are open at the same moment, in every window of everybody.',
    kind: { type: 'number', after: 'at once', least: '1', none: 'No limit' },
    right: 'settings',
  },

  ...SERVER_SETTINGS,
];
