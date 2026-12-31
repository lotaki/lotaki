import { definePlugin } from '@lotaki/studio';
import './points';

export type * from './points';

export default definePlugin({
  id: 'functions',
  name: 'Functions',
  about: 'Functions you write in DTL, and the ones that come with it.',
  needs: ['queries'],
  adds: {
    page: [
      {
        id: 'functions',
        title: 'Functions',
        menu: { group: 'Data', icon: 'functions' },
        fills: true,
        count: async (open) => (await open('functions').list()).functions.length,
        shape: 'code',
        lead: 'Write one in DTL, or look up one that comes with it.',
        makes: true,
        load: () => import('./page'),
      },
    ],
    'settings/kept': [
      { id: 'functions-height', title: 'How high you pulled the text of a function', starts: ['lotaki-studio-function-height'] },
    ],
  },
});
