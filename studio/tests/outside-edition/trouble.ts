import { definePlugin, type Panel } from '@lotaki/studio';

declare module '@lotaki/studio' {
  interface Services {
    slow: {
      answer: () => Promise<string>;
      about: (word: string) => Promise<string>;
      fail: () => Promise<void>;
      branches: () => Promise<string[]>;
      waiting: () => Promise<number>;
      decide: () => Promise<void>;
    };
    nobody: object;
  }
  interface Points {
    'trouble/box': Panel;
    'trouble/cell': Panel;
  }
}

const icon = { path: 'M4 4h16v16H4z' };
let asked = 0;

/** Everything in here goes wrong on purpose. */
export default definePlugin({
  id: 'trouble',
  name: 'Trouble',
  about: 'Goes wrong in every way there is.',
  points: ['trouble/box', 'trouble/cell'],
  adds: {
    page: [
      {
        id: 'slow',
        title: 'Slow',
        menu: { group: 'Trouble', icon },
        count: async (open) => (await open('slow').answer()).length,
        load: () => import('./slow'),
      },
      {
        id: 'crash',
        title: 'Crash',
        menu: { group: 'Trouble', icon: 'triangle-alert' },
        count: async () => {
          throw new Error('No number');
        },
        load: () => import('./crash'),
      },
      {
        id: 'boxes',
        title: 'Boxes',
        menu: { group: 'Trouble', icon: 'columns' },
        load: () => import('./boxes'),
      },
      {
        id: 'lost-file',
        title: 'Lost file',
        menu: { group: 'Trouble', icon: 'find' },
        load: async () => {
          if (!asked++) throw new Error('The file did not load');
          return import('./found');
        },
      },
      {
        id: 'secret',
        title: 'Secret',
        right: 'secret',
        menu: { group: 'Running it', icon: 'sealed' },
        load: () => import('./found'),
      },
    ],
    'trouble/box': [
      { id: 'broken', title: 'Broken box', load: () => import('./crash') },
      { id: 'fine', title: 'Fine box', load: () => import('./found') },
      { id: 'namesake', title: 'Trouble', load: () => import('./crash') },
    ],
    'trouble/cell': [{ id: 'cell', title: 'Cell', load: () => import('./crash') }],
    command: [
      {
        id: 'throws',
        title: 'Throw an error',
        run: () => {
          throw new Error('It broke');
        },
      },
      {
        id: 'throws-words',
        title: 'Throw something odd',
        run: () => Promise.reject('odd'),
      },
      { id: 'moves', title: 'Go to the pieces', run: ({ goTo }) => goTo('pieces') },
      { id: 'hidden', title: 'Not for you', right: 'nobody-has-this', run: () => {} },
    ],
    commands: [
      {
        id: 'boxes',
        list: (items) =>
          items('trouble/box').map(({ id, title }) => ({
            id,
            title: `Look at the ${title.toLowerCase()}`,
            run: ({ goTo }) => goTo('boxes'),
          })),
      },
    ],
  },
});
