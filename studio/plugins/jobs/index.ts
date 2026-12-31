import { definePlugin } from '@lotaki/studio';
import './points';

export type * from './points';

export default definePlugin({
  id: 'jobs',
  name: 'Jobs',
  about: 'Code that runs by itself: when a row changes, at set times, or once.',
  needs: ['settings'],
  adds: {
    page: [
      {
        id: 'jobs',
        title: 'Jobs',
        menu: { group: 'Running it', icon: 'jobs' },
        lead: 'What runs by itself, and how it went.',
        makes: true,
        shape: 'choice',
        fills: true,
        waiting: async (open) => (await open('jobs').look()).jobs.filter((j) => j.stuck).length,
        load: () => import('./page'),
      },
    ],
  },
});
