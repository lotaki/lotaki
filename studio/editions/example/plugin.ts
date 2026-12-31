import { definePlugin } from '@lotaki/studio';
// for the shape of a setting
import type {} from '@lotaki/studio/plugins/settings';

/** A note for each tenant. It's here so there's something of the plugin's own to ask and to save. */
export type NoteService = { read: () => Promise<string>; save: (note: string) => Promise<void> };

declare module '@lotaki/studio' {
  interface Services {
    note: NoteService;
  }
}

export default definePlugin({
  id: 'example',
  name: 'Example',
  about: 'Adds a page, a part of Settings, two settings, a box about each table, and another way to show dates.',
  needs: ['tables'],
  adds: {
    'settings/section': [
      {
        id: 'notes',
        title: 'Notes',
        group: 'tenant',
        about: 'The example edition added this part, with a screen of its own.',
        load: () => import('./notes'),
      },
    ],
    // one setting of yours, and one the server would have. This server doesn't know it yet, and Studio says so
    'settings/setting': [
      {
        id: 'example.sign',
        in: 'appearance',
        title: 'Name under your notes',
        about: 'The example edition added this one. It has no screen of its own for it.',
        kind: { type: 'words', letters: 20 },
        keeps: 'lotaki-studio-example-sign',
        // a note is the tenant's, so signing one takes what changing the tenant's settings takes
        right: 'settings',
      },
      {
        id: 'example.notes',
        in: 'limits',
        title: 'Letters in a note',
        about: 'How long a note may be.',
        kind: { type: 'number', least: '1', none: 'No limit' },
        right: 'settings',
      },
    ],
    page: [
      {
        id: 'note',
        title: 'Example page',
        menu: { group: 'Example', icon: { path: 'M5 4h14v11l-5 5H5zM14 20v-5h5' } },
        load: () => import('./page'),
      },
    ],
    'tables/panel': [{ id: 'sealed', title: 'Example panel', load: () => import('./panel') }],
    'tables/cell': [
      { id: 'date', replaces: 'tables', title: 'Date as it is kept', load: () => import('./date') },
    ],
    command: [
      {
        id: 'clear-note',
        title: 'Clear the example note',
        run: async ({ open, say }) => {
          await open('note').save('');
          say('The note is empty.');
        },
      },
    ],
  },
});
