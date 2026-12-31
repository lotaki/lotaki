import { defineEdition } from '@lotaki/studio';
import branches from './branches';
import tools from './tools';
import trouble from './trouble';

/**
 * An edition from a package of its own, the way a private variant would be. It's what the core is tested
 * with, so it uses none of the plugins that come with Studio.
 */
export default defineEdition({
  id: 'outside',
  brand: { name: 'Outside Studio', mark: [['#2a93a3', 'M3 3h30v30H3z']] },
  home: 'slow',
  plugins: [trouble, tools, branches],
  connection: () => import('./connection'),
});
