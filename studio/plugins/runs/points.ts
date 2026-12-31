import type { Run, Verdict } from './share';

export type RunsService = {
  /** The last one first. */
  list: () => Promise<Run[]>;
  /** Takes a run back, or says whether a message went out that nobody can tell about. */
  judge: (id: string, verdict: Exclude<Verdict, 'Approved' | 'Sent back'>) => Promise<void>;
};

declare module '@lotaki/studio' {
  interface Services {
    runs: RunsService;
  }
}
