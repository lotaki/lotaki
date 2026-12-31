import { definePlugin } from '@lotaki/studio';

/** Uses the points of the core itself: a scope in the menu, and a bar over every page. */
export default definePlugin({
  id: 'branches',
  name: 'Branches',
  about: 'Chooses a branch.',
  needs: ['trouble'],
  adds: {
    scope: [{ id: 'branch', title: 'Branch', load: () => import('./scope') }],
    bar: [{ id: 'branch', title: 'The branch bar', load: () => import('./bar') }],
    page: [
      {
        id: 'pieces',
        title: 'Pieces',
        menu: { group: 'Data', icon: 'tables' },
        follows: true,
        waiting: (open) => open('slow').waiting(),
        load: () => import('./pieces'),
      },
      {
        id: 'tall',
        title: 'Tall',
        menu: { group: 'Data', icon: 'rows' },
        fills: true,
        load: () => import('./tall'),
      },
      {
        id: 'paper',
        title: 'Paper',
        menu: { group: 'Data', icon: 'schema' },
        load: () => import('./paper'),
      },
    ],
  },
});
