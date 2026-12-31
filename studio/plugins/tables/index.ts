import { definePlugin } from '@lotaki/studio';
import './points';

export type * from './points';

export default definePlugin({
  id: 'tables',
  name: 'Tables',
  about: 'Your tables and what is in them.',
  points: ['tables/panel', 'tables/cell'],
  adds: {
    page: [
      {
        id: 'tables',
        title: 'Tables',
        menu: { group: 'Data', icon: 'tables' },
        // a branch has the same tables, so you stay where you are
        follows: true,
        fills: true,
        count: async (open) => (await open('tables').list()).length,
        shape: 'grid',
        load: () => import('./page'),
      },
    ],
    'tables/cell': [
      { id: 'choice', title: 'Choice', load: () => import('./cells/choice') },
      { id: 'set', title: 'Set', load: () => import('./cells/set') },
      { id: 'date', title: 'Date', load: () => import('./cells/plain') },
      { id: 'money', title: 'Money', load: () => import('./cells/plain') },
    ],
  },
});
