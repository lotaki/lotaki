import { definePlugin } from '@lotaki/studio';
import './points';

export type * from './points';

export default definePlugin({
  id: 'schema',
  name: 'Schema',
  about: 'What your tables are made of, and what a change to them would do.',
  needs: ['tables'],
  adds: {
    page: [
      {
        id: 'schema',
        title: 'Schema',
        menu: { group: 'Data', icon: 'schema' },
        follows: true,
        fills: true,
        shape: 'map',
        load: () => import('./page'),
      },
    ],
  },
});
