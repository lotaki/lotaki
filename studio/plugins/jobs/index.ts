import { definePlugin } from '@lotaki/studio';

/** `behind` is how many changes in the log it hasn't seen yet. */
export type Job = { id: string; runsOn: string; behind: number; paused: boolean };
export type JobsService = {
  list: () => Promise<Job[]>;
  setPaused: (id: string, paused: boolean) => Promise<void>;
};

declare module '@lotaki/studio' {
  interface Services {
    jobs: JobsService;
  }
}

export default definePlugin({
  id: 'jobs',
  name: 'Jobs',
  about: 'Code that runs when a row changes, and a way to pause it.',
  adds: {
    page: [
      {
        id: 'jobs',
        title: 'Jobs',
        menu: { group: 'Running it', icon: 'jobs' },
        load: () => import('./page'),
      },
    ],
  },
});
