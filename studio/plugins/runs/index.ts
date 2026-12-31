import { definePlugin } from '@lotaki/studio';
import './points';

export type * from './points';

export default definePlugin({
  id: 'runs',
  name: 'Runs',
  about: 'What each agent did, step by step, and a way to take it back.',
  adds: {
    page: [
      {
        id: 'runs',
        title: 'Runs',
        menu: { group: 'Work', icon: 'runs' },
        fills: true,
        count: async (open) => (await open('runs').list()).length,
        shape: 'list',
        lead: 'Every step, and every row it read.',
        load: () => import('./page'),
      },
    ],
  },
});
