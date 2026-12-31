import { definePlugin } from '@lotaki/studio';
import './points';

export type * from './points';

export default definePlugin({
  id: 'queries',
  name: 'Queries',
  about: 'Questions you write in DQL and keep, for you and for your agents.',
  needs: ['tables', 'schema'],
  adds: {
    page: [
      {
        id: 'queries',
        title: 'Queries',
        menu: { group: 'Data', icon: 'queries' },
        follows: true,
        fills: true,
        count: async (open) => (await open('queries').list()).queries.length,
        shape: 'code',
        lead: 'Save one and it becomes a tool for your agents too.',
        makes: true,
        load: () => import('./page'),
      },
    ],
  },
});
