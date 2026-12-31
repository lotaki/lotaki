import type { Services } from '@lotaki/studio';
import type { Host } from './index';

type Key = Awaited<ReturnType<Services['keys']['list']>>[number];

const KEYS: Record<string, Key[]> = {
  Acme: [
    { id: 'web-app', actsAs: 'The person signed in', may: 'Their own rules', lastUsed: 'Just now', revoked: false },
    { id: 'billing', actsAs: 'A service', may: 'Read and write invoices', lastUsed: '2 minutes ago', revoked: false },
    { id: 'laptop', actsAs: 'You, through an agent', may: 'What the agent may', lastUsed: 'Yesterday', revoked: false },
  ],
  Globex: [
    { id: 'reports', actsAs: 'A service', may: 'Read tables', lastUsed: 'Today', revoked: false },
  ],
};

export const keys = ({ tenant, need, changed }: Host): Services['keys'] => ({
  async list() {
    need('keys');
    return KEYS[tenant] ?? [];
  },
  async setRevoked(id, revoked) {
    need('keys');
    KEYS[tenant] = (KEYS[tenant] ?? []).map((k) => (k.id === id ? { ...k, revoked } : k));
    changed();
  },
});
