export type End = 'waiting' | 'finished' | 'unsure' | 'limit';
/** What you said about a run: you answered what it asked, took it back, or know whether its message went out. */
export type Verdict = 'Approved' | 'Sent back' | 'Undone' | 'Was sent' | "Wasn't sent";
export type Run = {
  id: string;
  agent: string;
  why: string;
  on: string;
  end: End;
  cost: string;
  steps: string[];
  /** The rows it read: what it calls them, and where they are. */
  read: { name: string; table: string; key: string }[];
  /** It wrote something, so there's something to take back. */
  wrote: boolean;
  verdict?: Verdict;
};
