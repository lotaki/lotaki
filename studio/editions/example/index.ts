import { defineEdition } from '@lotaki/studio';
import standard from '@lotaki/studio/standard';
import example from './plugin';

/** Shows what a variant can do without touching anything outside this folder. It isn't a product. */
export default defineEdition({
  ...standard,
  id: 'example',
  brand: {
    name: 'Example Studio',
    mark: [
      ['#1f6f5c', 'M3 3h30v13A17 17 0 0 1 16 33H3z'],
      ['#58b98c', 'M3 3h21v8A13 13 0 0 1 11 24H3z'],
      ['#f3b65f', 'M3 3h11v3a8 8 0 0 1-8 8H3z'],
    ],
    accent: '#f3b65f',
  },
  plugins: [...standard.plugins, example],
  // it looks the same for everybody, whatever their computer asks for
  fixed: { 'lotaki-studio-theme': 'light' },
  connection: () => import('./connection'),
});
