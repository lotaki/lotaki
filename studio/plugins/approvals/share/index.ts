/** Something an agent wants to do and has to ask you first. */
export type Approval = {
  id: string;
  /** The agent that asks. */
  by: string;
  /** The run that's waiting for it. */
  run?: string;
  /** The branch it did this in. It goes when you've answered. */
  branch?: string;
  forWhom: string;
  what: string;
  note: string;
  head: [string, string, string];
  rows: [string, string, string][];
};
