import { definePlugin } from '@lotaki/studio';
import './points';

export type * from './points';

export default definePlugin({
  id: 'approvals',
  name: 'Approvals',
  about: 'What agents want to do and have to ask you first.',
  adds: {
    page: [
      {
        id: 'approvals',
        title: 'Approvals',
        menu: { group: 'Work', icon: 'approvals' },
        fills: true,
        waiting: async (open) => (await open('approvals').list()).length,
        shape: 'list',
        load: () => import('./page'),
      },
    ],
  },
});
