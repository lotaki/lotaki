export * from './dtl';
export * from './known';
export * from './library';

/** A call, and what has to come out of it. Both are written in DTL. */
export type Test = { call: string; gives: string };
/** One of your functions, the way you write it. */
export type Mine = { name: string; text: string; tests: Test[] };
export type Version = { text: string; by: string; when: string };
/** One that's kept, and what uses it. */
export type Kept = Mine & {
  /** Your code brings it along, or somebody made it here. */
  from: 'code' | 'here';
  /** Your other functions that call it. */
  usedBy: string[];
  /** The newest first. Your code keeps its own. */
  versions: Version[];
};
/** What a function made of a value along the way: one for each line, and for each part of a row of pipes. */
export type Step = {
  text: string;
  /** The name a let gives it. */
  name?: string;
  /** The function that did it, when it's one after a pipe, and not something of its own with that name. */
  by?: string;
  /** The beginning of what came out. Without it, it never got there. */
  gives?: string;
  /** How long it is altogether, when that's more than the beginning. */
  long?: number;
  /** It's what went in. */
  stays?: true;
  /** It isn't, and it looks the same, because what changed is behind the beginning. */
  further?: true;
  /** This is where it went wrong. */
  stopped?: true;
};
/** What came out of a call. */
export type Outcome = { /** Of the function you're writing, when it's called. */ steps?: Step[] } & (
  /**
   * `loose` when it can't be a test: by luck it's something else the next time, it's too long, or written
   * down it isn't the same any more.
   */
  | { value: string; type: string; loose?: 'random' | 'long' | 'other'; why?: undefined }
  /** It stopped, or this example can't do it, or the call isn't right. */
  | { value?: undefined; why: string; kind: 'stopped' | 'later' | 'mistake' }
);
/** What there is to look at. */
export type Functions = {
  /** Yours. */
  functions: Kept[];
  /** What comes with DTL and can be tried here. */
  runs: string[];
  /** What time it always is in here, if the clock stands still. */
  stands?: string;
};
/** Whether a test came out the way it says, and what it gave. */
export type Checked = { right: boolean; gave: Outcome };
