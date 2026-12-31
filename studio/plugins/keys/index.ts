import { definePlugin } from '@lotaki/studio';

export type Key = { id: string; actsAs: string; may: string; lastUsed: string; revoked: boolean };
export type KeysService = {
  list: () => Promise<Key[]>;
  setRevoked: (id: string, revoked: boolean) => Promise<void>;
};

declare module '@lotaki/studio' {
  interface Services {
    keys: KeysService;
  }
}

export default definePlugin({
  id: 'keys',
  name: 'Keys',
  about: 'What can connect to a tenant.',
  adds: {
    page: [
      {
        id: 'keys',
        title: 'Keys',
        menu: { group: 'Access', icon: 'key-round' },
        right: 'keys',
        count: async (open) => (await open('keys').list()).filter((k) => !k.revoked).length,
        lead: 'What can connect to this tenant, and what each one may do.',
        load: () => import('./page'),
      },
    ],
  },
});
