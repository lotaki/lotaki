import { definePlugin } from '@lotaki/studio';
import './points';
import { openBranches } from './share';

export type * from './points';

export default definePlugin({
  id: 'branches',
  name: 'Branches',
  about: 'Copies of a tenant you can change without touching the real rows.',
  needs: ['tables', 'schema'],
  adds: {
    page: [
      {
        id: 'branches',
        title: 'Branches',
        menu: { group: 'Data', icon: 'branches' },
        count: async (open) => openBranches((await open('branches').list()).branches).length,
        load: () => import('./page'),
      },
    ],
    scope: [{ id: 'branch', title: 'The branch', load: () => import('./scope') }],
    bar: [{ id: 'branch', title: "The branch you're in", load: () => import('./bar') }],
  },
});
