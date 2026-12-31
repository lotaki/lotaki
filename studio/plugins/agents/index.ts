import { definePlugin } from '@lotaki/studio';
import type { AgentPart } from './points';
import { CHECKS, isEmpty, NEW, PARTS, SUMMARIES, type PartId } from './share';

export type * from './points';

/** The screen of each part. */
const SCREENS: Record<PartId, AgentPart['load']> = {
  purpose: () => import('./parts/purpose'),
  start: () => import('./parts/start'),
  brain: () => import('./parts/brain'),
  knowledge: () => import('./parts/knowledge'),
  memory: () => import('./parts/memory'),
  tools: () => import('./parts/tools'),
  changes: () => import('./parts/changes'),
  limits: () => import('./parts/limits'),
  test: () => import('./parts/test'),
  versions: () => import('./parts/versions'),
};

export default definePlugin({
  id: 'agents',
  name: 'Agents',
  about: 'Build agents, set how far they can go, and try them on a copy.',
  needs: ['tables'],
  points: ['agents/part'],
  adds: {
    page: [
      {
        id: 'agents',
        title: 'Agents',
        menu: { group: 'Work', icon: 'agents' },
        // the list of all of them is an ordinary page, and the builder is an editor
        fills: ([name]) => !!name && name !== NEW,
        shape: ([name]) => (name && name !== NEW ? 'form' : 'cards'),
        count: async (open) => (await open('agents').list()).agents.length,
        makes: true,
        load: () => import('./page'),
      },
    ],
    'agents/part': PARTS.map(({ name, ...part }) => ({
      ...part,
      title: name,
      summary: SUMMARIES[part.id],
      empty: (kit, agent) => isEmpty(kit, agent, part.id),
      checks: CHECKS[part.id],
      whole: part.group === 'ready',
      load: SCREENS[part.id],
    })),
    'settings/kept': [
      { id: 'agents-view', title: 'Whether you see agents as cards or as a list', starts: ['lotaki-studio-agents-view'] },
      { id: 'agents-below', title: 'How high the checks under an agent are', starts: ['lotaki-studio-agent-below'] },
    ],
    command: [
      {
        id: 'agents-new',
        title: 'New agent',
        run: ({ goTo }) => goTo('agents', ['new']),
      },
    ],
  },
});
