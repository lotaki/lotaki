import { definePlugin } from '@lotaki/studio';
import './points';

export type * from './points';

export default definePlugin({
  id: 'people',
  name: 'People',
  about: 'Who has which role, and why somebody can or can\'t do something.',
  adds: {
    page: [
      {
        id: 'people',
        title: 'People',
        menu: { group: 'Access', icon: 'people' },
        right: 'access',
        fills: true,
        count: async (open) => (await open('people').list()).whos.length,
        shape: 'choice',
        lead: 'Who has which role, and why.',
        makes: true,
        load: () => import('./page'),
      },
    ],
  },
});
