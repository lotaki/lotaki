import { definePlugin } from '@lotaki/studio';
import { fails } from './fails';

const icon = { path: 'M4 12h16M12 4v16' };

/** An app: a space of its own, with a menu of its own. Another plugin adds a page to it as well. */
export default definePlugin({
  id: 'tools',
  name: 'Tools',
  about: 'A space of its own.',
  adds: {
    app: [
      { id: 'tools', title: 'Tools', right: 'secret', menu: { group: 'Running it', icon } },
      // its only page comes from another plugin
      { id: 'yard', title: 'Yard', menu: { group: 'Running it', icon } },
    ],
    page: [
      {
        id: 'tools/sealed',
        title: 'Sealed',
        right: 'nobody-has-this',
        menu: { group: 'In here', icon },
        load: () => import('./found'),
      },
      {
        id: 'tools/saws',
        title: 'Saws',
        menu: { group: 'In here', icon },
        waiting: async () => (fails('waits') ? 2 : 0),
        load: () => import('./slow'),
      },
      {
        id: 'tools/files',
        title: 'Files',
        menu: { group: 'In here', icon },
        count: async () => 7,
        waiting: async () => {
          throw new Error('No number');
        },
        load: () => import('./found'),
      },
    ],
  },
});
