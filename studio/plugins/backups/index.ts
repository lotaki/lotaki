import { definePlugin } from '@lotaki/studio';

export type BackupsService = {
  /** The moments you can go back to, the oldest first. */
  moments: () => Promise<string[]>;
  /**
   * Opens a copy next to the live database: all of it, or only this tenant. It never touches the
   * live one. What comes back is a sentence that says where the copy is.
   */
  restore: (moment: string, what: 'everything' | 'tenant') => Promise<string>;
};

declare module '@lotaki/studio' {
  interface Services {
    backups: BackupsService;
  }
}

export default definePlugin({
  id: 'backups',
  name: 'Backups',
  about: 'Restores a copy from any moment in the last 7 days.',
  adds: {
    page: [
      {
        id: 'backups',
        title: 'Backups',
        menu: { group: 'Running it', icon: 'backups' },
        lead: 'Pick any moment in the last 7 days.',
        load: () => import('./page'),
      },
    ],
  },
});
