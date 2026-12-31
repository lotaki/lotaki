import type { Approval } from './share';

export type ApprovalsService = {
  /** What waits for you, the first one that asked first. */
  list: () => Promise<Approval[]>;
  /** Approves exactly what it shows, or sends it back. */
  answer: (id: string, approved: boolean) => Promise<void>;
};

declare module '@lotaki/studio' {
  interface Services {
    approvals: ApprovalsService;
  }
}
