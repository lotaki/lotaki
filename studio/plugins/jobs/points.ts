import type { Draft, Jobs, Planned } from './share';

export type JobsService = {
  /** Every job, what's planned, and the runs of the last days. */
  look: () => Promise<Jobs>;
  /** A paused one keeps its place in the log, and a schedule skips its turns. */
  setPaused: (id: string, paused: boolean) => Promise<void>;
  /** Starts it now, next to its schedule. It answers with the run. */
  runNow: (id: string) => Promise<string>;
  /** Tries a run again that failed or was set aside. A job that stopped there goes on when it works. */
  retry: (run: string) => Promise<void>;
  /** Stops one that's going on, or waits to try again. What it wrote in this try is gone. */
  cancel: (run: string) => Promise<void>;
  /** Leaves the change a job stopped at, and goes on with the next one. */
  setAside: (run: string) => Promise<void>;

  /** Makes a schedule, or changes the one called `was`. */
  save: (draft: Draft, was?: string) => Promise<void>;
  /** Only for one that was made in here. */
  remove: (id: string) => Promise<void>;

  /** Plans one run, at a moment that's still to come. It answers with its id. */
  plan: (one: Pick<Planned, 'calls' | 'input' | 'at' | 'zone'>) => Promise<string>;
  /** Another moment for one that's planned. */
  move: (id: string, at: number) => Promise<void>;
  unplan: (id: string) => Promise<void>;
};

declare module '@lotaki/studio' {
  interface Services {
    jobs: JobsService;
  }
}
