import { definePlugin } from '@lotaki/studio';
import { OPERATOR } from '@lotaki/studio/plugins/settings/share';
import './points';

export type * from './points';

export default definePlugin({
  id: 'plugins',
  name: 'Plugins',
  about: "What's built into the server, what each part may do and how it's doing.",
  needs: ['settings'],
  adds: {
    page: [
      {
        id: 'plugins',
        title: 'Plugins',
        menu: { group: 'Running it', icon: 'plugins' },
        right: OPERATOR,
        fills: true,
        count: async (open) => (await open('plugins').list()).length,
        shape: 'split',
        lead: "What's built into this server.",
        makes: true,
        load: () => import('./page'),
      },
    ],
  },
});
