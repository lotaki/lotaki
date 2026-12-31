import { definePlugin, type Command } from '@lotaki/studio';
import { OPERATOR, SECTIONS, SETTINGS } from './share';
import './points';

export type * from './points';

export default definePlugin({
  id: 'settings',
  name: 'Settings',
  about: 'This page. It stays on, so you can turn the others back on.',
  required: true,
  points: ['settings/section', 'settings/setting', 'settings/kept'],
  adds: {
    page: [
      {
        id: 'settings',
        title: 'Settings',
        order: 100,
        menu: { group: 'Running it', icon: 'list-checks' },
        shape: 'deck',
        load: () => import('./page'),
      },
    ],
    'settings/section': SECTIONS,
    'settings/setting': SETTINGS,
    'settings/kept': [
      {
        id: 'looks',
        title: 'How it looks: theme, movement and menu',
        starts: ['lotaki-studio-theme', 'lotaki-studio-motion', 'lotaki-studio-slim'],
      },
      { id: 'plugins', title: 'The pages you turned off', starts: ['lotaki-studio-off'] },
      { id: 'pins', title: 'The tables you pinned', starts: ['lotaki-studio-pins '] },
      { id: 'tabs', title: 'The tabs you had open', starts: ['lotaki-studio-tabs '] },
      {
        id: 'sizes',
        title: 'How wide and high you pulled things',
        starts: ['list-', 'row-', 'query-', 'schema-', 'details-'].map((n) => `lotaki-studio-${n}`),
      },
      {
        id: 'saving',
        title: 'Whether a query saves itself while you type',
        starts: ['lotaki-studio-auto-save'],
      },
    ],
    command: [
      {
        id: 'settings-plugins',
        title: 'Turn a page on or off',
        run: ({ goTo }) => goTo('settings', ['plugins']),
      },
    ],
    commands: [
      {
        id: 'settings',
        list: (items) =>
          items('settings/section').flatMap((section) => [
            {
              id: section.id,
              title: `Settings: ${section.title}`,
              right: section.group === 'server' ? OPERATOR : undefined,
              run: ({ goTo }) => goTo('settings', [section.id]),
            },
            ...items('settings/setting')
              .filter((s) => s.in === section.id)
              .map((s) => ({
                id: `${section.id} ${s.id}`,
                title: `${section.title}: ${s.title}`,
                right: section.group === 'server' ? OPERATOR : undefined,
                run: ({ goTo }: Parameters<Command['run']>[0]) =>
                  goTo('settings', [section.id, s.id]),
              })),
          ]),
      },
    ],
  },
});
