import { definePlugin, type Drawing } from '@lotaki/studio';
import './points';

export type * from './points';

const DEVICE: Drawing = { path: 'M6 5h12a2 2 0 0 1 2 2v8H4V7a2 2 0 0 1 2-2zM2.5 19h19' };
const LETTER: Drawing = { path: 'M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM3.5 7l8.5 6 8.5-6' };
const PLUG: Drawing = { path: 'M9 3v5M15 3v5M6 8h12v3a6 6 0 0 1-12 0zM12 17v4' };
const SHIELD: Drawing = { path: 'M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6zM9.5 9.5l5 5M14.5 9.5l-5 5' };
const RING: Drawing = {
  path: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM5.6 5.6l3.6 3.6M14.8 14.8l3.6 3.6M18.4 5.6l-3.6 3.6M9.2 14.8l-3.6 3.6',
};

/**
 * The Studio half of lotaki-auth. It's an app: it has a space of its own, with a menu of its own. It isn't at
 * /auth/, because the server keeps that address for itself.
 */
export default definePlugin({
  id: 'auth',
  name: 'Auth',
  about: 'Accounts, sessions and invitations, and every way to sign in.',
  needs: ['settings'],
  adds: {
    app: [{ id: 'signing-in', title: 'Auth', menu: { group: 'Access', icon: 'fingerprint-pattern' }, right: 'access' }],
    page: [
      {
        id: 'signing-in/accounts',
        title: 'Accounts',
        menu: { group: 'Who gets in', icon: 'user' },
        lead: 'Who can sign in, and what with.',
        shape: 'choice',
        fills: true,
        count: async (open) => (await open('auth').accounts()).length,
        load: () => import('./accounts'),
      },
      {
        id: 'signing-in/invitations',
        title: 'Invitations',
        menu: { group: 'Who gets in', icon: LETTER },
        lead: 'A role that waits for somebody.',
        makes: true,
        shape: 'split',
        fills: true,
        waiting: async (open) => (await open('auth').invitations()).all.filter((i) => i.state === 'confirm' || i.state === 'lost').length,
        load: () => import('./invitations'),
      },
      {
        id: 'signing-in/sessions',
        title: 'Sessions',
        menu: { group: 'Who gets in', icon: DEVICE },
        lead: 'Every device somebody is signed in on.',
        count: async (open) => (await open('auth').sessions()).length,
        load: () => import('./sessions'),
      },
      {
        id: 'signing-in/ways',
        title: 'Ways to sign in',
        menu: { group: 'Signing in', icon: 'shield-check' },
        lead: 'For the whole server.',
        load: () => import('./ways'),
      },
      {
        id: 'signing-in/connections',
        title: 'Connections',
        menu: { group: 'Signing in', icon: PLUG },
        lead: 'Other ways in.',
        makes: true,
        shape: 'list',
        fills: true,
        count: async (open) => (await open('auth').services()).filter((s) => s.on).length,
        load: () => import('./connections'),
      },
      {
        id: 'signing-in/attempts',
        title: 'Failed attempts',
        menu: { group: 'Keeping it safe', icon: SHIELD },
        lead: 'Slowed down, then stopped.',
        count: async (open) => (await open('auth').attempts()).filter((a) => a.state !== 'over').length,
        load: () => import('./attempts'),
      },
      {
        id: 'signing-in/helping',
        title: 'Help from outside',
        menu: { group: 'Keeping it safe', icon: RING },
        lead: 'Who was one of you, and why.',
        count: async (open) => (await open('auth').helping()).all.filter((h) => h.until).length,
        load: () => import('./helping'),
      },
    ],
  },
});
